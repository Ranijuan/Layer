use layer::{conf_dir, music_dir, song_name};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

fn catalog_path() -> PathBuf {
    conf_dir().join("layer-biblioteca.json")
}

fn file_stamp(path: &Path) -> Option<(u64, String)> {
    let info = fs::metadata(path).ok()?;
    if !info.is_file() {
        return None;
    }
    let modified = info.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((info.len(), modified.as_nanos().to_string()))
}

type Stamp = (u64, String);

#[derive(Clone)]
struct Entry {
    tags: (String, String),
    stamp: Option<Stamp>,
    youtube: Option<String>,
}

#[derive(Clone, Default)]
pub(super) struct Catalog {
    files: HashMap<PathBuf, Entry>,
    copies: HashMap<String, PathBuf>,
}

impl Catalog {
    fn insert(&mut self, path: PathBuf, entry: Entry) {
        if let Some(old) = self
            .files
            .get(&path)
            .and_then(|record| record.youtube.as_ref())
        {
            if self.copies.get(old) == Some(&path) {
                self.copies.remove(old);
            }
        }
        if let Some(id) = &entry.youtube {
            self.copies.insert(id.clone(), path.clone());
        }
        self.files.insert(path, entry);
    }

    pub fn get(&self, path: &Path) -> Option<&(String, String)> {
        self.files.get(path).map(|entry| &entry.tags)
    }

    pub fn candidate(&self, id: &str) -> Option<(PathBuf, Stamp)> {
        let path = self.copies.get(id)?;
        Some((path.clone(), self.files.get(path)?.stamp.clone()?))
    }

    #[cfg(test)]
    pub fn simulate_bad_copy(&mut self, path: &Path, id: &str) {
        self.insert(
            path.to_owned(),
            Entry {
                tags: super::fallback_tags(path),
                stamp: file_stamp(path),
                youtube: Some(id.into()),
            },
        );
    }

    pub fn reject(&mut self, id: &str) {
        self.copies.remove(id);
    }
}

pub(super) fn valid_copy((path, stamp): (PathBuf, Stamp)) -> Option<PathBuf> {
    (stamp.0 > 0 && file_stamp(&path).as_ref() == Some(&stamp)).then_some(path)
}

fn source(tags: &Value) -> Option<String> {
    // Aceptar una URL original completa, nunca el título o un enlace de la descripción.
    let mut found = None;
    for key in ["purl", "comment", "source", "url"] {
        if let Some(url) = tags[key]
            .as_str()
            .and_then(super::video_source::youtube_url)
        {
            let (_, id) = url.split_once("?v=")?;
            if found.as_deref().is_some_and(|other| other != id) {
                return None;
            }
            found = Some(id.to_owned());
        }
    }
    found
}

// Un solo ffprobe para etiquetas y origen. La lectura ocurre fuera de la interfaz.
pub(super) fn scan(path: &Path, catalog: &std::sync::Mutex<Catalog>) {
    let stamp = file_stamp(path);
    let mut cmd = layer::tool_command("ffprobe");
    cmd.args([
        "-v",
        "error",
        "-show_entries",
        "format_tags=artist,album,purl,comment,source,url",
        "-of",
        "json",
    ])
    .arg(path);
    let data = layer::output_with_timeout(&mut cmd, std::time::Duration::from_secs(8))
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| serde_json::from_slice::<Value>(&out.stdout).ok())
        .filter(|_| stamp.is_some() && file_stamp(path) == stamp);
    let tags = &data.as_ref().unwrap_or(&Value::Null)["format"]["tags"];
    let tag = |name: &str| tags[name].as_str().map(str::trim).filter(|s| !s.is_empty());
    let artist = tag("artist")
        .map(str::to_owned)
        .unwrap_or_else(|| super::fallback_tags(path).0);
    let album = tag("album").unwrap_or("Sencillos").to_owned();
    let entry = Entry {
        tags: (artist, album),
        stamp: data.as_ref().and(stamp),
        youtube: source(tags),
    };
    catalog.lock().unwrap().insert(path.to_owned(), entry);
}

pub(super) fn load_tags(songs: &[PathBuf]) -> Catalog {
    let mut index = Catalog::default();
    let Some(root) = music_dir().canonicalize().ok() else {
        return index;
    };
    let Some(data): Option<Value> = fs::read_to_string(catalog_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
    else {
        return index;
    };
    if data["root"].as_str() != root.to_str() {
        return index;
    }
    let by_name: HashMap<_, _> = data["tracks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| Some((row["file"].as_str()?, row)))
        .collect();
    for path in songs {
        let Some(row) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| by_name.get(n))
        else {
            continue;
        };
        // Una entrada de E5 aún no tiene origen. Se migra en el escaneo de fondo.
        let Some(id) = row.get("youtube") else {
            continue;
        };
        let Some((size, modified)) = file_stamp(path) else {
            continue;
        };
        if row["size"].as_u64() != Some(size) || row["modified"].as_str() != Some(&modified) {
            continue;
        }
        if let (Some(artist), Some(album)) = (row["artist"].as_str(), row["album"].as_str()) {
            index.insert(
                path.clone(),
                Entry {
                    tags: (artist.into(), album.into()),
                    stamp: Some((size, modified)),
                    youtube: id.as_str().map(str::to_owned),
                },
            );
        }
    }
    index
}

pub(super) fn write(songs: &[PathBuf], catalog: &Catalog) -> std::io::Result<()> {
    let root = music_dir().canonicalize()?;
    let tracks: Vec<_> = songs
        .iter()
        .filter_map(|path| {
            let file = path.file_name()?.to_str()?;
            let fallback;
            let (artist, album) = if let Some(tags) = catalog.get(path) {
                tags
            } else {
                fallback = super::fallback_tags(path);
                &fallback
            };
            let mut track =
                json!({"file": file, "title": song_name(path), "artist": artist, "album": album});
            if let Some(entry) = catalog.files.get(path) {
                if let Some((size, modified)) = &entry.stamp {
                    track["size"] = json!(size);
                    track["modified"] = json!(modified);
                    track["youtube"] = json!(entry.youtube);
                }
            }
            Some(track)
        })
        .collect();
    super::queue::atomic_write(
        &catalog_path(),
        &json!({"root": root, "tracks": tracks}).to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_full_source_tags_identify_a_download() {
        let id = "KX-28m2DXYM";
        let url = format!("https://youtu.be/{id}");
        assert_eq!(
            source(&json!({"purl":url, "comment":"https://youtu.be/PvXoR5-Opoo"})),
            None
        );
        for key in ["purl", "comment", "source", "url"] {
            assert_eq!(source(&json!({(key):url})).as_deref(), Some(id));
        }
        assert_eq!(source(&json!({"title":url,"description":url})), None);
        assert_eq!(
            source(&json!({"purl":"https://youtu.be.evil.invalid/KX-28m2DXYM"})),
            None
        );
        assert_eq!(source(&json!({"comment":format!("see {url}")})), None);
    }

    #[test]
    fn index_rejects_missing_changed_or_empty_audio() {
        let path = std::env::current_exe().unwrap();
        let stamp = file_stamp(&path).unwrap();
        assert_eq!(
            valid_copy((path.clone(), stamp.clone())),
            Some(path.clone())
        );
        assert_eq!(valid_copy((path.clone(), (0, stamp.1.clone()))), None);
        assert_eq!(valid_copy((path.clone(), (stamp.0, "old".into()))), None);
        assert_eq!(valid_copy((path.join("missing.mp3"), stamp)), None);
    }
}
