use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    time::Duration,
};

const MAX_REPLY: u64 = 4 * 1024 * 1024;

pub(super) struct ResumeQueue {
    pub tracks: Vec<PathBuf>,
    pub index: usize,
    pub exact_order: bool,
}

fn from_live(playlist: &[Value], root: &Path) -> Option<Value> {
    let resolved_root = root.canonicalize().ok()?;
    let current = playlist.iter().find(|item| item["current"] == true)?;
    // Cuando mpv está saltando a otra canción, espera una lectura estable.
    if current["playing"] != true {
        return None;
    }
    let tracks = playlist
        .iter()
        .map(|item| {
            let path = Path::new(item["filename"].as_str()?);
            let parent = path.parent()?;
            if parent != root
                && parent != resolved_root
                && parent.canonicalize().ok()? != resolved_root
            {
                return None;
            }
            Some(path.file_name()?.to_str()?)
        })
        .collect::<Option<Vec<_>>>()?;
    let index = playlist.iter().position(|item| item["current"] == true)?;
    Some(json!({"tracks": tracks, "index": index}))
}

pub(super) fn read_live(socket: &Path, root: &Path) -> Option<String> {
    let mut client = UnixStream::connect(socket).ok()?;
    let timeout = Some(Duration::from_millis(150));
    client.set_read_timeout(timeout).ok()?;
    client.set_write_timeout(timeout).ok()?;
    client
        .write_all(b"{\"command\":[\"get_property\",\"playlist\"],\"request_id\":1}\n")
        .ok()?;
    for reply in BufReader::new(client.take(MAX_REPLY)).split(b'\n').take(20) {
        let reply: Value = serde_json::from_slice(&reply.ok()?).ok()?;
        if reply["request_id"] == 1 {
            if reply["error"] != "success" {
                return None;
            }
            return from_live(reply["data"].as_array()?, root).map(|queue| queue.to_string());
        }
    }
    None
}

pub(super) fn load(saved: &Value, root: &Path, last_name: Option<&str>) -> Option<ResumeQueue> {
    let exact_order = saved.is_object();
    let names = if exact_order { &saved["tracks"] } else { saved };
    let saved_index = saved["index"].as_u64();
    let mut tracks = Vec::new();
    let mut index = None;
    let mut matching_name = None;
    for (i, name) in names.as_array().into_iter().flatten().enumerate() {
        let Some(name) = name.as_str() else { continue };
        let path = Path::new(name);
        if path.file_name().and_then(|p| p.to_str()) != Some(name) {
            continue;
        }
        let track = root.join(path);
        if !track.is_file() {
            continue;
        }
        if saved_index == Some(i as u64) {
            index = Some(tracks.len());
        }
        if matching_name.is_none() && last_name == Some(name) {
            matching_name = Some(tracks.len());
        }
        tracks.push(track);
    }
    if let Some(index) = index.or(matching_name) {
        return Some(ResumeQueue {
            tracks,
            index,
            exact_order,
        });
    }
    let name = last_name?;
    let path = Path::new(name);
    if path.file_name().and_then(|p| p.to_str()) != Some(name) {
        return None;
    }
    let track = root.join(path);
    track.is_file().then(|| ResumeQueue {
        tracks: vec![track],
        index: 0,
        exact_order: false,
    })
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

    // El propio código fuente sirve como archivo local existente para las pruebas del formato.
    fn fixture() -> (PathBuf, &'static str) {
        (
            Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bin/teto_player"),
            "queue.rs",
        )
    }

    #[test]
    fn restores_the_exact_occurrence_after_skipping_missing_files() {
        let (root, song) = fixture();
        let saved = json!({"tracks": ["missing.mp3", song, "../teto-player.rs", song], "index": 3});
        let queue = load(&saved, &root, Some(song)).unwrap();
        assert_eq!(queue.tracks, vec![root.join(song), root.join(song)]);
        assert_eq!(queue.index, 1);
        assert!(queue.exact_order);
    }

    #[test]
    fn restores_existing_legacy_state() {
        let (root, song) = fixture();
        let queue = load(&json!(["missing.mp3", song]), &root, Some(song)).unwrap();
        assert_eq!(queue.tracks, vec![root.join(song)]);
        assert_eq!(queue.index, 0);
        assert!(!queue.exact_order);
    }

    #[test]
    fn transition_does_not_replace_the_last_stable_snapshot() {
        let (root, song) = fixture();
        let file = root.join(song);
        let first = json!({"filename": file, "playing": true});
        let second = json!({"filename": file, "current": true});
        assert!(from_live(&[first, second], &root).is_none());
        let stable =
            json!([{"filename": file}, {"filename": file, "current": true, "playing": true}]);
        assert_eq!(
            from_live(stable.as_array().unwrap(), &root),
            Some(json!({"tracks": [song, song], "index": 1}))
        );
    }
}
