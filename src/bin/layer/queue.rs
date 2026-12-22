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
    pub current: Option<usize>,
    pub priority: usize,
    original: Option<Vec<Item>>,
}

pub fn shuffle<T>(items: &mut [T]) {
    let random = RandomState::new();
    for i in (1..items.len()).rev() {
        let j = ((random.hash_one(i) as u128 * (i + 1) as u128) >> 64) as usize;
        items.swap(i, j);
    }
}

impl Queue {
    pub fn next_index(&self) -> usize {
        self.current.map_or(0, |i| i + 1)
    }
    pub fn enqueue(&mut self, item: Item, next: bool) {
        let idx = if next {
            self.next_index() + self.priority
        } else {
            self.tracks.len()
        };
        if let Some(order) = &mut self.original {
            order.insert(idx, item.clone());
        }
        self.tracks.insert(idx, item);
        if next {
            self.priority += 1;
        }
    }
    pub fn select(&mut self, i: usize) {
        if i == self.next_index() {
            self.priority = self.priority.saturating_sub(1);
        } else if self.current != Some(i) {
            self.priority = 0;
        }
        if let Some(order) = &mut self.original {
            let key = self.tracks[i].key();
            if let Some(j) = (i..order.len()).find(|&j| order[j].key() == key) {
                let item = order.remove(j);
                order.insert(i, item);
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
        let start = self.next_index() + self.priority;
        if on {
            if self.original.is_none() {
                self.original = Some(self.tracks.clone());
            }
            shuffle(&mut self.tracks[start..]);
        } else if let Some(order) = self.original.take() {
            self.tracks = order;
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
            queue.tracks.push(item);
        }
        if !saved.is_object() || requested.is_some() {
            queue.current = queue.current.or(fallback);
            if queue.tracks.is_empty() {
                if let Some(item) = last.and_then(|name| Item::parse(&json!(name), root)) {
                    queue.tracks.push(item);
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
