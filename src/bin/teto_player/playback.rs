use super::*;
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
};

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
    let mut stream = UnixStream::connect(socket).ok()?;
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
