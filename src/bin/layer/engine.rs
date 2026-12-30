//! Un proceso mpv persistente. Los eventos pertenecen a una carga concreta.
use super::*;
use serde_json::json;
use std::io::{BufRead, BufReader, Write};
use std::process::Stdio;

pub enum Event {
    State(u64, playback::Snapshot),
    End(u64, bool),
    Problem(u64, Failure),
    Hold(&'static str),
    Failed(String),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Blocked(&'static str),
    Unavailable,
}

// Los mensajes de mpv pueden contener direcciones temporales. Solo conservar
// la categoría de error de la carga actual. Un límite prevalece sobre un 404.
fn classify(previous: Option<Failure>, line: &str) -> Option<Failure> {
    if matches!(previous, Some(Failure::Blocked(_))) {
        return previous;
    }
    if let Some(notice) = access_notice(line) {
        return Some(Failure::Blocked(notice));
    }
    let text = line.to_ascii_lowercase();
    if [
        "video unavailable",
        "private video",
        "has been removed",
        "confirm your age",
    ]
    .iter()
    .any(|part| text.contains(part))
    {
        return Some(Failure::Unavailable);
    }
    previous
}

pub struct Engine {
    tx: mpsc::Sender<Value>,
    pub events: mpsc::Receiver<Event>,
    pub generation: u64,
    worker: Option<thread::JoinHandle<()>>,
}
impl Engine {
    pub fn new(volume: f32) -> Self {
        Self::start(volume, mpv_socket())
    }

    fn start(volume: f32, path: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel::<Value>();
        let (out, events) = mpsc::channel();
        let worker = thread::spawn(move || {
            if let Err(error) = run(volume, rx, &out, path) {
                let _ = out.send(Event::Failed(error.to_string()));
            }
        });
        Self {
            tx,
            events,
            generation: 0,
            worker: Some(worker),
        }
    }
    pub fn command(&self, command: Vec<Value>) {
        let _ = self.tx.send(json!({"command":command}));
    }
    pub fn load(&mut self, source: &str, start: f32, paused: bool, remote: bool, regular: bool) {
        self.generation += 1;
        let mut opts = json!({"start":format!("{start:.3}")});
        if remote {
            let (format, args) = if regular {
                ("bestaudio/best","ignore-config=,no-playlist=,no-cache-dir=,socket-timeout=8,retries=0,extractor-retries=0")
            } else {
                ("bestaudio","ignore-config=,no-playlist=,no-cache-dir=,socket-timeout=4,retries=0,extractor-retries=0,extractor-args=youtube:player_client=visionos;skip=hls")
            };
            opts["ytdl-format"] = format.into();
            opts["ytdl-raw-options"] = args.into();
        }
        // mpv 0.38 insertó «index» antes de «options». Por nombre sirve también en 0.37.
        let _ = self.tx.send(json!({
            "command": {"name":"loadfile", "url":source, "flags":"replace", "options":opts},
            "request_id": self.generation,
        }));
        self.command(vec!["set_property".into(), "pause".into(), paused.into()]);
    }
    pub fn stop(&mut self) {
        self.generation += 1;
        self.command(vec!["stop".into()]);
    }

    pub fn shutdown(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = self.tx.send(Value::Null);
            let _ = worker.join();
        }
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn run(
    volume: f32,
    rx: mpsc::Receiver<Value>,
    out: &mpsc::Sender<Event>,
    path: PathBuf,
) -> std::io::Result<()> {
    // El candado protege la cola. Si el canal ya existe no sabemos a quién
    // pertenece: no enviar órdenes a ese reproductor ni reemplazar su socket.
    let path = available_socket(path)?;
    let mut cmd = tool_command("mpv");
    // Layer ya dibuja la interfaz y los vídeos. En Windows, el modo gráfico
    // de mpv puede quedarse abierto después de terminar el audio.
    #[cfg(windows)]
    cmd.args([
        "--player-operation-mode=cplayer",
        "--vo=null",
        "--force-window=no",
    ]);
    cmd.args([
        "--no-config",
        "--no-terminal",
        "--no-video",
        "--idle=yes",
        "--no-audio-display",
        "--no-save-position-on-quit",
        "--ytdl=yes",
        "--cache-secs=12",
        "--cache-on-disk=no",
        "--demuxer-max-bytes=6MiB",
        "--demuxer-max-back-bytes=1MiB",
        "--script-opts=ytdl_hook-try_ytdl_first=yes,ytdl_hook-all_formats=no",
    ])
    .arg(format!("--input-ipc-server={}", path.display()))
    .arg(format!("--volume={}", (volume * 100.).round()))
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(test)]
    {
        cmd.arg("--ao=null");
        if std::env::var_os("LAYER_QUEUE_LAB").is_some() {
            // La prueba usa únicamente el simulador local y no navega al vídeo.
            cmd.arg("--script-opts-append=ytdl_hook-ytdl_path=layer-resolver-test")
                .arg("--http-proxy=http://127.0.0.1:1");
        }
    }
    let mut child = cmd.spawn()?;
    // Solo el mpv que acabamos de lanzar y sus hijos. El actualizador queda fuera.
    #[cfg(windows)]
    let _job = match mpv_job(&child) {
        Ok(job) => job,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    let result = serve(&mut child, &path, rx, out);
    let _ = child.kill();
    let _ = child.wait();
    result
}

#[cfg(windows)]
fn mpv_job(child: &Child) -> std::io::Result<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::JobObjects::*;

    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: el handle nuevo es privado, no heredable y tiene un solo dueño.
    // El hijo y la estructura de límites viven durante ambas llamadas.
    unsafe {
        let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if raw.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let job = OwnedHandle::from_raw_handle(raw);
        if SetInformationJobObject(
            raw,
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&limits).cast(),
            std::mem::size_of_val(&limits) as u32,
        ) == 0
            || AssignProcessToJobObject(raw, child.as_raw_handle()) == 0
        {
            return Err(std::io::Error::last_os_error());
        }
        Ok(job)
    }
}

fn available_socket(path: PathBuf) -> std::io::Result<PathBuf> {
    let free = |p: &Path| {
        playback::IpcStream::connect(p).is_err_and(|error| {
            matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
            )
        })
    };
    if free(&path) {
        return Ok(path);
    }
    let alternate = path.with_extension(format!("{}.ipc", std::process::id()));
    if !free(&alternate) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AddrInUse,
            "Los dos canales de audio están ocupados",
        ));
    }
    Ok(alternate)
}

