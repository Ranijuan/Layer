//! Un proceso mpv persistente. Los eventos pertenecen a una carga concreta.
use super::*;
use serde_json::json;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::process::Stdio;

pub enum Event {
    State(u64, playback::Snapshot),
    End(u64, bool),
    Failed(String),
}
pub struct Engine {
    tx: mpsc::Sender<Value>,
    pub events: mpsc::Receiver<Event>,
    pub generation: u64,
    worker: Option<thread::JoinHandle<()>>,
}
impl Engine {
    pub fn new(volume: f32) -> Self {
        let (tx, rx) = mpsc::channel::<Value>();
        let (out, events) = mpsc::channel();
        let worker = thread::spawn(move || {
            if let Err(error) = run(volume, rx, &out) {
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
                ("bestaudio/best","ignore-config=,no-playlist=,no-cache-dir=,socket-timeout=8,retries=1,extractor-retries=1")
            } else {
                ("bestaudio","ignore-config=,no-playlist=,no-cache-dir=,socket-timeout=4,retries=0,extractor-retries=0,extractor-args=youtube:player_client=visionos;skip=hls")
            };
            opts["ytdl-format"] = format.into();
            opts["ytdl-raw-options"] = args.into();
        }
        let _ = self.tx.send(
            json!({"command":["loadfile",source,"replace",-1,opts],"request_id":self.generation}),
        );
        self.command(vec!["set_property".into(), "pause".into(), paused.into()]);
    }
    pub fn stop(&mut self) {
        self.generation += 1;
        self.command(vec!["stop".into()]);
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.tx.send(Value::Null);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn run(volume: f32, rx: mpsc::Receiver<Value>, out: &mpsc::Sender<Event>) -> std::io::Result<()> {
    let path = mpv_socket();
    // Una segunda ventana no debe apropiarse de un reproductor abierto.
    if UnixStream::connect(&path).is_ok() {
        return Err(std::io::Error::other("Ya hay una sesión de Layer abierta."));
    }
    let mut cmd = Command::new("mpv");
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
    cmd.arg("--ao=null");
    let mut child = cmd.spawn()?;
    let result = serve(&mut child, &path, rx, out);
    let _ = child.kill();
    let _ = child.wait();
    result
}

fn serve(
    child: &mut Child,
    path: &Path,
    rx: mpsc::Receiver<Value>,
    out: &mpsc::Sender<Event>,
) -> std::io::Result<()> {
    let start = Instant::now();
    let mut ipc = loop {
        if let Ok(s) = UnixStream::connect(path) {
            break s;
        }
        if start.elapsed() > Duration::from_secs(4) || child.try_wait()?.is_some() {
            return Err(std::io::Error::other("mpv no abrió el canal de audio"));
        }
        thread::sleep(Duration::from_millis(20));
    };
    ipc.set_write_timeout(Some(Duration::from_millis(300)))?;
    let input = ipc.try_clone()?;
    let (tx, replies) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(input).lines().map_while(Result::ok) {
            if let Ok(msg) = serde_json::from_str::<Value>(&line) {
                if (msg["request_id"].is_u64() || msg["event"] == "end-file")
                    && tx.send(msg).is_err()
                {
                    break;
                }
            }
        }
    });
    let mut current = None;
    let mut last = Instant::now() - Duration::from_secs(1);
    let mut interval = Duration::ZERO;
    loop {
        match rx.recv_timeout(Duration::from_millis(45)) {
            Ok(Value::Null) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(msg) => {
                if msg["request_id"].is_number() || msg["command"][0] == "stop" {
                    current = None;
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
            if let Some(seq) = reply["request_id"].as_u64() {
                if let Some(id) = reply["data"]["playlist_entry_id"].as_u64() {
                    current = Some((seq, id));
                    interval = Duration::ZERO;
                } else {
                    let _ = out.send(Event::End(seq, true));
                }
            } else if let Some((seq, id)) = current {
                if reply["event"] == "end-file" && reply["playlist_entry_id"] == id {
                    current = None;
                    if reply["reason"] != "stop" && reply["reason"] != "quit" {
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
