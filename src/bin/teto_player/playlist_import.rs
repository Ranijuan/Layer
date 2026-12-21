//! Solo metadatos. Las consultas de red son bloqueantes.
use super::*;
use std::io::Read;

#[derive(Clone)]
pub(super) struct List {
    pub title: String,
    pub url: String,
    pub count: String,
}

#[derive(Clone)]
pub(super) enum Entry {
    Video(SearchTrack),
    Song { artist: String, title: String },
}

#[derive(Clone)]
pub(super) struct Draft {
    pub title: String,
    pub tracks: Vec<Entry>,
    pub warning: String,
}

const VIDEO_LIMIT: usize = 1000;
const FILE_LIMIT: u64 = 32 * 1024 * 1024;
const SPOTIFY_ERROR: &str = "Spotify no mostró la lista. Prueba con Playlist1.json.";

fn text(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn youtube_chars(id: &str) -> bool {
    id.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn playlist_id(id: &str) -> bool {
    // Admitimos listas con ID estable, sin mixes personales ni «Ver más tarde».
    (12..=80).contains(&id.len())
        && youtube_chars(id)
        && ["PL", "UU", "FL", "EC", "PU", "UL", "OLAK5uy_", "RDCLAK5uy_"]
            .iter()
            .any(|prefix| id.starts_with(prefix) && id.len() >= prefix.len() + 10)
}

fn youtube_url(id: &str) -> String {
    format!("https://www.youtube.com/playlist?list={id}")
}

enum Link<'a> {
    Youtube(&'a str),
    Spotify(&'a str),
}

// Solo conservamos el ID. Ningún host, parámetro extra ni ruta del usuario
// se pasa a curl o yt-dlp.
fn link(input: &str) -> Option<Link<'_>> {
    if input.len() > 4096
        || input.contains('\\')
        || input.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    let url = input
        .strip_prefix("https://")
        .or_else(|| input.strip_prefix("http://"))?;
    let (host, rest) = url.split_once('/')?;
    let rest = rest.split('#').next()?;
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let path = path.strip_suffix('/').unwrap_or(path);
    match host.to_ascii_lowercase().as_str() {
        "open.spotify.com" => {
            let path = match path.split_once('/')? {
                ("embed", tail) => tail,
                (locale, tail)
                    if locale.starts_with("intl-")
                        && locale.len() == 7
                        && locale[5..].bytes().all(|c| c.is_ascii_alphabetic()) =>
                {
                    tail
                }
                _ => path,
            };
            let id = path.strip_prefix("playlist/")?;
            return (id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
                .then_some(Link::Spotify(id));
        }
        "youtube.com" | "www.youtube.com" | "music.youtube.com" | "m.youtube.com"
            if matches!(path, "playlist" | "watch") => {}
        "youtu.be" if path.len() == 11 && youtube_chars(path) => {}
        _ => return None,
    }
    let mut ids = query.split('&').filter_map(|s| s.strip_prefix("list="));
    let id = ids.next()?;
    (ids.next().is_none() && playlist_id(id)).then_some(Link::Youtube(id))
}

pub(super) fn import(input: &str) -> Result<Vec<Draft>, String> {
    let input = input.trim();
    if !input.contains("://") {
        let path = Path::new(input);
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        {
            if let Some(relative) = input.strip_prefix("~/") {
                let home = std::env::home_dir().ok_or("No encontré la carpeta personal.")?;
                return spotify_file(&home.join(relative));
            }
            return spotify_file(path);
        }
    }
    let draft = match link(input) {
        Some(Link::Youtube(id)) => youtube(id)?,
        Some(Link::Spotify(id)) => spotify(id)?,
        None => return Err("Usa una lista de YouTube, Spotify o Playlist1.json.".into()),
    };
    Ok(vec![draft])
}

fn page(url: &str, query: Option<&str>) -> Result<String, String> {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-q",
        "-fsS",
        "--compressed",
        "--connect-timeout",
        "5",
        "--max-time",
        "12",
        "--max-filesize",
        "6291456",
        "--get",
        url,
    ]);
    if let Some(query) = query {
        cmd.arg("--data-urlencode")
            .arg(format!("search_query={query}"))
            .args(["--data-raw", "sp=EgIQAw%253D%253D"]); // Solo listas.
    }
    let out = cmd.output().map_err(|_| "No se pudo iniciar curl.")?;
    match out.status.code() {
        Some(0) => String::from_utf8(out.stdout).map_err(|_| "Respuesta ilegible.".into()),
        Some(22) if query.is_none() => Err(SPOTIFY_ERROR.into()),
        Some(28) => Err("Se agotó el tiempo de consulta.".into()),
        Some(63) => Err("La respuesta es demasiado grande.".into()),
        _ => Err("No se pudo consultar la página pública.".into()),
    }
}

/// Devuelve la primera página de listas públicas en el orden de YouTube.
pub(super) fn lookup(input: &str) -> Result<Vec<List>, String> {
    let query = input.trim();
    if query.is_empty() || query.len() > 512 || query.contains('\0') {
        return Err("Escribe un nombre de lista válido.".into());
    }
    search_page(&page("https://www.youtube.com/results", Some(query))?)
}

fn search_page(html: &str) -> Result<Vec<List>, String> {
    let error = "YouTube no mostró resultados de listas.";
    let (_, data) = html.split_once("ytInitialData = ").ok_or(error)?;
    let root = serde_json::Deserializer::from_str(data)
        .into_iter::<Value>()
        .next()
        .ok_or(error)?
        .map_err(|_| error)?;
    let sections = root
        .pointer(
            "/contents/twoColumnSearchResultsRenderer/primaryContents/sectionListRenderer/contents",
        )
        .and_then(Value::as_array)
        .ok_or(error)?;
    let mut seen = HashSet::new();
    let mut lists = Vec::new();
    for section in sections {
        let Some(rows) = section
            .pointer("/itemSectionRenderer/contents")
            .and_then(Value::as_array)
        else {
            continue;
        };
        for row in rows {
            if let Some(list) = search_row(row).filter(|list| seen.insert(list.url.clone())) {
                lists.push(list);
            }
        }
    }
    if lists.is_empty() {
        return Err("No encontré listas públicas compatibles.".into());
    }
    Ok(lists)
}

fn search_row(row: &Value) -> Option<List> {
    let (id, title, count) = if let Some(item) = row.get("playlistRenderer") {
        let title = &item["title"];
        (
            item["playlistId"].as_str()?,
            text(&title["simpleText"]).or_else(|| text(&title["runs"][0]["text"]))?,
            text(&item["videoCount"]).or_else(|| text(&item["videoCountText"]["simpleText"])),
        )
    } else {
        let item = &row["lockupViewModel"];
        if item["contentType"] != "LOCKUP_CONTENT_TYPE_PLAYLIST" {
            return None;
        }
        let count = item.pointer("/contentImage/collectionThumbnailViewModel/primaryThumbnail/thumbnailViewModel/overlays")
            .and_then(Value::as_array)
            .and_then(|overlays| overlays.iter().find_map(|overlay| {
                let badge = &overlay["thumbnailOverlayBadgeViewModel"]["thumbnailBadges"][0];
                text(&badge["thumbnailBadgeViewModel"]["text"])
            }));
        (
            item["contentId"].as_str()?,
            text(&item["metadata"]["lockupMetadataViewModel"]["title"]["content"])?,
            count,
        )
    };
    playlist_id(id).then(|| List {
        title: title.into(),
        url: youtube_url(id),
        count: count.unwrap_or_default().into(),
    })
}

fn youtube(id: &str) -> Result<Draft, String> {
    // Pedimos una entrada extra para detectar el recorte sin depender del total.
    let out = Command::new("timeout")
        .args([
            "--kill-after=2",
            "30",
            "yt-dlp",
            "--ignore-config",
            "--no-cache-dir",
            "--no-plugin-dirs",
            "--no-cookies",
            "--no-cookies-from-browser",
            "--simulate",
            "--flat-playlist",
            "--skip-download",
            "--dump-single-json",
            "--socket-timeout",
            "6",
            "--retries",
            "0",
            "--extractor-retries",
            "0",
            "--playlist-end",
        ])
        .arg((VIDEO_LIMIT + 1).to_string())
        .arg("--")
        .arg(youtube_url(id))
        .output()
        .map_err(|_| "No se pudo iniciar timeout.")?;
    match out.status.code() {
        Some(0) => {}
        Some(124 | 137) => return Err("YouTube tardó más de 30 segundos.".into()),
        Some(126 | 127) => return Err("No se pudo iniciar yt-dlp.".into()),
        _ => return Err("No se pudo abrir la lista pública de YouTube.".into()),
    }
    let data = serde_json::from_slice(&out.stdout).map_err(|_| "Respuesta de YouTube inválida.")?;
    youtube_list(&data, id, !out.stderr.is_empty())
}

fn youtube_list(data: &Value, id: &str, warned: bool) -> Result<Draft, String> {
    if data["id"].as_str() != Some(id) {
        return Err("YouTube devolvió otra lista.".into());
    }
    let rows = data["entries"]
        .as_array()
        .ok_or("Lista de YouTube no disponible.")?;
    let tracks: Vec<_> = rows.iter().take(VIDEO_LIMIT).filter_map(video).collect();
    if tracks.is_empty() {
        return Err("La lista no tiene videos públicos disponibles.".into());
    }
    let total = data["playlist_count"].as_u64();
    let warning = if rows.len() > VIDEO_LIMIT {
        format!("Lista incompleta. Solo se revisaron los primeros {VIDEO_LIMIT} videos.")
    } else if tracks.len() < rows.len() || total.is_some_and(|n| n > tracks.len() as u64) {
        format!(
            "Lista incompleta. Se importaron {} videos disponibles.",
            tracks.len()
        )
    } else if warned || total.is_none() {
        "YouTube podría haber omitido videos.".into()
    } else {
        String::new()
    };
    Ok(Draft {
        title: text(&data["title"]).unwrap_or("Lista de YouTube").into(),
        tracks,
        warning,
    })
}

fn video(item: &Value) -> Option<Entry> {
    let id = item["id"].as_str()?;
    let title = text(&item["title"])?;
    if id.len() != 11
        || !youtube_chars(id)
        || matches!(
            title,
            "[Private video]" | "[Deleted video]" | "[Unavailable video]"
        )
        || matches!(
            item["availability"].as_str(),
            Some("private" | "premium_only" | "subscriber_only" | "needs_auth")
        )
        || item["ie_key"].as_str().is_some_and(|key| key != "Youtube")
    {
        return None;
    }
    Some(Entry::Video(SearchTrack {
        id: id.into(),
        title: title.into(),
        uploader: text(&item["channel"])
            .or_else(|| text(&item["uploader"]))
            .unwrap_or("YouTube")
            .into(),
        duration: item["duration"].as_f64().filter(|&s| s > 0.),
        thumbnail: format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"),
    }))
}

fn song(artist: &Value, title: &Value) -> Option<Entry> {
    Some(Entry::Song {
        artist: text(artist)?.into(),
        title: text(title)?.into(),
    })
}

fn spotify(id: &str) -> Result<Draft, String> {
    let html = page(
        &format!("https://open.spotify.com/embed/playlist/{id}"),
        None,
    )?;
    spotify_page(&html, id)
}

fn spotify_page(html: &str, id: &str) -> Result<Draft, String> {
    // Datos visibles del reproductor público. No se usa ninguna URL de audio.
    let (_, script) = html
        .split_once(r#"id="__NEXT_DATA__""#)
        .ok_or(SPOTIFY_ERROR)?;
    let (_, body) = script.split_once('>').ok_or(SPOTIFY_ERROR)?;
    let (json, _) = body.split_once("</script>").ok_or(SPOTIFY_ERROR)?;
    let root: Value = serde_json::from_str(json).map_err(|_| SPOTIFY_ERROR)?;
    let entity = root
        .pointer("/props/pageProps/state/data/entity")
        .ok_or(SPOTIFY_ERROR)?;
    if entity["type"] != "playlist" || entity["id"].as_str() != Some(id) {
        return Err(SPOTIFY_ERROR.into());
    }
    let rows = entity["trackList"].as_array().ok_or(SPOTIFY_ERROR)?;
    let tracks: Vec<_> = rows
        .iter()
        .filter_map(|row| {
            if row["uri"].as_str()?.starts_with("spotify:track:") {
                song(&row["subtitle"], &row["title"])
            } else {
                None
            }
        })
        .collect();
    if tracks.is_empty() {
        return Err(SPOTIFY_ERROR.into());
    }
    let warning = format!(
        "Spotify mostró {} canciones. Pueden faltar temas. Prueba con Playlist1.json.",
        tracks.len()
    );
    Ok(Draft {
        title: text(&entity["title"])
            .or_else(|| text(&entity["name"]))
            .unwrap_or("Lista de Spotify")
            .into(),
        tracks,
        warning,
    })
}

fn spotify_file(path: &Path) -> Result<Vec<Draft>, String> {
    if !path.is_file() {
        return Err("No encontré el archivo JSON.".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|_| "No se pudo abrir el JSON.")?
        .take(FILE_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "No se pudo leer el JSON.")?;
    if bytes.len() as u64 > FILE_LIMIT {
        return Err("El JSON supera los 32 MiB.".into());
    }
    spotify_export(&bytes)
}

fn spotify_export(bytes: &[u8]) -> Result<Vec<Draft>, String> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let root: Value = serde_json::from_slice(bytes).map_err(|_| "Archivo JSON inválido.")?;
    let lists = root["playlists"]
        .as_array()
        .ok_or("Usa el archivo Playlist1.json de Spotify.")?;
    let mut drafts = Vec::new();
    for list in lists {
        let Some(items) = list["items"].as_array() else {
            continue;
        };
        let tracks: Vec<_> = items
            .iter()
            .filter_map(|item| {
                let track = &item["track"];
                song(&track["artistName"], &track["trackName"])
            })
            .collect();
        if tracks.is_empty() {
            continue;
        }
        let skipped = items.len() - tracks.len();
        let warning = if skipped > 0 {
            format!("Se omitieron entradas sin canción o artista ({skipped}).")
        } else {
            String::new()
        };
        drafts.push(Draft {
            title: text(&list["name"]).unwrap_or("Lista de Spotify").into(),
            tracks,
            warning,
        });
    }
    let skipped = lists.len() - drafts.len();
    let first = drafts
        .first_mut()
        .ok_or("El JSON no contiene canciones compatibles.")?;
    if skipped > 0 {
        if !first.warning.is_empty() {
            first.warning.push(' ');
        }
        first.warning.push_str(&format!(
            "Se omitieron listas vacías o incompatibles ({skipped})."
        ));
    }
    Ok(drafts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const YT: &str = "PLSfuhbfqZSRGIv48rLcfE0H4VjqLL7oI7";
    const ALBUM: &str = "OLAK5uy_m4xAFdmMC5rX3Ji3g93pQe3hqLZw_9LhM";
    const SP: &str = "37i9dQZF1DXcBWIGoYBM5M";

    #[test]
    fn links_keep_only_the_playlist_id() {
        for url in [
            format!("https://music.youtube.com/playlist?list={YT}&si=abc"),
            format!("https://m.youtube.com/watch?v=Soy4jGPHr3g&list={YT}#more"),
            format!("https://youtu.be/Soy4jGPHr3g?list={YT}"),
        ] {
            assert!(matches!(link(&url), Some(Link::Youtube(YT))));
        }
        let url = format!("https://open.spotify.com/intl-es/playlist/{SP}?si=abc");
        assert!(matches!(link(&url), Some(Link::Spotify(SP))));
        for url in [
            format!("https://youtube.com.ejemplo.net/playlist?list={YT}"),
            format!("https://open.spotify.com@ejemplo.net/playlist/{SP}"),
            format!("https://youtube.com/playlist?list={YT}&list={YT}"),
            format!("https://youtube.com/watch?v=Soy4jGPHr3g#list={YT}"),
            format!("https://youtube.com/playlist?list={YT}%2Falgo"),
            format!("https://open.spotify.com/track/{SP}"),
            format!("https://open.spotify.com/playlist/{SP}/otra"),
            "https://youtube.com/playlist?list=PL123".into(),
            "https://open.spotify.com/playlist/abc".into(),
            "file:///tmp/Playlist1.json".into(),
        ] {
            assert!(link(&url).is_none(), "{url}");
        }
    }

    #[test]
    fn search_only_keeps_unique_playlists() {
        let item = json!({"lockupViewModel":{
            "contentId":YT,"contentType":"LOCKUP_CONTENT_TYPE_PLAYLIST",
            "metadata":{"lockupMetadataViewModel":{"title":{"content":"Teto"}}},
            "contentImage":{"collectionThumbnailViewModel":{"primaryThumbnail":{
                "thumbnailViewModel":{"overlays":[{"thumbnailOverlayBadgeViewModel":{
                    "thumbnailBadges":[{"thumbnailBadgeViewModel":{"text":"600 videos"}}]
                }}]}
            }}}
        }});
        let root = json!({"contents":{"twoColumnSearchResultsRenderer":{"primaryContents":{
            "sectionListRenderer":{"contents":[{"itemSectionRenderer":{"contents":[
                {"videoRenderer":{}},item,item,
                {"playlistRenderer":{"playlistId":"PL1234567890?x","title":{"simpleText":"X"}}},
                {"playlistRenderer":{"playlistId":ALBUM,"title":{"simpleText":"Album"},"videoCount":"11"}}
            ]}}]}
        }}}});
        let found = search_page(&format!("<script>var ytInitialData = {root};</script>")).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].url, youtube_url(YT));
        assert_eq!(found[0].title, "Teto");
        assert_eq!(found[0].count, "600 videos");
        assert_eq!(found[1].count, "11");
        assert!(search_page("<html></html>").is_err());
    }

    #[test]
    fn youtube_flags_missing_private_and_truncated_entries() {
        let row = json!({"id":"Soy4jGPHr3g","title":"Tetoris","channel":"Hiiragi","duration":143});
        let mut data = json!({"id":YT,"title":"Teto","playlist_count":4,"entries":[row,
            {"id":"aaaaaaaaaaa","title":"[Private video]"},{"id":"bad","title":"X"}]});
        let draft = youtube_list(&data, YT, false).unwrap();
        assert_eq!(draft.tracks.len(), 1);
        assert!(
            matches!(&draft.tracks[0], Entry::Video(t) if t.uploader=="Hiiragi" && t.duration==Some(143.))
        );
        assert!(!draft.warning.is_empty());
        data["entries"] = json!([row]);
        assert!(!youtube_list(&data, YT, false).unwrap().warning.is_empty());
        data["playlist_count"] = json!(1);
        assert!(youtube_list(&data, YT, false).unwrap().warning.is_empty());
        data["entries"] = Value::Array(vec![row; VIDEO_LIMIT + 1]);
        let capped = youtube_list(&data, YT, false).unwrap();
        assert_eq!(capped.tracks.len(), VIDEO_LIMIT);
        assert!(!capped.warning.is_empty());
    }

    #[test]
    fn spotify_preview_checks_identity_and_excludes_episodes() {
        let data = json!({"props":{"pageProps":{"state":{"data":{"entity":{
            "id":SP,"type":"playlist","name":"Teto","trackList":[
                {"uri":"spotify:track:abc","title":"Tetoris","subtitle":"Hiiragi"},
                {"uri":"spotify:episode:def","title":"Podcast","subtitle":"Autor"}
            ]
        }}}}}});
        let html = format!(r#"<script id="__NEXT_DATA__" type="application/json">{data}</script>"#);
        let draft = spotify_page(&html, SP).unwrap();
        assert_eq!(draft.title, "Teto");
        assert_eq!(draft.tracks.len(), 1);
        assert!(!draft.warning.is_empty());
        assert!(spotify_page(&html, "otro").is_err());
        assert!(spotify_page("<html></html>", SP).is_err());
    }

    #[test]
    fn export_preserves_lists_order_and_repeats_and_reports_skips() {
        let song = json!({"track":{"trackName":" Canción ","artistName":" Teto "}});
        let file = json!({"playlists":[
            {"name":"Uno","items":[song,{"track":null,"episode":{}},song]},
            {"name":"Vacía","items":[]},
            {"name":"Dos","items":[{"track":{"trackName":"Otra","artistName":"Cali"}}]}
        ]});
        let drafts = spotify_export(file.to_string().as_bytes()).unwrap();
        assert_eq!(drafts.len(), 2);
        assert_eq!(drafts[0].title, "Uno");
        assert_eq!(drafts[0].tracks.len(), 2);
        assert!(
            matches!(&drafts[0].tracks[0], Entry::Song{artist,title} if artist=="Teto" && title=="Canción")
        );
        assert!(drafts[0].warning.contains("entradas"));
        assert!(drafts[0].warning.contains("listas"));
        assert_eq!(drafts[1].title, "Dos");
        assert!(drafts[1].warning.is_empty());
        for invalid in ["{", "{}", r#"{"playlists":[{"items":[{"track":null}]}]}"#] {
            assert!(spotify_export(invalid.as_bytes()).is_err());
        }
    }

    #[test]
    #[ignore = "Requiere internet y curl"]
    fn live_youtube_search() {
        let results = lookup("Kasane Teto").unwrap();
        assert!(!results.is_empty());
        assert!(results
            .iter()
            .all(|r| !r.title.is_empty() && matches!(link(&r.url), Some(Link::Youtube(_)))));
    }

    #[test]
    #[ignore = "Requiere internet, timeout y yt-dlp"]
    fn live_youtube_import() {
        let lists =
            import("https://www.youtube.com/playlist?list=PLR_Cdj_ZDHNWuqR9fRNeQRDe9MXZ9QH5n")
                .unwrap();
        assert_eq!(lists.len(), 1);
        assert!(matches!(lists[0].tracks.first(), Some(Entry::Video(_))));
    }

    #[test]
    #[ignore = "Requiere internet, timeout y yt-dlp"]
    fn live_youtube_music_import() {
        let lists = import(&format!("https://music.youtube.com/playlist?list={ALBUM}")).unwrap();
        assert_eq!(lists.len(), 1);
        assert!(matches!(lists[0].tracks.first(), Some(Entry::Video(_))));
    }

    #[test]
    #[ignore = "Requiere internet y curl"]
    fn live_spotify_import() {
        let lists = import(&format!("https://open.spotify.com/playlist/{SP}")).unwrap();
        assert_eq!(lists.len(), 1);
        assert!(matches!(lists[0].tracks.first(), Some(Entry::Song { .. })));
        assert!(!lists[0].warning.is_empty());
    }
}