fn serve(
    child: &mut Child,
    path: &Path,
    rx: mpsc::Receiver<Value>,
    out: &mpsc::Sender<Event>,
) -> std::io::Result<()> {
    let start = Instant::now();
    let mut ipc = loop {
        if let Ok(s) = playback::IpcStream::connect(path) {
            break s;
        }
        if start.elapsed() > Duration::from_secs(4) || child.try_wait()?.is_some() {
            return Err(std::io::Error::other("mpv no abrió el canal de audio"));
        }
        thread::sleep(Duration::from_millis(20));
    };
    ipc.set_write_timeout(Some(Duration::from_millis(300)))?;
    writeln!(
        ipc,
        "{}",
        json!({"command":["request_log_messages","error"]})
    )?;
    let input = ipc.try_clone()?;
    let (tx, replies) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(input).lines().map_while(Result::ok) {
            if let Ok(msg) = serde_json::from_str::<Value>(&line) {
                if (msg["request_id"].as_u64().is_some_and(|id| id > 0)
                    || msg["event"] == "start-file"
                    || msg["event"] == "end-file"
                    || (msg["event"] == "log-message"
                        && (msg["prefix"] == "ytdl_hook"
                            || msg["text"].as_str().and_then(access_notice).is_some())))
                    && tx.send(msg).is_err()
                {
                    break;
                }
            }
        }
    });
    let mut current = None;
    let mut failure = None;
    let mut started = None;
    let mut requested = None;
    let mut last = Instant::now() - Duration::from_secs(1);
    let mut interval = Duration::ZERO;
    loop {
        match rx.recv_timeout(Duration::from_millis(45)) {
            Ok(Value::Null) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                let _ = writeln!(ipc, "{}", json!({"command":["quit"]}));
                break;
            }
            Ok(msg) => {
                if msg["request_id"].is_number() || msg["command"][0] == "stop" {
                    current = None;
                    failure = None;
                    started = None;
                    requested = msg["request_id"].as_u64();
                }
                writeln!(ipc, "{msg}")?;
                interval = Duration::ZERO;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if child.try_wait()?.is_some() {
            return Err(std::io::Error::other("mpv se cerró"));
        }
        for reply in replies.try_iter() {
            // Un aviso del proveedor también puede llegar después de pulsar
            // Siguiente. Impide consultas futuras sin detener la nueva canción.
            if reply["event"] == "log-message" {
                if let Some(reason) = reply["text"].as_str().and_then(access_notice) {
                    let _ = out.send(Event::Hold(reason));
                }
            }
            if let Some(seq) = reply["request_id"].as_u64() {
                if requested != Some(seq) {
                    continue;
                }
                if let Some(id) = reply["data"]["playlist_entry_id"].as_u64() {
                    current = Some((seq, id));
                    failure = None;
                    interval = Duration::ZERO;
                } else {
                    let _ = out.send(Event::End(seq, true));
                }
            } else if reply["event"] == "start-file" {
                started = reply["playlist_entry_id"].as_u64();
                failure = None;
            } else if let Some((seq, id)) = current {
                if reply["event"] == "log-message" && started == Some(id) {
                    failure = classify(failure, reply["text"].as_str().unwrap_or_default());
                } else if reply["event"] == "end-file" && reply["playlist_entry_id"] == id {
                    current = None;
                    if let Some(reason) = failure.take().filter(|_| reply["reason"] == "error") {
                        let _ = out.send(Event::Problem(seq, reason));
                    } else if reply["reason"] != "stop" && reply["reason"] != "quit" {
                        let _ = out.send(Event::End(seq, reply["reason"] == "error"));
                    }
                }
            }
        }
        if let Some((seq, id)) = current {
            if last.elapsed() >= interval {
                last = Instant::now();
                interval = Duration::from_millis(135);
                if let Some(state) = playback::read(path).filter(|s| s.entry_id == Some(id)) {
                    if !state.playing && state.duration > 0. {
                        interval = Duration::from_millis(400);
                    }
                    if out.send(Event::State(seq, state)).is_err() {
                        break;
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_names_options_and_preserves_request_order() {
        let (tx, rx) = mpsc::channel();
        let mut engine = Engine {
            tx,
            events: mpsc::channel().1,
            generation: 0,
            worker: None,
        };
        engine.load("Música con espacios.mp3", 0.25, true, false, false);
        engine.load("https://example.invalid/audio", 0., false, true, true);
        let messages: Vec<_> = rx.try_iter().collect();
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[0]["request_id"], 1);
        assert_eq!(
            messages[0]["command"],
            json!({"name":"loadfile","url":"Música con espacios.mp3","flags":"replace",
                   "options":{"start":"0.250"}})
        );
        assert_eq!(
            messages[1]["command"],
            json!(["set_property", "pause", true])
        );
        assert_eq!(messages[2]["request_id"], 2);
        let opts = &messages[2]["command"]["options"];
        assert_eq!(opts["ytdl-format"], "bestaudio/best");
        assert!(opts["ytdl-raw-options"].is_string());
        assert_eq!(
            messages[3]["command"],
            json!(["set_property", "pause", false])
        );
    }

    #[test]
    fn last_load_advances_and_finishes_on_the_same_engine() {
        let pid = std::process::id();
        #[cfg(windows)]
        let path = PathBuf::from(format!(r"\\.\pipe\layer-load-{pid}"));
        #[cfg(unix)]
        let path = std::env::temp_dir().join(format!("load-{pid}.sock"));
        let mut engine = Engine::start(0., path.clone());
        wait_for_socket(&engine, &path);
        let tone = "av://lavfi:sine=frequency=440:duration=1.5";
        engine.load(tone, 0., true, false, false);
        engine.load(tone, 0., false, false, false);
        let last = engine.generation;
        let limit = Instant::now() + Duration::from_secs(8);
        let mut advanced = false;
        loop {
            let remaining = limit.saturating_duration_since(Instant::now());
            match engine
                .events
                .recv_timeout(remaining)
                .expect("sin fin de pista")
            {
                Event::State(seq, state) if seq == last => {
                    advanced |= state.playing && state.position > 0.;
                }
                Event::End(seq, error) if seq == last => {
                    assert!(!error && advanced, "mpv no reprodujo la última carga");
                    break;
                }
                Event::Failed(error) => panic!("mpv: {error}"),
                _ => {}
            }
        }
        engine.shutdown();
        assert!(playback::IpcStream::connect(&path).is_err());
    }

    #[test]
    fn free_lock_allows_start_with_an_unrelated_mpv() {
        let pid = std::process::id();
        let lock_path = std::env::temp_dir().join(format!("instance-{pid}.lock"));
        #[cfg(windows)]
        let path = PathBuf::from(format!(r"\\.\pipe\layer-busy-{pid}"));
        #[cfg(unix)]
        let path = std::env::temp_dir().join(format!("busy-{pid}.sock"));
        let mut other = Engine::start(0., path.clone());
        wait_for_socket(&other, &path);
        let lock = acquire_instance_lock(&lock_path).unwrap().unwrap();
        assert!(acquire_instance_lock(&lock_path).unwrap().is_none());
        let alternate = available_socket(path.clone()).unwrap();
        assert_ne!(alternate, path);
        let mut own = Engine::start(0., path.clone());
        wait_for_socket(&own, &alternate);
        own.shutdown();
        assert!(playback::IpcStream::connect(&alternate).is_err());
        assert!(playback::IpcStream::connect(&path).is_ok());
        other.shutdown();
        drop(lock);
        assert!(acquire_instance_lock(&lock_path).unwrap().is_some());
        fs::remove_file(lock_path).unwrap();
    }

    #[test]
    fn shutdown_waits_for_mpv_before_restart() {
        #[cfg(windows)]
        let path = PathBuf::from(format!(r"\\.\pipe\layer-close-{}", std::process::id()));
        #[cfg(unix)]
        let path = std::env::temp_dir().join(format!("close-{}.sock", std::process::id()));
        let mut engine = Engine::start(0., path.clone());
        wait_for_socket(&engine, &path);
        engine.shutdown();
        assert!(engine.worker.is_none());
        assert!(playback::IpcStream::connect(&path).is_err());
    }

    fn wait_for_socket(engine: &Engine, path: &Path) {
        let limit = Instant::now() + Duration::from_secs(8);
        while playback::IpcStream::connect(path).is_err() {
            if let Ok(Event::Failed(error)) = engine.events.try_recv() {
                panic!("mpv: {error}");
            }
            assert!(Instant::now() < limit, "mpv no abrió el canal de prueba");
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn provider_blocks_have_priority_across_lines() {
        for text in [
            "HTTP 429",
            "Too Many Requests",
            "Sign in to confirm you're not a bot",
            "Video unavailable. Try again later",
            "HTTP Error 429: Too Many Requests",
        ] {
            let dead = classify(None, "ERROR: Private video");
            assert_eq!(dead, Some(Failure::Unavailable));
            let blocked = classify(dead, text);
            assert!(matches!(blocked, Some(Failure::Blocked(_))));
            assert_eq!(classify(blocked, "Video unavailable"), blocked);
        }
        assert_eq!(classify(None, "Temporary failure in name resolution"), None);
    }
}
