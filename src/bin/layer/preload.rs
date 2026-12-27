//! Precarga adaptativa de música en línea y preparación para reproducción inmediata.
//! Mantiene una caché temporal separada de la biblioteca musical.
use super::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PreloadMode {
    Off,
    Light,
    #[default]
    Smart,
    Full,
}

impl PreloadMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Desactivado",
            Self::Light => "Ligero",
            Self::Smart => "Inteligente",
            Self::Full => "Completo",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Light,
            Self::Light => Self::Smart,
            Self::Smart => Self::Full,
            Self::Full => Self::Off,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ResolvedUrl {
    pub url: String,
    pub expires_at: Option<u64>,
}

impl ResolvedUrl {
    pub fn is_valid(&self) -> bool {
        match self.expires_at {
            Some(exp) => now_unix() + 60 < exp,
            None => true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PendingInstant {
    pub req_id: u64,
    pub item: queue::Item,
    pub started: Instant,
}

#[derive(Debug)]
struct JobResult {
    req_id: u64,
    track_id: String,
    is_instant: bool,
    resolved: Option<ResolvedUrl>,
    cached_path: Option<PathBuf>,
    error: Option<String>,
}

pub struct Preloader {
    pub mode: PreloadMode,
    pub max_bytes: u64,
    resolved: HashMap<String, ResolvedUrl>,
    active_playing_id: Option<String>,
    generation: u64,
    active_cancel: Option<Arc<AtomicBool>>,
    active_job: Option<(u64, String, bool)>,
    pub pending_instant: Option<PendingInstant>,
    pub bg_target: Option<(u64, String)>,
    tx: mpsc::Sender<JobResult>,
    rx: mpsc::Receiver<JobResult>,
}

impl Default for Preloader {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            mode: PreloadMode::Smart,
            max_bytes: 256 * 1024 * 1024,
            resolved: HashMap::new(),
            active_playing_id: None,
            generation: 0,
            active_cancel: None,
            active_job: None,
            pending_instant: None,
            bg_target: None,
            tx,
            rx,
        }
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn preload_dir() -> PathBuf {
    layer::cache_dir().join("preload")
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn cached_audio_path(id: &str) -> Option<PathBuf> {
    if !valid_id(id) {
        return None;
    }
    let path = preload_dir().join(format!("{id}.audio"));
    if path
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() > 16 * 1024)
    {
        Some(path)
    } else {
        None
    }
}

pub fn extract_expire(url: &str) -> Option<u64> {
    let query = url.split_once('?')?.1;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "expire" {
                if let Ok(ts) = v.parse::<u64>() {
                    return Some(ts);
                }
            }
        }
    }
    None
}

fn evict_cache_if_needed(dir: &Path, max_bytes: u64, protect_id: Option<&str>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    let mut total: u64 = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        // Limpiar temporales .part antiguos (> 5 min) o huérfanos.
        if name.ends_with(".part") {
            let stale = meta
                .modified()
                .ok()
                .and_then(|m| m.elapsed().ok())
                .is_some_and(|e| e > Duration::from_secs(300));
            if stale {
                let _ = fs::remove_file(&path);
            }
            continue;
        }
        if !name.ends_with(".audio") {
            continue;
        }
        let len = meta.len();
        total = total.saturating_add(len);
        let stem = name.strip_suffix(".audio").unwrap_or("");
        if protect_id == Some(stem) {
            continue;
        }
        let mtime = meta.modified().unwrap_or(UNIX_EPOCH);
        files.push((path, len, mtime));
    }
    if total <= max_bytes {
        return;
    }
    files.sort_by_key(|(_, _, mtime)| *mtime);
    for (path, len, _) in files {
        if total <= max_bytes {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

fn resolve_direct_url(watch_url: &str, cancel: &AtomicBool) -> Result<ResolvedUrl, String> {
    if cancel.load(Ordering::Acquire) {
        return Err("Cancelado".into());
    }
    let mut cmd = tool_command("yt-dlp");
    cmd.args([
        "--ignore-config",
        "--no-playlist",
        "--no-cache-dir",
        "-f",
        "bestaudio/best",
        "-g",
        "--socket-timeout",
        "8",
        "--retries",
        "1",
        watch_url,
    ])
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| format!("yt-dlp: {e}"))?;
    let started = Instant::now();
    loop {
        if cancel.load(Ordering::Acquire) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Cancelado".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                let out = child
                    .wait_with_output()
                    .map_err(|e| format!("yt-dlp: {e}"))?;
                if !status.success() {
                    let err = String::from_utf8_lossy(&out.stderr);
                    return Err(err.lines().last().unwrap_or("yt-dlp falló").to_string());
                }
                let stdout = String::from_utf8_lossy(&out.stdout);
                let url = stdout
                    .lines()
                    .map(str::trim)
                    .find(|l| l.starts_with("http://") || l.starts_with("https://"))
                    .ok_or_else(|| "Sin URL de audio".to_string())?
                    .to_string();
                let expires_at = extract_expire(&url);
                return Ok(ResolvedUrl { url, expires_at });
            }
            Ok(None) => {
                if started.elapsed() > Duration::from_secs(20) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("Tiempo de espera agotado al resolver".into());
                }
                thread::sleep(Duration::from_millis(40));
            }
            Err(e) => return Err(format!("yt-dlp: {e}")),
        }
    }
}

