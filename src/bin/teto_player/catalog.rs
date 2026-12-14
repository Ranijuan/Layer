use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
use teto_suite::{conf_dir, music_dir, song_name};

fn catalog_path() -> PathBuf {
    conf_dir().join("teto-player-biblioteca.json")
}

fn file_stamp(path: &Path) -> Option<(u64, String)> {
    let info = fs::metadata(path).ok()?;
    let modified = info.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((info.len(), modified.as_nanos().to_string()))
}

pub(super) fn load_tags(songs: &[PathBuf]) -> HashMap<PathBuf, (String, String)> {
    let Some(root) = music_dir().canonicalize().ok() else {
        return HashMap::new();
    };
    let Some(data): Option<Value> = fs::read_to_string(catalog_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
    else {
        return HashMap::new();
    };
    if data["root"].as_str() != root.to_str() {
        return HashMap::new();
    }
    let by_name: HashMap<_, _> = data["tracks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| Some((row["file"].as_str()?, row)))
        .collect();
    songs
        .iter()
        .filter_map(|path| {
            let row = by_name.get(path.file_name()?.to_str()?)?;
            let (size, modified) = file_stamp(path)?;
            if row["size"].as_u64() != Some(size) || row["modified"].as_str() != Some(&modified) {
                return None;
            }
            Some((
                path.clone(),
                (
                    row["artist"].as_str()?.into(),
                    row["album"].as_str()?.into(),
                ),
            ))
        })
        .collect()
}

pub(super) fn write(
    songs: &[PathBuf],
    tags: &HashMap<PathBuf, (String, String)>,
) -> std::io::Result<()> {
    let root = music_dir().canonicalize()?;
    let tracks: Vec<_> = songs
        .iter()
        .filter_map(|path| {
            let file = path.file_name()?.to_str()?;
            let cached = tags.get(path);
            let fallback;
            let (artist, album) = if let Some(tags) = cached {
                tags
            } else {
                fallback = super::fallback_tags(path);
                &fallback
            };
            let mut track =
                json!({"file": file, "title": song_name(path), "artist": artist, "album": album});
            if let Some((size, modified)) = cached.and_then(|_| file_stamp(path)) {
                track["size"] = json!(size);
                track["modified"] = json!(modified);
            }
            Some(track)
        })
        .collect();
    super::queue::atomic_write(
        &catalog_path(),
        &json!({"root": root, "tracks": tracks}).to_string(),
    )
}
