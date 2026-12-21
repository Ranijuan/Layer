//! Obtiene el enlace original sin inventar coincidencias por título.
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command, time::UNIX_EPOCH};

pub(super) fn youtube_url(text: &str) -> Option<String> {
    let value = text.trim();
    let rest = value.strip_prefix("https://")?;
    let (host, tail) = rest.split_once('/')?;
    let id = match host.to_ascii_lowercase().as_str() {
        "youtube.com" | "www.youtube.com" | "music.youtube.com" | "m.youtube.com" => {
            let query = tail.strip_prefix("watch?")?;
            query.split('&').find_map(|part| part.strip_prefix("v="))?
        }
        "youtu.be" => tail.split(['?', '#', '/']).next()?,
        _ => return None,
    };
    if id.len() != 11
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return None;
    }
    Some(format!("https://www.youtube.com/watch?v={id}"))
}

fn fingerprint(path: &Path) -> std::io::Result<(u64, u128)> {
    let metadata = fs::metadata(path)?;
    let modified = metadata
        .modified()?
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    Ok((metadata.len(), modified))
}

pub(super) fn find(path: &Path, cache: &Path) -> Result<Option<String>, String> {
    let (size, modified) = fingerprint(path).map_err(|e| e.to_string())?;
    if let Some(v) = fs::read_to_string(cache)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
    {
        if v["size"].as_u64() == Some(size) && v["modified"].as_str() == Some(&modified.to_string())
        {
            if let Some(url) = v["url"].as_str().and_then(youtube_url) {
                return Ok(Some(url));
            }
            if v["url"].is_null() && v["checked"].as_bool() == Some(true) {
                return Ok(None);
            }
        }
    }
    let output = Command::new("timeout")
        .args([
            "--kill-after=1",
            "5",
            "ffprobe",
            "-v",
            "error",
            "-show_entries",
            "format_tags=comment,purl,description,source,url",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("No se pudieron leer los metadatos de la canción".into());
    }
    let v: Value = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    let url = v["format"]["tags"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
        .filter_map(Value::as_str)
        .find_map(youtube_url);
    let record =
        json!({"size": size, "modified": modified.to_string(), "url": url, "checked": true});
    super::queue::atomic_write(cache, &record.to_string()).map_err(|e| e.to_string())?;
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::{find, youtube_url};
    use std::{
        fs,
        process::Command,
        time::{SystemTime, UNIX_EPOCH},
    };
    #[test]
    fn accepts_only_exact_youtube_links() {
        assert_eq!(
            youtube_url("https://music.youtube.com/watch?v=abcdefghijk"),
            Some("https://www.youtube.com/watch?v=abcdefghijk".into())
        );
        assert_eq!(
            youtube_url("https://youtu.be/ZYXWVUTSRQP?t=2"),
            Some("https://www.youtube.com/watch?v=ZYXWVUTSRQP".into())
        );
        for bad in [
            "https://youtube.com.evil.test/watch?v=abcdefghijk",
            "https://youtube.com/watch?v=bad",
            "https://open.spotify.com/track/xyz",
            "--help",
        ] {
            assert_eq!(youtube_url(bad), None);
        }
    }

    #[test]
    fn reads_real_tags_and_remembers_the_result() {
        let dir = std::env::temp_dir().join(format!(
            "layer-source-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let track = dir.join("track.mp3");
        let status = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=44100:cl=mono",
                "-t",
                "0.1",
                "-metadata",
                "comment=https://music.youtube.com/watch?v=abcdefghijk",
            ])
            .arg(&track)
            .status()
            .expect("ffmpeg is required by Layer");
        assert!(status.success());
        let cache = dir.join("source.json");
        let expected = Some("https://www.youtube.com/watch?v=abcdefghijk".to_string());
        assert_eq!(find(&track, &cache).unwrap(), expected);
        let saved = fs::read_to_string(&cache).unwrap();
        assert_eq!(find(&track, &cache).unwrap(), expected);
        assert_eq!(fs::read_to_string(&cache).unwrap(), saved);

        let no_link = dir.join("no-link.mp3");
        let status = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=44100:cl=mono",
                "-t",
                "0.1",
            ])
            .arg(&no_link)
            .status()
            .unwrap();
        assert!(status.success());
        let missing_cache = dir.join("no-link.json");
        assert_eq!(find(&no_link, &missing_cache).unwrap(), None);
        let saved = fs::read_to_string(&missing_cache).unwrap();
        assert_eq!(find(&no_link, &missing_cache).unwrap(), None);
        assert_eq!(fs::read_to_string(&missing_cache).unwrap(), saved);
    }
}