fn download_audio_cache(
    id: &str,
    direct_url: &str,
    cancel: &AtomicBool,
    max_bytes: u64,
    protect_id: Option<&str>,
) -> Option<PathBuf> {
    if !valid_id(id) || cancel.load(Ordering::Acquire) {
        return None;
    }
    let dir = preload_dir();
    let _ = fs::create_dir_all(&dir);
    evict_cache_if_needed(&dir, max_bytes, protect_id);

    let dest = dir.join(format!("{id}.audio"));
    if dest
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() > 16 * 1024)
    {
        return Some(dest);
    }

    let part = dir.join(format!("{id}.{}.part", std::process::id()));
    let mut cmd = tool_command("curl");
    cmd.args([
        "-fsSL",
        "--max-time",
        "45",
        "--speed-limit",
        "8192",
        "--speed-time",
        "8",
        "-o",
    ])
    .arg(&part)
    .arg(direct_url)
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null());

    let mut child = cmd.spawn().ok()?;
    loop {
        if cancel.load(Ordering::Acquire) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&part);
            return None;
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success()
                    && part
                        .metadata()
                        .is_ok_and(|m| m.is_file() && m.len() > 16 * 1024)
                {
                    if fs::rename(&part, &dest).is_ok() {
                        evict_cache_if_needed(&dir, max_bytes, protect_id);
                        return Some(dest);
                    }
                }
                let _ = fs::remove_file(&part);
                return None;
            }
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(_) => {
                let _ = fs::remove_file(&part);
                return None;
            }
        }
    }
}

pub enum InstantOutcome {
    Ready(queue::Item),
    Failed(String),
}

impl Preloader {
    pub fn set_playing(&mut self, track_id: Option<String>) {
        self.active_playing_id = track_id;
    }

    pub fn cancel_active(&mut self) {
        if let Some(flag) = self.active_cancel.take() {
            flag.store(true, Ordering::Release);
        }
        self.active_job = None;
        self.bg_target = None;
    }

    pub fn cancel_instant(&mut self) {
        if self.pending_instant.is_some() {
            self.pending_instant = None;
            self.cancel_active();
        }
    }

    /// Devuelve la fuente óptima ya preparada (archivo local en caché o URL directa vigente).
    pub fn take_ready_source(&mut self, id: &str) -> Option<String> {
        if let Some(path) = cached_audio_path(id) {
            return Some(path.to_string_lossy().into_owned());
        }
        if let Some(res) = self.resolved.get(id) {
            if res.is_valid() {
                return Some(res.url.clone());
            }
        }
        self.resolved.remove(id);
        None
    }

    pub fn is_ready(&mut self, id: &str) -> bool {
        self.take_ready_source(id).is_some()
    }

    /// Solicita preparación prioritaria para "Reproducir ahora" sin interrumpir la canción actual.
    pub fn request_instant(&mut self, item: queue::Item) -> u64 {
        self.cancel_active();
        self.generation += 1;
        let req_id = self.generation;
        self.pending_instant = Some(PendingInstant {
            req_id,
            item: item.clone(),
            started: Instant::now(),
        });
        if let queue::Item::Video(track) = item {
            if let Some(url) = online::watch_url(&track) {
                // La reproducción inmediata solo espera a resolver la fuente.
                // Descargarla completa aquí retrasaría la transición hasta 45 s.
                self.spawn_job(req_id, track.id, url, true, false);
            }
        }
        req_id
    }

    /// Precarga en segundo plano la siguiente pista en línea de la cola.
    pub fn ensure_background(&mut self, entry_id: u64, track: &SearchTrack) {
        if self.mode == PreloadMode::Off || self.pending_instant.is_some() {
            return;
        }
        if self
            .bg_target
            .as_ref()
            .is_some_and(|(eid, tid)| *eid == entry_id && tid == &track.id)
        {
            return;
        }
        if self.mode == PreloadMode::Light
            && self
                .resolved
                .get(&track.id)
                .is_some_and(ResolvedUrl::is_valid)
        {
            return;
        }
        if matches!(self.mode, PreloadMode::Smart | PreloadMode::Full)
            && cached_audio_path(&track.id).is_some()
        {
            return;
        }
        let Some(url) = online::watch_url(track) else {
            return;
        };
        self.cancel_active();
        self.generation += 1;
        let req_id = self.generation;
        self.bg_target = Some((entry_id, track.id.clone()));
        let cache_audio = matches!(self.mode, PreloadMode::Smart | PreloadMode::Full);
        self.spawn_job(req_id, track.id.clone(), url, false, cache_audio);
    }

