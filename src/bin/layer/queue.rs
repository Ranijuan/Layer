//! Cola mixta. Solo se guardan nombres locales e identificadores de YouTube.
use super::*;
use serde_json::json;
use std::hash::{BuildHasher, RandomState};

#[derive(Debug, Clone)]
pub enum Item {
    Local(PathBuf),
    Video(SearchTrack),
}
impl Item {
    pub fn label(&self) -> String {
        match self {
            Self::Local(p) => song_name(p),
            Self::Video(t) => online::track_name(t),
        }
    }
    pub fn key(&self) -> String {
        match self {
            Self::Local(p) => file_name(p),
            Self::Video(t) => format!("yt:{}", t.id),
        }
    }
    pub fn available(&self, offline: bool) -> bool {
        match self {
            Self::Local(p) => p.is_file(),
            Self::Video(_) => !offline,
        }
    }
    pub fn encode(&self) -> Value {
        match self {
            Self::Local(p) => json!(file_name(p)),
            Self::Video(t) => {
                json!({"youtube":t.id,"title":t.title,"artist":t.uploader,"duration":t.duration})
            }
        }
    }
    pub fn parse(v: &Value, root: &Path) -> Option<Self> {
        if let Some(name) = v.as_str() {
            let path = Path::new(name);
            if path.file_name()?.to_str()? != name {
                return None;
            }
            let path = root.join(name);
            return path.is_file().then_some(Self::Local(path));
        }
        let id = v["youtube"].as_str()?;
        let track = SearchTrack {
            title: v["title"].as_str()?.into(),
            id: id.into(),
            uploader: v["artist"].as_str()?.into(),
            duration: v["duration"].as_f64(),
            thumbnail: format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"),
        };
        online::watch_url(&track)?;
        Some(Self::Video(track))
    }
}

#[derive(Default, Clone)]
pub struct Queue {
    pub tracks: Vec<Item>,
    pub ids: Vec<u64>,
    pub current: Option<usize>,
    pub priority: usize,
    next_id: u64,
    original: Option<Vec<(u64, Item)>>,
}

pub fn shuffle<T>(items: &mut [T]) {
    let random = RandomState::new();
    for i in (1..items.len()).rev() {
        let j = ((random.hash_one(i) as u128 * (i + 1) as u128) >> 64) as usize;
        items.swap(i, j);
    }
}

impl Queue {
    fn alloc_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }
    fn ensure_ids(&mut self) {
        while self.ids.len() < self.tracks.len() {
            let id = self.alloc_id();
            self.ids.push(id);
        }
        self.ids.truncate(self.tracks.len());
    }
    pub fn entry_id(&self, i: usize) -> Option<u64> {
        self.ids.get(i).copied()
    }
    pub fn next_index(&self) -> usize {
        self.current.map_or(0, |i| i + 1)
    }
    pub fn set_tracks(&mut self, tracks: Vec<Item>) {
        self.tracks = tracks;
        self.ids = (0..self.tracks.len()).map(|_| self.alloc_id()).collect();
        self.original = None;
        self.priority = 0;
    }
    pub fn enqueue(&mut self, item: Item, next: bool) {
        self.ensure_ids();
        let id = self.alloc_id();
        let idx = if next {
            self.next_index() + self.priority
        } else {
            self.tracks.len()
        };
        if let Some(order) = &mut self.original {
            order.insert(idx, (id, item.clone()));
        }
        self.tracks.insert(idx, item);
        self.ids.insert(idx, id);
        if next {
            self.priority += 1;
        }
    }
    /// Inserta una pista inmediatamente después de la actual sin destruir el orden
    /// original ni las prioridades pendientes ("Reproducir ahora").
    pub fn insert_now(&mut self, item: Item) -> usize {
        self.ensure_ids();
        let id = self.alloc_id();
        let idx = self.next_index();
        if let Some(order) = &mut self.original {
            order.insert(idx, (id, item.clone()));
        }
        self.tracks.insert(idx, item);
        self.ids.insert(idx, id);
        // select(idx) consume la prioridad de esta inserción, no la de la
        // primera canción pendiente en «A continuación».
        self.priority += 1;
        idx
    }
    pub fn remove_at(&mut self, i: usize) {
        self.ensure_ids();
        if i < self.tracks.len() {
            self.tracks.remove(i);
            self.ids.remove(i);
        }
    }
    pub fn swap_at(&mut self, a: usize, b: usize) {
        self.ensure_ids();
        if a < self.tracks.len() && b < self.tracks.len() {
            self.tracks.swap(a, b);
            self.ids.swap(a, b);
        }
    }
    pub fn select(&mut self, i: usize) {
        self.ensure_ids();
        if i == self.next_index() {
            self.priority = self.priority.saturating_sub(1);
        } else if self.current != Some(i) {
            self.priority = 0;
        }
        let target_id = self.ids[i];
        if let Some(order) = &mut self.original {
            if let Some(j) = (i..order.len()).find(|&j| order[j].0 == target_id) {
                let entry = order.remove(j);
                order.insert(i, entry);
            } else {
                self.original = None;
            }
        }
        self.current = Some(i);
    }
    pub fn rearranged(&mut self) {
        self.original = None;
        self.priority = 0;
    }
    pub fn randomize(&mut self, on: bool) {
        self.ensure_ids();
        let start = self.next_index() + self.priority;
        if on {
            if self.original.is_none() {
                self.original = Some(
                    self.ids
                        .iter()
                        .copied()
                        .zip(self.tracks.iter().cloned())
                        .collect(),
                );
            }
            let mut paired: Vec<(u64, Item)> = self.ids[start..]
                .iter()
                .copied()
                .zip(self.tracks[start..].iter().cloned())
                .collect();
            shuffle(&mut paired);
            for (k, (id, item)) in paired.into_iter().enumerate() {
                self.ids[start + k] = id;
                self.tracks[start + k] = item;
            }
        } else if let Some(order) = self.original.take() {
            self.ids = order.iter().map(|(id, _)| *id).collect();
            self.tracks = order.into_iter().map(|(_, item)| item).collect();
        }
    }
    pub fn encode(&self) -> Value {
        let tracks: Vec<_> = self.tracks.iter().map(Item::encode).collect();
        json!({"tracks":tracks,"index":self.current,"priority":self.priority})
    }
    pub fn load(saved: &Value, root: &Path, last: Option<&str>) -> Self {
        let mut queue = Self::default();
        let tracks = if saved.is_array() {
            saved
        } else {
            &saved["tracks"]
        };
        let mut fallback = None;
        let mut pending = 0;
        let requested = saved["index"].as_u64().map(|i| i as usize);
        for (i, value) in tracks.as_array().into_iter().flatten().enumerate() {
            let Some(item) = Item::parse(value, root) else {
                continue;
            };
            let pos = queue.tracks.len();
            if Some(i) == requested {
                queue.current = Some(pos);
            }
            if fallback.is_none() && Some(item.key().as_str()) == last {
                fallback = Some(pos);
            }
            let start = requested.map_or(0, |i| i.saturating_add(1));
            if i >= start && i - start < (saved["priority"].as_u64().unwrap_or(0) as usize) {
                pending += 1;
            }
            let id = queue.alloc_id();
            queue.tracks.push(item);
            queue.ids.push(id);
        }
        if !saved.is_object() || requested.is_some() {
            queue.current = queue.current.or(fallback);
            if queue.tracks.is_empty() {
                if let Some(item) = last.and_then(|name| Item::parse(&json!(name), root)) {
                    let id = queue.alloc_id();
                    queue.tracks.push(item);
                    queue.ids.push(id);
                    queue.current = Some(0);
                }
            }
        }
        queue.priority = pending.min(queue.tracks.len() - queue.next_index());
        queue
    }
}

