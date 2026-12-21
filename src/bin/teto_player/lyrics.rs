use super::*;

#[path = "lyrics_online.rs"]
mod lyrics_online;

#[derive(Clone, Debug)]
struct Track {
    title: String,
    artist: String,
    album: String,
    duration: f64,
}
#[derive(Clone)]
pub(super) struct Found {
    pub timed: Vec<(f32, String)>,
    /// Tiempos originales de otra duración. Solo se activan a petición del usuario.
    pub manual_timed: Vec<(f32, String)>,
    pub text: String,
    pub status: String,
}

pub(super) fn load_online(track: &SearchTrack, duration: f64, offline: bool, force: bool) -> Found {
    lyrics_online::load(track, duration, offline, force)
}

fn norm(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => Some('a'),
            'é' | 'è' | 'ë' | 'ê' => Some('e'),
            'í' | 'ì' | 'ï' | 'î' => Some('i'),
            'ó' | 'ò' | 'ö' | 'ô' => Some('o'),
            'ú' | 'ù' | 'ü' | 'û' => Some('u'),
            c if c.is_alphanumeric() => Some(c),
            _ => None,
        })
        .collect()
}
fn title(s: &str) -> String {
    let mut text = s.to_string();
    for decoration in [
        "(Official Video)",
        "(Official Music Video)",
        "[Official Video]",
        "(Official Audio)",
        "[Official Audio]",
        "[Lyrics]",
        "(Lyrics)",
        "[HD]",
        "(HD)",
    ] {
        while let Some(i) = text
            .to_ascii_lowercase()
            .find(&decoration.to_ascii_lowercase())
        {
            text.replace_range(i..i + decoration.len(), "");
        }
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn identity(path: Option<&Path>, now: &str) -> Track {
    let (mut artist, mut name) = split_now(now);
    let mut album = String::new();
    let mut duration = 0.0;
    if let Some(path) = path {
        let fallback = split_now(&song_name(path));
        artist = fallback.0;
        name = fallback.1;
        if let Ok(o) = Command::new("timeout")
            .args([
                "--kill-after=1",
                "5",
                "ffprobe",
                "-v",
                "error",
                "-show_entries",
                "format=duration:format_tags=artist,title,album",
                "-of",
                "json",
            ])
            .arg(path)
            .output()
        {
            if let Ok(v) = serde_json::from_slice::<Value>(&o.stdout) {
                let tags = &v["format"]["tags"];
                let get = |key: &str| {
                    tags.as_object()
                        .and_then(|t| t.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)))
                        .and_then(|(_, v)| v.as_str())
                };
                if let Some(t) = get("title").filter(|s| !s.trim().is_empty()) {
                    name = t.into();
                }
                if let Some(a) = get("artist").filter(|s| !s.trim().is_empty()) {
                    artist = a.into();
                }
                album = get("album").unwrap_or("").into();
                duration = v["format"]["duration"]
                    .as_str()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0.0);
            }
        }
    }
    // Algunos archivos de YouTube repiten el artista en TITLE.
    if let Some((prefix, rest)) = name.split_once(" - ") {
        if !artist.is_empty() && norm(prefix) == norm(&artist) {
            name = rest.into();
        }
    }
    Track {
        title: title(&name),
        artist: artist.trim().into(),
        album,
        duration,
    }
}
fn matches(track: &Track, v: &Value) -> bool {
    if track.artist.is_empty() || norm(&track.title).is_empty() {
        return false;
    }
    if norm(&track.title) != norm(&title(v["trackName"].as_str().unwrap_or("")))
        || norm(&track.artist) != norm(v["artistName"].as_str().unwrap_or(""))
    {
        return false;
    }
    if track.duration > 0.0 {
        let Some(d) = v["duration"].as_f64() else {
            return false;
        };
        if (d - track.duration).abs() > 2.2 {
            return false;
        }
    }
    true
}
fn select(track: &Track, v: &Value) -> Option<Value> {
    let items: Vec<&Value> = if let Some(a) = v.as_array() {
        a.iter().collect()
    } else {
        vec![v]
    };
    items
        .into_iter()
        .filter(|v| matches(track, v))
        .filter(|v| {
            v["instrumental"].as_bool() == Some(true)
                || v["syncedLyrics"].as_str().is_some_and(|s| {
                    parse_synced_lyrics(s)
                        .iter()
                        .any(|(_, t)| !t.trim().is_empty())
                })
                || v["plainLyrics"]
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty())
        })
        .min_by_key(|v| {
            let synced = v["syncedLyrics"]
                .as_str()
                .is_some_and(|s| !parse_synced_lyrics(s).is_empty());
            let album = norm(v["albumName"].as_str().unwrap_or("")) == norm(&track.album);
            (
                !synced,
                !album,
                ((v["duration"].as_f64().unwrap_or(0.0) - track.duration).abs() * 100.0) as u64,
            )
        })
        .cloned()
}
fn render(v: &Value, cached: bool) -> Found {
    let timed = parse_synced_lyrics(v["syncedLyrics"].as_str().unwrap_or(""));
    let text = if v["instrumental"].as_bool() == Some(true) {
        "Esta canción está registrada como instrumental.".into()
    } else if timed.is_empty() {
        v["plainLyrics"].as_str().unwrap_or("").into()
    } else {
        v["syncedLyrics"].as_str().unwrap_or("").into()
    };
    let status = if v["instrumental"].as_bool() == Some(true) {
        "Instrumental"
    } else if timed.is_empty() {
        "Sin sincronización"
    } else {
        "Sincronizada"
    };
    Found {
        timed,
        manual_timed: Vec::new(),
        text,
        status: format!(
            "{status} · LRCLIB{}",
            if cached { " · guardada" } else { "" }
        ),
    }
}

