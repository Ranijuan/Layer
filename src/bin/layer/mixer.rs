//! Transporte de la cola. Cambiar de fuente sustituye la carga de mpv.
use super::*;
use queue::{Item, Queue};

pub struct Mixer {
    pub queue: Queue,
    pub engine: engine::Engine,
    pub active: bool,
    pub loading: bool,
    pub online_hold: Option<&'static str>,
    unavailable: u8,
    local_copy: Option<(String, f32, bool)>,
    pub open: bool,
    pub name: String,
    pub notice: String,
    pub presets: serde_json::Map<String, Value>,
    pub manual: Vec<(f32, String)>,
    pub offsets: serde_json::Map<String, Value>,
    pub offset: f32,
    pub adjust: bool,
    pub imports: imports::Imports,
    pub preload: preload::Preloader,
}
fn read_map(name: &str) -> serde_json::Map<String, Value> {
    fs::read(conf_dir().join(name))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
impl Mixer {
    pub fn new(volume: f32) -> Self {
        Self {
            queue: Default::default(),
            engine: engine::Engine::new(volume),
            active: false,
            loading: false,
            online_hold: None,
            unavailable: 0,
            local_copy: None,
            open: false,
            name: String::new(),
            notice: String::new(),
            presets: read_map("layer-colas.json"),
            manual: vec![],
            offsets: read_map("layer-desfases.json"),
            offset: 0.,
            adjust: false,
            imports: Default::default(),
            preload: Default::default(),
        }
    }
    pub fn current(&self) -> Option<&Item> {
        self.queue.current.and_then(|i| self.queue.tracks.get(i))
    }
    pub fn save(&self) {
        write_atomic(&queue_path(), &self.queue.encode().to_string());
    }
}

impl Player {
    pub fn audio_cmd(&self, command: Vec<Value>) {
        self.mixer.engine.command(command);
    }
    pub fn enqueue(&mut self, item: Item, next: bool) {
        let title = item.label();
        self.mixer.queue.enqueue(item, next);
        self.mixer.save();
        self.mixer.notice = format!(
            "{} · {}",
            if next { "A continuación" } else { "Al final" },
            title
        );
        self.online.notice = self.mixer.notice.clone();
    }
    pub fn play_now(&mut self, item: Item) {
        let ready_now = match &item {
            Item::Local(_) => true,
            Item::Video(t) => {
                !self.mixer.active
                    || !self.playing_flag.load(Ordering::Acquire)
                    || self.aur.offline
                    || self.local_copy(&t.id).is_some()
                    || self.mixer.preload.is_ready(&t.id)
            }
        };
        if ready_now {
            self.mixer.preload.cancel_instant();
            let i = self.mixer.queue.insert_now(item);
            self.play_index(i);
        } else {
            self.mixer.preload.request_instant(item);
            if let Some(status) = self.mixer.preload.status_text() {
                self.mixer.notice = status.clone();
                self.online.notice = status;
            }
        }
    }
    fn local_copy(&self, id: &str) -> Option<PathBuf> {
        let candidate = self.metadata.lock().unwrap().candidate(id)?;
        catalog::valid_copy(candidate)
    }

    pub(super) fn can_play(&self, item: &Item) -> bool {
        item.available(self.aur.offline)
            || matches!(item, Item::Video(track) if self.local_copy(&track.id).is_some())
    }

    pub fn play_index(&mut self, i: usize) {
        self.mixer.unavailable = 0;
        self.select_index(i);
    }

    fn select_index(&mut self, i: usize) {
        self.mixer.preload.cancel_instant();
        if !self
            .mixer
            .queue
            .tracks
            .get(i)
            .is_some_and(|item| self.can_play(item))
        {
            self.mixer.notice = "La canción no está disponible.".into();
            return;
        }
        self.mixer.queue.select(i);
        self.start_current(0., false);
    }
    pub fn start_collection(&mut self, mut tracks: Vec<Item>, index: Option<usize>) {
        if tracks.is_empty() {
            return;
        }
        let i = index.unwrap_or(0).min(tracks.len() - 1);
        let mut queue = Queue::default();
        if self.shuffle && index.is_some() {
            let selected = tracks.remove(i);
            tracks.insert(0, selected);
            queue.current = Some(0);
        }
        queue.set_tracks(tracks);
        if self.shuffle {
            queue.randomize(true);
        }
        let i = if self.shuffle { 0 } else { i };
        let Some(start) = (i..queue.tracks.len()).find(|&n| self.can_play(&queue.tracks[n])) else {
            self.mixer.notice = "No hay canciones disponibles.".into();
            return;
        };
        self.mixer.queue = queue;
        self.play_index(start);
    }
    pub fn play_first(&mut self, songs: Vec<PathBuf>) {
        self.start_collection(songs.into_iter().map(Item::Local).collect(), None)
    }
    pub fn play_list(&mut self, songs: Vec<PathBuf>, index: usize) {
        self.start_collection(songs.into_iter().map(Item::Local).collect(), Some(index))
    }
    pub fn shuffle_queue(&mut self) {
        self.shuffle = !self.shuffle;
        self.mixer.queue.randomize(self.shuffle);
        self.mixer.save();
    }
    pub fn resume_last(&mut self) {
        let saved = fs::read(queue_path())
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or(Value::Null);
        self.mixer.queue = Queue::load(&saved, &music_dir(), self.saved_current.as_deref());
        let Some(item) = self.mixer.current() else {
            return;
        };
        if !self.can_play(item) {
            return;
        }
        let start = if self.saved_current.as_ref() == Some(&item.key()) {
            self.saved_pos
        } else {
            0.
        };
        // Una pista en línea restaurada queda preparada sin contactar a YouTube.
        if let Item::Video(t) = item {
            if self.local_copy(&t.id).is_some() {
                self.start_current(start, true);
                return;
            }
            let track = t.clone();
            self.mixer.offset = self
                .mixer
                .offsets
                .get(&item.key())
                .and_then(Value::as_f64)
                .unwrap_or(0.) as f32;
            self.saved_pos = start;
            *self.position.lock().unwrap() = start;
            *self.length.lock().unwrap() = track.duration.unwrap_or(0.) as f32;
            self.online.stream = Some(online::Stream {
                track,
                cover: None,
                ready: true,
                regular: false,
                started: Instant::now(),
            });
        } else {
            self.start_current(start, true);
        }
    }
    pub fn start_current(&mut self, start: f32, paused: bool) {
        let Some(item) = self.mixer.current().cloned() else {
            return;
        };
        if !self.can_play(&item) {
            self.advance(1, false);
            return;
        }
        self.stop_video();
        self.online.stream = None;
        self.reset_track();
        let key = item.key();
        self.mixer.offset = self
            .mixer
            .offsets
            .get(&key)
            .and_then(|n| n.as_f64())
            .unwrap_or(0.) as f32;
        *self.position.lock().unwrap() = start;
        self.saved_pos = start;
        // La cola y los desfases mantienen el ID original. Solo cambia la fuente de audio.
        self.mixer.local_copy = None;
        let source = match item {
            Item::Video(track) => match self.local_copy(&track.id) {
                Some(path) => {
                    self.mixer.local_copy = Some((track.id, start, paused));
                    Item::Local(path)
                }
                None => Item::Video(track),
            },
            local => local,
        };
        match source {
            Item::Local(p) => {
                self.mixer.preload.set_playing(None);
                self.mixer
                    .engine
                    .load(&p.to_string_lossy(), start, paused, false, false);
                *self.now.lock().unwrap() = song_name(&p);
                *self.now_path.lock().unwrap() = Some(p);
            }
            Item::Video(track) => {
                let Some(url) = online::watch_url(&track) else {
                    return;
                };
                self.mixer.preload.set_playing(Some(track.id.clone()));
                // El arranque en frío de yt-dlp en Windows puede superar el límite
                // del modo rápido y cancelar la petición antes de recibir audio.
                let regular = cfg!(windows) || self.online.regular_only.contains(&track.id);
                let cover = self.online.search.thumb(&track.id);
                let prepared = self.mixer.preload.take_ready_source(&track.id);

                self.online.stream = Some(online::Stream {
                    track,
                    cover,
                    ready: false,
                    regular,
                    started: Instant::now(),
                });
                if let Some(reason) = self.mixer.online_hold {
                    self.pause_queue(reason);
                    return;
                }
                if self.aur.offline {
                    self.pause_queue("Sin conexión y sin copia local.");
                    return;
                }
                if let Some(src) = prepared {
                    self.mixer.engine.load(&src, start, paused, false, false);
                } else {
                    self.mixer.engine.load(&url, start, paused, true, regular);
                }
            }
        }
        self.mixer.active = true;
        self.mixer.loading = true;
        self.mixer.notice.clear();
        self.online.notice.clear();
        self.mixer.save();
    }
    fn reset_track(&mut self) {
        self.playing_flag.store(false, Ordering::Release);
        *self.now_path.lock().unwrap() = None;
        self.now.lock().unwrap().clear();
        self.now_album.lock().unwrap().clear();
        *self.position.lock().unwrap() = 0.;
        *self.length.lock().unwrap() = 0.;
        *self.pos_clock.lock().unwrap() = Instant::now();
        self.seek_hold = None;
        self.seek_drag = None;
        self.lyrics_gen.fetch_add(1, Ordering::AcqRel);
        self.lyrics_key.clear();
        *self.synced_lyrics.lock().unwrap() = Arc::new(vec![]);
        self.lyrics.lock().unwrap().clear();
        self.lyrics_status.lock().unwrap().clear();
        self.mixer.manual.clear();
        self.mixer.adjust = false;
    }
    pub fn advance(&mut self, step: isize, automatic: bool) {
        let q = &self.mixer.queue;
        let n = q.tracks.len();
        let mut i = q.current.map(|i| i as isize).unwrap_or(-1);
        for _ in 0..n {
            i += step;
            if i < 0 || i >= n as isize {
                if !self.repeat || !automatic {
                    break;
                }
                i = i.rem_euclid(n as isize);
            }
            if self.can_play(&q.tracks[i as usize]) {
                if !automatic {
                    self.mixer.unavailable = 0;
                }
                self.select_index(i as usize);
                return;
            }
        }
        if automatic || self.aur.offline && self.online.stream.is_some() {
            self.end_queue();
        }
    }
    pub(super) fn end_queue(&mut self) {
        self.mixer.engine.stop();
        self.stop_video();
        self.mixer.active = false;
        self.mixer.loading = false;
        self.online.stream = None;
        self.reset_track();
        self.saved_pos = 0.;
        self.mixer.queue.current = None;
        self.mixer.queue.priority = 0;
        self.mixer.save();
    }
    pub(super) fn retry_online(&mut self) {
        if !self.mixer.active && !self.aur.offline && self.online.stream.is_some() {
            self.mixer.online_hold = None;
            self.mixer.unavailable = 0;
            self.start_current(self.saved_pos, false);
        }
    }

    pub(super) fn pause_queue(&mut self, reason: &str) {
        self.mixer.engine.stop();
        self.mixer.active = false;
        self.mixer.loading = false;
        self.playing_flag.store(false, Ordering::Release);
        if let Some(stream) = &mut self.online.stream {
            if stream.ready {
                self.saved_pos = *self.position.lock().unwrap();
            }
            stream.ready = false;
        }
        self.mixer.notice = format!("Cola en pausa. {reason}");
        self.online.notice = self.mixer.notice.clone();
        self.mixer.save();
        self.mixer.open = true;
    }

    fn unavailable_track(&mut self) {
        self.mixer.unavailable += 1;
        if self.mixer.unavailable >= 3 {
            self.pause_queue("Tres canciones seguidas no están disponibles.");
            return;
        }
        self.skip_failed();
    }

    fn failed_track(&mut self) {
        if let Some((id, start, paused)) = self.mixer.local_copy.take() {
            self.metadata.lock().unwrap().reject(&id);
            if !self.aur.offline && !paused {
                self.start_current(start, false);
            } else {
                self.pause_queue("No se pudo abrir la copia local.");
            }
            return;
        }
        if let Some(s) = self.online.stream.as_ref() {
            if let Some(reason) = self.mixer.online_hold {
                self.pause_queue(reason);
                return;
            }
            if !s.regular && !s.ready && !self.aur.offline {
                self.online.regular_only.push_front(s.track.id.clone());
                self.online.regular_only.truncate(24);
                self.start_current(self.saved_pos, false);
                return;
            }
            self.pause_queue("No se pudo conectar. Revisa internet y vuelve a intentar.");
            return;
        }
        self.skip_failed();
    }

    fn skip_failed(&mut self) {
        // Una pista inaccesible no puede provocar un bucle de reintentos.
        let repeat = self.repeat;
        self.repeat = false;
        self.advance(1, true);
        self.repeat = repeat;
        self.mixer.notice = "Se omitió una canción que no pudo abrirse.".into();
        self.online.notice = self.mixer.notice.clone();
    }
    pub(super) fn poll_audio(&mut self) {
        use engine::Event;
        if self.aur.offline && self.online.stream.is_some() {
            if self.mixer.current().is_some_and(|item| self.can_play(item)) {
                let pos = *self.position.lock().unwrap();
                self.start_current(pos, false);
            } else {
                self.advance(1, true);
            }
        }
        while let Ok(event) = self.mixer.engine.events.try_recv() {
            match event {
                Event::State(seq, s) if seq == self.mixer.engine.generation => {
                    if s.duration > 0. || s.position > 0. {
                        if let Some(stream) = self.online.stream.as_mut() {
                            // La duración puede llegar cuando el audio aún está en espera.
                            if s.playing && s.position > 0. {
                                stream.ready = true;
                                self.mixer.loading = false;
                                self.mixer.unavailable = 0;
                            }
                        } else if s.path.is_some() {
                            self.mixer.unavailable = 0;
                            self.mixer.loading = false;
                            *self.now.lock().unwrap() = s.now;
                            *self.now_album.lock().unwrap() = s.album;
                        }
                    }
                    *self.length.lock().unwrap() = s.duration;
                    *self.real_volume.lock().unwrap() = s.volume;
                    *self.position.lock().unwrap() = s.position;
                    *self.pos_clock.lock().unwrap() = s.sampled;
                    self.playing_flag.store(s.playing, Ordering::Release);
                }
                Event::End(seq, error) if seq == self.mixer.engine.generation => {
                    if error {
                        self.failed_track();
                    } else {
                        self.advance(1, true);
                    }
                }
                Event::Hold(reason) => self.mixer.online_hold = Some(reason),
                Event::Problem(seq, problem) if seq == self.mixer.engine.generation => {
                    match problem {
                        engine::Failure::Blocked(reason) => {
                            self.mixer.online_hold = Some(reason);
                            self.pause_queue(reason);
                        }
                        engine::Failure::Unavailable => self.unavailable_track(),
                    }
                }
                Event::Failed(s) => {
                    self.mixer.active = false;
                    self.mixer.loading = false;
                    self.mixer.notice = s.clone();
                    self.online.notice = s.clone();
                    self.msg = Some((false, s));
                }
                _ => (),
            }
        }
        if self.mixer.loading
            && self
                .online
                .stream
                .as_ref()
                .is_some_and(|s| !s.ready && s.started.elapsed() >= Duration::from_secs(60))
        {
            self.pause_queue("La conexión tardó más de un minuto.");
        }
        match self.mixer.preload.poll() {
            Some(preload::InstantOutcome::Ready(item)) => {
                self.mixer.preload.cancel_instant();
                let i = self.mixer.queue.insert_now(item);
                self.play_index(i);
            }
            Some(preload::InstantOutcome::Failed(err)) => {
                self.mixer.notice = format!("No se pudo preparar la canción: {err}");
                self.online.notice = self.mixer.notice.clone();
            }
            None => {}
        }
        if self.mixer.active
            && !self.mixer.loading
            && !self.aur.offline
            && self.mixer.online_hold.is_none()
            && self.mixer.preload.pending_instant.is_none()
        {
            let next_idx = self.mixer.queue.next_index();
            let n = self.mixer.queue.tracks.len();
            let candidate = if next_idx < n {
                Some(next_idx)
            } else if self.repeat && n > 0 {
                Some(0)
            } else {
                None
            };
            if let Some(idx) = candidate {
                if let Some(Item::Video(track)) = self.mixer.queue.tracks.get(idx).cloned() {
                    if self.local_copy(&track.id).is_none() {
                        let entry_id = self.mixer.queue.entry_id(idx).unwrap_or(0);
                        self.mixer.preload.ensure_background(entry_id, &track);
                    }
                }
            }
        }
    }

    pub fn poll_engine(&mut self, ctx: &egui::Context) {
        self.poll_audio();
        if self.mixer.loading
            || self.playing_flag.load(Ordering::Acquire)
            || self.mixer.preload.pending_instant.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(85));
        }
    }
}