pub(super) fn atomic_write(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn item(name: &str) -> Item {
        Item::Local(PathBuf::from(name))
    }
    #[test]
    fn mixed_resume_preserves_exact_occurrence_and_rejects_bad_paths() {
        // La VM solo recibe los ejecutables. Usar un archivo presente allí
        // permite verificar dos apariciones sin depender del árbol de fuentes.
        let exe = std::env::current_exe().unwrap();
        let root = exe.parent().unwrap();
        let name = file_name(&exe);
        let saved = json!({
            "tracks": [
                "missing.mp3", name, "../layer.rs",
                {"youtube":"sMcWOaJFuw0","artist":"Kevin","title":"Carefree"},
                name, {"youtube":"bad?x","title":"x","artist":"x"},
                format!("./{name}")
            ],
            "index":4
        });
        let q = Queue::load(&saved, root, Some(&name));
        assert_eq!(q.tracks.len(), 3);
        assert_eq!(q.current, Some(2));
        assert_eq!(
            Queue::load(&q.encode(), root, None).tracks[1].key(),
            "yt:sMcWOaJFuw0"
        );
        assert_eq!(
            Queue::load(&json!([name]), root, Some(&name)).current,
            Some(0)
        );
    }
    #[test]
    fn up_next_is_fifo_and_shuffling_preserves_it() {
        let mut q = Queue::default();
        for name in ["A", "B", "C", "D"] {
            q.enqueue(item(name), false);
        }
        q.select(0);
        q.enqueue(item("X"), true);
        q.enqueue(item("Y"), true);
        q.randomize(true);
        q.select(1);
        assert_eq!(q.tracks[2].key(), "Y");
        assert_eq!(q.priority, 1);
        q.randomize(false);
        assert_eq!(
            q.tracks.iter().map(Item::key).collect::<Vec<_>>(),
            ["A", "X", "Y", "B", "C", "D"]
        );
    }
    #[test]
    fn insert_now_preserves_pending_priority_fifo() {
        for shuffle in [false, true] {
            let mut q = Queue::default();
            q.set_tracks(vec![item("A"), item("B"), item("C")]);
            q.select(0);
            q.enqueue(item("X"), true);
            q.randomize(shuffle);
            let now = q.insert_now(item("M"));
            q.select(now);
            assert_eq!(q.priority, 1);
            q.enqueue(item("Y"), true);
            q.randomize(false);
            assert_eq!(
                q.tracks.iter().map(Item::key).collect::<Vec<_>>(),
                ["A", "M", "X", "Y", "B", "C"]
            );
            assert_eq!(q.priority, 2);
        }
    }

    #[test]
    fn insert_now_preserves_queue_and_shuffle_order() {
        let mut q = Queue::default();
        for name in ["A", "B", "C", "D"] {
            q.enqueue(item(name), false);
        }
        q.select(0);
        let idx = q.insert_now(item("X"));
        assert_eq!(idx, 1);
        q.select(idx);
        assert_eq!(
            q.tracks.iter().map(Item::key).collect::<Vec<_>>(),
            ["A", "X", "B", "C", "D"]
        );
        assert_eq!(q.current, Some(1));
        assert_ne!(q.entry_id(0), q.entry_id(1));
    }
    #[test]
    fn permutations_include_all_songs_once() {
        for n in [0, 1, 2, 15, 1000] {
            let mut v: Vec<_> = (0..n).collect();
            let original = v.clone();
            shuffle(&mut v);
            v.sort();
            assert_eq!(v, original);
        }
    }
}