fn lrclib_request(url: &str, batch: bool) -> Option<Value> {
    for _ in 0..if batch { 4 } else { 1 } {
        let jitter = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .subsec_millis() as u64;
        if batch {
            thread::sleep(Duration::from_millis(1800 + jitter % 350));
        }
        let out = Command::new("curl")
            .args([
                "-fsSL",
                "--connect-timeout",
                "3",
                "--max-time",
                "8",
                "--max-filesize",
                "2097152",
                "-A",
                "Layer/0.3 (https://github.com/Ranijuan/Layer)",
                "--write-out",
                "\n__LAYER_HTTP__%{http_code}:%header{retry-after}",
                url,
            ])
            .output()
            .ok()?;
        let output = String::from_utf8_lossy(&out.stdout);
        let (body, meta) = output.rsplit_once("\n__LAYER_HTTP__")?;
        let (code, retry) = meta.split_once(':')?;
        if batch && code.trim() == "429" {
            let delay = retry.trim().parse::<u64>().unwrap_or(120);
            let extra = jitter % (delay.saturating_mul(300).max(1));
            eprintln!("LRCLIB pidió esperar {delay} segundos; se reintentará.");
            thread::sleep(Duration::from_secs(delay).saturating_add(Duration::from_millis(extra)));
            continue;
        }
        return if out.status.success() {
            serde_json::from_str(body).ok()
        } else {
            None
        };
    }
    None
}