    fn spawn_job(
        &mut self,
        req_id: u64,
        track_id: String,
        watch_url: String,
        is_instant: bool,
        cache_audio: bool,
    ) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.active_cancel = Some(cancel.clone());
        self.active_job = Some((req_id, track_id.clone(), is_instant));
        let tx = self.tx.clone();
        let max_bytes = if self.mode == PreloadMode::Full {
            512 * 1024 * 1024
        } else {
            self.max_bytes
        };
        let protect = self.active_playing_id.clone();
        let existing_resolved = self
            .resolved
            .get(&track_id)
            .filter(|r| r.is_valid())
            .cloned();

        thread::spawn(move || {
            let resolved = match existing_resolved {
                Some(r) => Ok(r),
                None => resolve_direct_url(&watch_url, &cancel),
            };
            match resolved {
                Ok(res) => {
                    let cached_path = if cache_audio && !cancel.load(Ordering::Acquire) {
                        download_audio_cache(
                            &track_id,
                            &res.url,
                            &cancel,
                            max_bytes,
                            protect.as_deref(),
                        )
                    } else {
                        None
                    };
                    let _ = tx.send(JobResult {
                        req_id,
                        track_id,
                        is_instant,
                        resolved: Some(res),
                        cached_path,
                        error: None,
                    });
                }
                Err(err) => {
                    let _ = tx.send(JobResult {
                        req_id,
                        track_id,
                        is_instant,
                        resolved: None,
                        cached_path: None,
                        error: Some(err),
                    });
                }
            }
        });
    }

    pub fn poll(&mut self) -> Option<InstantOutcome> {
        let mut outcome = None;
        while let Ok(res) = self.rx.try_recv() {
            if res.req_id != self.generation {
                // Descartar resultados obsoletos de solicitudes anteriores.
                continue;
            }
            self.active_job = None;
            self.active_cancel = None;
            if let Some(resolved) = res.resolved {
                self.resolved.insert(res.track_id.clone(), resolved);
            }
            if res.is_instant {
                if let Some(pending) = self.pending_instant.take() {
                    if pending.req_id == res.req_id {
                        if res.cached_path.is_some()
                            || self
                                .resolved
                                .get(&res.track_id)
                                .is_some_and(ResolvedUrl::is_valid)
                        {
                            outcome = Some(InstantOutcome::Ready(pending.item));
                        } else {
                            outcome = Some(InstantOutcome::Failed(
                                res.error
                                    .unwrap_or_else(|| "No se pudo preparar la canción.".into()),
                            ));
                        }
                    }
                }
            }
        }
        outcome
    }

    pub fn status_text(&self) -> Option<String> {
        self.pending_instant.as_ref().map(|p| {
            format!(
                "Preparando ({} s): {}…",
                p.started.elapsed().as_secs(),
                p.item.label()
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_expire_parses_youtube_timestamp() {
        let url = "https://rr1---sn.googlevideo.com/videoplayback?expire=1799999999&itag=251";
        assert_eq!(extract_expire(url), Some(1799999999));
        assert_eq!(extract_expire("https://example.com/audio.mp3"), None);
    }

    #[test]
    fn cache_eviction_respects_limit_and_protects_playing() {
        let dir = std::env::temp_dir().join(format!("layer-preload-evict-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("playing.audio"), vec![1u8; 20_000]).unwrap();
        thread::sleep(Duration::from_millis(20));
        fs::write(dir.join("old.audio"), vec![2u8; 20_000]).unwrap();
        thread::sleep(Duration::from_millis(20));
        fs::write(dir.join("part.part"), vec![3u8; 10_000]).unwrap();

        evict_cache_if_needed(&dir, 25_000, Some("playing"));
        assert!(dir.join("playing.audio").exists());
        assert!(!dir.join("old.audio").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_generation_never_triggers_instant_ready() {
        let mut p = Preloader::default();
        let req1 = p.request_instant(queue::Item::Local(PathBuf::from("a.mp3")));
        let req2 = p.request_instant(queue::Item::Local(PathBuf::from("b.mp3")));
        assert!(req2 > req1);
        let _ = p.tx.send(JobResult {
            req_id: req1,
            track_id: "old".into(),
            is_instant: true,
            resolved: Some(ResolvedUrl {
                url: "https://example.com/a".into(),
                expires_at: None,
            }),
            cached_path: None,
            error: None,
        });
        assert!(p.poll().is_none());
        assert!(p.pending_instant.as_ref().is_some_and(|x| x.req_id == req2));
    }
}
