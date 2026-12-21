use super::*;
use std::io::{BufRead, BufReader, Read, Write};

#[cfg(unix)]
pub(super) struct IpcStream(std::os::unix::net::UnixStream);

#[cfg(unix)]
impl IpcStream {
    pub fn connect(path: &Path) -> std::io::Result<Self> {
        std::os::unix::net::UnixStream::connect(path).map(Self)
    }
    pub fn try_clone(&self) -> std::io::Result<Self> {
        self.0.try_clone().map(Self)
    }
    pub fn set_read_timeout(&self, dur: Option<Duration>) -> std::io::Result<()> {
        self.0.set_read_timeout(dur)
    }
    pub fn set_write_timeout(&self, dur: Option<Duration>) -> std::io::Result<()> {
        self.0.set_write_timeout(dur)
    }
}

#[cfg(unix)]
impl Read for IpcStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }
}

/// Named pipe de Windows. Una lectura bloqueada frenaría las escrituras del
/// mismo canal, así que solo se lee cuando ya hay datos.
#[cfg(windows)]
pub(super) struct IpcStream(fs::File, std::cell::Cell<Option<Duration>>);

#[cfg(windows)]
impl IpcStream {
    pub fn connect(path: &Path) -> std::io::Result<Self> {
        let file = fs::OpenOptions::new().read(true).write(true).open(path)?;
        Ok(Self(file, Default::default()))
    }
    pub fn try_clone(&self) -> std::io::Result<Self> {
        Ok(Self(self.0.try_clone()?, self.1.clone()))
    }
    pub fn set_read_timeout(&self, dur: Option<Duration>) -> std::io::Result<()> {
        self.1.set(dur);
        Ok(())
    }
    pub fn set_write_timeout(&self, _dur: Option<Duration>) -> std::io::Result<()> {
        Ok(())
    }
    fn available(&self) -> std::io::Result<u32> {
        use std::os::windows::io::{AsRawHandle, RawHandle};
        #[link(name = "kernel32")]
        extern "system" {
            fn PeekNamedPipe(
                pipe: RawHandle,
                buffer: *mut u8,
                size: u32,
                read: *mut u32,
                available: *mut u32,
                left: *mut u32,
            ) -> i32;
        }
        let mut available = 0;
        // SAFETY: handle abierto; solo se escribe en `available`.
        let ok = unsafe {
            PeekNamedPipe(
                self.0.as_raw_handle(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut available,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(available)
    }
}

#[cfg(windows)]
impl Read for IpcStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let start = Instant::now();
        while self.available()? == 0 {
            if self.1.get().is_some_and(|limit| start.elapsed() >= limit) {
                return Err(std::io::ErrorKind::TimedOut.into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        self.0.read(buf)
    }
}

impl Write for IpcStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

pub(super) struct Snapshot {
    pub entry_id: Option<u64>,
    pub sampled: Instant,
    pub path: Option<PathBuf>,
    pub now: String,
    pub album: String,
    pub duration: f32,
    pub position: f32,
    pub volume: Option<f32>,
    pub playing: bool,
}
pub(super) fn read(socket: &Path) -> Option<Snapshot> {
    let mut stream = IpcStream::connect(socket).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_millis(250)))
        .ok()?;
    stream
        .set_write_timeout(Some(Duration::from_millis(150)))
        .ok()?;
    for (id, name) in [
        "path",
        "metadata",
        "duration",
        "time-pos",
        "volume",
        "pause",
        "idle-active",
        "playlist/0/id",
        "paused-for-cache",
    ]
    .iter()
    .enumerate()
    {
        writeln!(
            stream,
            "{}",
            serde_json::json!({"command":["get_property",name],"request_id":id})
        )
        .ok()?;
    }
    let mut reader = BufReader::new(stream);
    let mut data = HashMap::new();
    let start = Instant::now();
    while data.len() < 9 && start.elapsed() < Duration::from_millis(600) {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        if let Ok(v) = serde_json::from_str::<Value>(&line) {
            if let Some(id) = v["request_id"].as_u64() {
                if id < 9 {
                    data.insert(id, v["data"].clone());
                }
            }
        }
    }
    if data.len() != 9 {
        return None;
    }
    let path = data[&0].as_str().map(PathBuf::from);
    let metadata = &data[&1];
    let get = |key: &str| {
        metadata
            .as_object()
            .and_then(|m| m.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)))
            .and_then(|(_, v)| v.as_str())
            .unwrap_or("")
    };
    let title = get("title");
    let artist = get("artist");
    let title = if title.is_empty() {
        path.as_deref().map(song_name).unwrap_or_default()
    } else {
        title.into()
    };
    let now = if artist.is_empty() {
        title
    } else {
        format!("{artist} - {title}")
    };
    Some(Snapshot {
        entry_id: data[&7].as_u64(),
        sampled: Instant::now(),
        path,
        now,
        album: get("album").into(),
        duration: data[&2].as_f64().unwrap_or(0.0) as f32,
        position: data[&3].as_f64().unwrap_or(0.0) as f32,
        volume: data[&4].as_f64().map(|v| (v / 100.0) as f32),
        playing: data[&5].as_bool() == Some(false)
            && data[&6].as_bool() == Some(false)
            && data[&8] != true
            && data[&3].is_number(),
    })
}