pub(super) fn load(path: Option<&Path>, now: &str, offline: bool, force: bool) -> Found {
    let track = identity(path, now);
    let key = format!(
        "v2:{}:{}:{}",
        norm(&track.artist),
        norm(&track.title),
        track.duration.round()
    );
    let cache = home()
        .join(".cache/teto-player/letras")
        .join(format!("{}.json", path_key(Path::new(&key))));
    if !force {
        if let Some(v) = fs::read_to_string(&cache)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| select(&track, &v))
        {
            return render(&v, true);
        }
    }
    let missing = |text: &str| Found {
        timed: Vec::new(),
        manual_timed: Vec::new(),
        text: text.into(),
        status: "No disponible".into(),
    };
    let negative = cache.with_extension("missing.json");
    if !force
        && fs::read_to_string(&negative)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v["retry_after"].as_u64())
            .is_some_and(|until| until > now_secs())
    {
        return missing(
            "No encontré una letra que coincida con esta versión. Puedes volver a buscarla.",
        );
    }
    if offline {
        return Found {
            timed: Vec::new(),
            manual_timed: Vec::new(),
            text: "No hay una letra guardada para esta canción. Conéctate una vez para buscarla."
                .into(),
            status: "Sin conexión".into(),
        };
    }
    if track.artist.is_empty() {
        return missing("El archivo no tiene artista identificado. Añade el artista a sus etiquetas para buscar una letra fiable.");
    }
    let query = format!(
        "artist_name={}&track_name={}",
        url_encode(&track.artist),
        url_encode(&track.title)
    );
    let mut urls = Vec::new();
    if track.duration > 0.0 {
        urls.push(format!(
            "https://lrclib.net/api/get?{query}&album_name={}&duration={}",
            url_encode(&track.album),
            track.duration.round()
        ));
    }
    urls.push(format!("https://lrclib.net/api/search?{query}"));
    let mut connected = false;
    for url in urls {
        let Some(v) = lrclib_request(&url, std::env::var_os("LAYER_BATCH_LETRAS").is_some()) else {
            continue;
        };
        if !v.is_array() && !v["trackName"].is_string() {
            continue;
        }
        if url.contains("/api/search?") {
            connected = true;
        }
        if let Some(v) = select(&track, &v) {
            if path.is_some() {
                write_atomic(&cache, &v.to_string());
            }
            eprintln!(
                "AUR letra verificada: {} · {} · id={} · {:.1}s",
                track.artist, track.title, v["id"], track.duration
            );
            return render(&v, false);
        }
    }
    if connected {
        if path.is_some() {
            write_atomic(
                &negative,
                &serde_json::json!({"retry_after":now_secs()+24*60*60}).to_string(),
            );
        }
        missing(
            "No encontré una letra que coincida con el título, artista y duración de esta versión.",
        )
    } else {
        Found {
            timed: Vec::new(),
            manual_timed: Vec::new(),
            text: "No pude conectar con LRCLIB. Puedes volver a intentarlo.".into(),
            status: "Error de conexión".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn batch_retries_after_rate_limit() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            for reply in ["HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]"] {
                let (mut socket, _) = listener.accept().unwrap();
                let _ = socket.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buffer = [0; 2048];
                let _ = socket.read(&mut buffer);
                socket.write_all(reply.as_bytes()).unwrap();
            }
        });
        assert_eq!(
            lrclib_request(&format!("http://{address}/"), true),
            Some(serde_json::json!([]))
        );
        server.join().unwrap();
    }
    #[test]
    fn rejects_other_artist_and_wrong_version() {
        let t = Track {
            title: "I Can't Handle Change".into(),
            artist: "Roar".into(),
            album: String::new(),
            duration: 198.0,
        };
        let mut v = serde_json::json!({"trackName":"I Can’t Handle Change","artistName":"Roar","duration":199,"syncedLyrics":"[00:01]Una prueba inventada"});
        assert!(select(&t, &v).is_some());
        v["artistName"] = Value::from("Kasane Teto");
        assert!(select(&t, &v).is_none());
        v["artistName"] = Value::from("Roar");
        v["duration"] = Value::from(212);
        assert!(select(&t, &v).is_none());
        v["duration"] = Value::from(198);
        v["trackName"] = Value::from("I Can't Handle Change (Live)");
        assert!(select(&t, &v).is_none());
    }
    #[test]
    fn prefers_synced_matching_result_over_first_cover() {
        let t = Track {
            title: "Mañana suave".into(),
            artist: "Ejemplo".into(),
            album: "Disco".into(),
            duration: 180.0,
        };
        let v = serde_json::json!([
            {"id":1,"trackName":"Mañana suave","artistName":"Otro","duration":180,"syncedLyrics":"[00:01]Prueba"},
            {"id":2,"trackName":"Mañana suave","artistName":"Ejemplo","duration":180,"plainLyrics":"Prueba"},
            {"id":3,"trackName":"Mañana suave","artistName":"Ejemplo","duration":181,"syncedLyrics":"[00:01]Prueba"}]);
        assert_eq!(select(&t, &v).unwrap()["id"], 3);
    }
    #[test]
    fn preserves_live_version_and_removes_video_decoration() {
        assert_eq!(title("Song (Live) [HD]"), "Song (Live)");
        assert_eq!(title("İstanbul (Official Audio)"), "İstanbul");
    }
    #[test]
    fn invalid_synced_payload_is_not_a_saved_lyric() {
        let t = Track {
            title: "Prueba".into(),
            artist: "Ejemplo".into(),
            album: String::new(),
            duration: 180.0,
        };
        let mut v = serde_json::json!({"trackName":"Prueba","artistName":"Ejemplo","duration":180,"syncedLyrics":"contenido sin marcas de tiempo"});
        assert!(select(&t, &v).is_none());
        v["plainLyrics"] = Value::from("Una línea de prueba");
        assert_eq!(
            render(&select(&t, &v).unwrap(), true).text,
            "Una línea de prueba"
        );
    }
}
