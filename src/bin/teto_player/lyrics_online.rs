//! YouTube no garantiza que la duración del video sea la del disco.
//! Las consultas y los resultados de esta ruta solo viven en memoria.
use super::*;

const TOLERANCE: f64 = 2.2;

fn channel(raw: &str) -> String {
    let mut name = raw.trim().trim_start_matches('@');
    for suffix in [
        " - topic",
        "vevo",
        " official music",
        " official",
        " oficial",
        " (official)",
    ] {
        if name.to_ascii_lowercase().ends_with(suffix) {
            name = name[..name.len() - suffix.len()].trim_end();
        }
    }
    if matches!(
        norm(name).as_str(),
        "youtube" | "variousartists" | "unknownartist"
    ) {
        return String::new();
    }
    name.to_owned()
}

fn label(s: &str) -> bool {
    matches!(
        norm(s).as_str(),
        "official"
            | "officialmusicvideo"
            | "officialvideo"
            | "officialaudio"
            | "officialmv"
            | "officiallyricvideo"
            | "officiallyricsvideo"
            | "officiallyrics"
            | "officialvisualizer"
            | "officialvisualiser"
            | "videooficial"
            | "audiooficial"
            | "videoclipoficial"
            | "videomusicaloficial"
            | "musicvideo"
            | "lyricvideo"
            | "lyricsvideo"
            | "lyrics"
            | "letra"
            | "visualizer"
            | "mv"
            | "audio"
            | "hd"
            | "hq"
            | "1080p"
            | "4k"
            | "officialmusicvideohd"
            | "officialvideohd"
            | "officialmusicvideo4k"
            | "officialvideo4k"
    )
}

// No convertir un crédito seguido de una versión en un crédito sin más.
fn version(s: &str) -> bool {
    let lower = s.to_lowercase();
    lower.contains("en vivo")
        || lower.split(|c: char| !c.is_alphanumeric()).any(|w| {
            matches!(
                w,
                "live"
                    | "edit"
                    | "remix"
                    | "mix"
                    | "instrumental"
                    | "karaoke"
                    | "cover"
                    | "slowed"
                    | "reverb"
                    | "sped"
                    | "nightcore"
                    | "acoustic"
                    | "acústico"
                    | "extended"
                    | "version"
                    | "versión"
                    | "remastered"
            )
        })
}

fn feature(s: &str) -> Option<(&str, &str)> {
    let lower = s.to_ascii_lowercase();
    [" feat.", " ft.", " featuring ", " feat ", " ft "]
        .iter()
        .filter_map(|marker| lower.find(marker).map(|i| (i, marker.len())))
        .min()
        .map(|(i, n)| (s[..i].trim(), s[i + n..].trim()))
}

// Solo se descartan etiquetas conocidas. Los paréntesis pueden ser parte del título.
fn clean(raw: &str, guests: &mut Vec<String>) -> String {
    let mut rest = raw;
    let mut out = String::new();
    while let Some(i) = rest.find(['(', '[']) {
        let end = if rest.as_bytes()[i] == b'(' { ')' } else { ']' };
        let Some(j) = rest[i..].find(end).map(|n| n + i) else {
            break;
        };
        out.push_str(&rest[..i]);
        let tag = rest[i + 1..j].trim();
        let lower = tag.to_ascii_lowercase();
        if let Some(prefix) = ["ft.", "feat.", "ft ", "feat ", "featuring ", "with "]
            .into_iter()
            .find(|prefix| lower.starts_with(prefix) && !version(tag))
        {
            guests.push(tag[prefix.len()..].trim().to_owned());
        } else if !label(tag) {
            out.push_str(&rest[i..=j]);
        }
        out.push(' ');
        rest = &rest[j + 1..];
    }
    out.push_str(rest);
    let text = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut name = text.as_str();
    // Etiquetas sin corchetes, incluso después de "|" o "-".
    while let Some((i, _)) = name
        .rmatch_indices(' ')
        .take(6)
        .filter(|(i, _)| label(&name[i + 1..]))
        .last()
    {
        name = name[..i].trim_end_matches([' ', '-', '|']);
    }
    name.trim_matches([' ', '"', '“', '”', '|']).to_owned()
}

fn credited(mut name: &str, guests: &mut Vec<String>) -> String {
    if let Some((main, guest)) = feature(name) {
        if !version(guest) {
            guests.push(guest.to_owned());
            name = main;
        }
    }
    name.trim_matches([' ', '"', '“', '”', '|']).to_owned()
}

struct Song {
    artist: String,
    title: String,
    guests: Vec<String>,
}

impl Song {
    fn video(track: &SearchTrack) -> Self {
        let uploader = channel(&track.uploader);
        let raw = track.title.replace(['–', '—', '−'], "-").replace('’', "'");
        let mut guests = Vec::new();
        let name = clean(&raw, &mut guests);
        let (artist, title) = match name.split_once(" - ").or_else(|| name.split_once(" | ")) {
            Some((left, right))
                if !uploader.is_empty()
                    && norm(feature(right).map_or(right, |p| p.0)) == norm(&uploader) =>
            {
                (credited(right, &mut guests), left)
            }
            Some((left, right))
                if !version(right)
                    || norm(left) == norm(&uploader)
                    || right.contains(['(', '[']) && !right.starts_with(['(', '[']) =>
            {
                (channel(&credited(left, &mut guests)), right)
            }
            _ => (uploader.clone(), name.as_str()),
        };
        let title = credited(title, &mut guests);
        // No dividir nombres de bandas salvo si el canal confirma el artista principal.
        let mut artist = artist;
        for sep in [" & ", ", ", " x ", " X "] {
            if let Some((lead, other)) = artist.split_once(sep) {
                if norm(lead) == norm(&uploader) {
                    guests.push(other.to_owned());
                    artist = lead.to_owned();
                    break;
                }
            }
        }
        Self {
            artist,
            title,
            guests,
        }
    }

    fn matches(&self, row: &Value) -> bool {
        let mut guests = Vec::new();
        let title = clean(row["trackName"].as_str().unwrap_or(""), &mut guests);
        if norm(&credited(&title, &mut guests)) != norm(&self.title) {
            return false;
        }
        let artist = clean(row["artistName"].as_str().unwrap_or(""), &mut guests);
        let artist = credited(&artist, &mut guests);
        let lead = norm(&self.artist);
        let known = |name: &str| self.guests.iter().any(|g| norm(g) == norm(name));
        let same_artist = norm(&artist) == lead
            || [" & ", ", ", " x ", " X ", "; "].iter().any(|sep| {
                artist.split_once(sep).is_some_and(|(a, b)| {
                    (norm(a) == lead && known(b)) || (norm(b) == lead && known(a))
                })
            });
        same_artist && guests.iter().all(|g| known(g))
    }
}

fn valid_duration(d: f64) -> bool {
    d.is_finite() && d > 0.0
}

fn message(status: &str, text: &str) -> Found {
    Found {
        timed: Vec::new(),
        manual_timed: Vec::new(),
        text: text.into(),
        status: status.into(),
    }
}

// Primero una letra sincronizada de esta duración. Si solo hay texto de esta
// duración, se puede ofrecer además el LRC de otra toma para ajuste manual.
fn select_online(song: &Song, duration: f64, rows: &[Value]) -> Option<Found> {
    struct Candidate<'a> {
        delta: f64,
        instrumental: bool,
        timed: Vec<(f32, String)>,
        plain: &'a str,
        row: &'a Value,
    }
    let mut candidates = Vec::new();
    let instrumental_title = version_instrumental(&song.title);
    for row in rows.iter().filter(|r| song.matches(r)) {
        let delta = row["duration"]
            .as_f64()
            .filter(|d| valid_duration(*d) && valid_duration(duration))
            .map_or(f64::INFINITY, |d| (d - duration).abs());
        let instrumental = row["instrumental"].as_bool() == Some(true);
        if instrumental && delta > TOLERANCE {
            continue;
        }
        let mut timed = parse_synced_lyrics(row["syncedLyrics"].as_str().unwrap_or(""));
        if instrumental
            || !timed.iter().any(|(_, s)| !s.is_empty())
            || timed.iter().any(|(t, _)| !t.is_finite() || *t < 0.)
        {
            timed.clear();
        }
        let plain = row["plainLyrics"].as_str().unwrap_or("").trim();
        if !instrumental && (instrumental_title || (timed.is_empty() && plain.is_empty())) {
            continue;
        }
        candidates.push(Candidate {
            delta,
            instrumental,
            timed,
            plain,
            row,
        });
    }
    candidates.sort_by(|a, b| {
        let rank = |c: &Candidate| {
            (
                c.delta > TOLERANCE,
                c.instrumental,
                c.timed.is_empty() && c.delta <= TOLERANCE,
            )
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| a.delta.total_cmp(&b.delta))
    });
    let best = candidates.first()?;
    if best.instrumental {
        return Some(message(
            "Instrumental · LRCLIB",
            "Esta canción está registrada como instrumental.",
        ));
    }
    if best.delta <= TOLERANCE && !best.timed.is_empty() {
        return Some(render(best.row, false));
    }
    let mut found = message("Sin sincronización · LRCLIB", best.plain);
    if found.text.is_empty() {
        found.text = best
            .timed
            .iter()
            .map(|(_, s)| s.as_str())
            .collect::<Vec<_>>()
            .join("\n");
    }
    if let Some(candidate) = candidates.into_iter().find(|c| !c.timed.is_empty()) {
        found.manual_timed = candidate.timed;
    }
    Some(found)
}

fn version_instrumental(title: &str) -> bool {
    title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| matches!(w, "instrumental" | "karaoke"))
}

pub(super) fn load(track: &SearchTrack, duration: f64, offline: bool, _force: bool) -> Found {
    // Sin caché positiva ni negativa. Incluso un reintento siempre consulta de nuevo.
    if offline {
        return message("Sin conexión", "Conéctate para buscar la letra del video.");
    }
    lookup(track, duration, |url| lrclib_request(url, false))
}

fn lookup(
    track: &SearchTrack,
    duration: f64,
    mut request: impl FnMut(&str) -> Option<Value>,
) -> Found {
    let song = Song::video(track);
    let missing = || {
        message(
            "No disponible",
            "No encontré una letra fiable para esta versión.",
        )
    };
    if norm(&song.artist).is_empty() || norm(&song.title).is_empty() {
        return missing();
    }
    let duration = if valid_duration(duration) {
        duration
    } else {
        track.duration.filter(|d| valid_duration(*d)).unwrap_or(0.)
    };
    let title = url_encode(&song.title);
    let mut queries = vec![format!(
        "artist_name={}&track_name={title}",
        url_encode(&song.artist)
    )];
    if let Some(guest) = song.guests.first().filter(|s| !s.is_empty()) {
        queries.push(format!(
            "artist_name={}&track_name={title}",
            url_encode(guest)
        ));
    }
    // Un canal VEVO puede tener las palabras pegadas. Se sigue exigiendo el artista.
    queries.push(format!("track_name={title}"));
    let mut rows = Vec::new();
    let mut connected = false;
    let mut best = None;
    for query in queries {
        let url = format!("https://lrclib.net/api/search?{query}");
        let Some(Value::Array(mut results)) = request(&url) else {
            continue;
        };
        connected = true;
        rows.append(&mut results);
        best = select_online(&song, duration, &rows);
        if best.as_ref().is_some_and(|f| !f.timed.is_empty()) {
            break;
        }
    }
    best.unwrap_or_else(|| {
        if connected {
            missing()
        } else {
            message(
                "Error de conexión",
                "No pude conectar con LRCLIB. Puedes volver a intentarlo.",
            )
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn video(title: &str, channel: &str, duration: f64) -> SearchTrack {
        SearchTrack {
            title: title.into(),
            uploader: channel.into(),
            duration: Some(duration),
            id: String::new(),
            thumbnail: String::new(),
        }
    }

    fn row(artist: &str, title: &str, seconds: f64) -> Value {
        json!({"artistName":artist,"trackName":title,"duration":seconds,
               "syncedLyrics":"[00:08.50]Prueba","plainLyrics":"Texto"})
    }

    #[test]
    fn credits_and_channel_are_not_part_of_the_song() {
        for title in [
            "Daniel Caesar - Get You ft. Kali Uchis (Official Music Video)",
            "Daniel Caesar feat. Kali Uchis – Get You [OFFICIAL VIDEO]",
            "Daniel Caesar, Kali Uchis — Get You | Video Oficial",
            "Get You (feat. Kali Uchis) [HD]",
        ] {
            let s = Song::video(&video(title, "DanielCaesarVEVO", 278.));
            assert!(s.matches(&row("Daniel Caesar", "Get You", 278.)), "{title}");
            assert!(s.matches(&row("Kali Uchis, Daniel Caesar", "Get You", 278.)));
            assert!(!s.matches(&row("Kali Uchis", "Get You", 278.)));
            assert!(!s.matches(&row("Daniel Caesar", "Get You (feat. Otro)", 278.)));
        }
        let s = Song::video(&video("Harvey - Her’s", "Her's - Topic", 211.));
        assert!(s.matches(&row("Her’s", "Harvey", 211.)));
        let s = Song::video(&video(
            "Her's - Harvey (Official Audio)",
            "Discográfica",
            211.,
        ));
        assert!(!s.matches(&row("Discográfica", "Harvey", 211.)));
    }

    #[test]
    fn versions_do_not_cross_match() {
        let studio = row("Roar", "Home", 180.);
        let song = Song::video(&video("Home", "Roar Official", 180.));
        for suffix in [
            "(Live)",
            "[Radio Edit]",
            "(Instrumental)",
            " - Sped Up",
            "(Slowed + Reverb)",
            "ft. Otra (Remix)",
            "(En vivo)",
        ] {
            let name = format!("Home {suffix}");
            let other = Song::video(&video(&name, "Roar - Topic", 180.));
            assert!(!other.matches(&studio), "{name}");
            assert!(!song.matches(&row("Roar", &name, 180.)), "{name}");
        }
        let mut instrumental = studio;
        instrumental["instrumental"] = true.into();
        let result = select_online(&song, 180., &[instrumental]).unwrap();
        assert!(result.status.starts_with("Instrumental"));
        assert!(result.timed.is_empty() && result.manual_timed.is_empty());
    }

    #[test]
    fn closest_synced_version_wins_and_manual_times_never_scale() {
        let song = Song::video(&video("Harvey", "Her's - Topic", 211.));
        let mut exact = row("Her's", "Harvey", 211.);
        exact["syncedLyrics"] = "[00:03.25]Prueba".into();
        let rows = [
            row("Otro", "Harvey", 211.),
            row("Her's", "Harvey", 210.),
            exact,
        ];
        let found = select_online(&song, 211., &rows).unwrap();
        assert_eq!(found.timed[0].0, 3.25);
        assert!(found.manual_timed.is_empty());
        let found = select_online(&song, 228., &rows).unwrap();
        assert!(found.timed.is_empty());
        assert_eq!(found.text, "Texto");
        assert_eq!(found.manual_timed[0].0, 3.25);
    }

    #[test]
    fn plain_text_and_manual_lines_can_come_from_different_rows() {
        let song = Song::video(&video("Harvey", "Her's - Topic", 211.));
        let mut lrc = row("Her's", "Harvey", 228.);
        lrc["plainLyrics"] = Value::Null;
        let found = select_online(&song, 0., std::slice::from_ref(&lrc)).unwrap();
        assert_eq!(found.text, "Prueba");
        assert!(found.timed.is_empty());
        let mut plain = row("Her's", "Harvey", 211.);
        plain["syncedLyrics"] = "[00:01] ".into();
        let found = select_online(&song, 211., &[lrc, plain]).unwrap();
        assert_eq!(found.text, "Texto");
        assert!(found.timed.is_empty());
        assert_eq!(found.manual_timed[0].0, 8.5);
    }

    #[test]
    fn mpv_overrides_search_duration_and_alternate_query_can_win() {
        let track = video(
            "Daniel Caesar - Get You ft. Kali Uchis",
            "Daniel Caesar",
            278.,
        );
        let request = |url: &str| {
            if url.contains("artist_name=Daniel%20Caesar") {
                Some(json!([row("Daniel Caesar", "Get You", 278.)]))
            } else if url.contains("artist_name=Kali%20Uchis") {
                Some(json!([row("Daniel Caesar, Kali Uchis", "Get You", 290.)]))
            } else {
                panic!("No hace falta otra consulta")
            }
        };
        assert!(!lookup(&track, f64::NAN, request).timed.is_empty());
        let mut calls = 0;
        let found = lookup(&track, 290., |url| {
            calls += 1;
            request(url)
        });
        assert_eq!(calls, 2);
        assert!(!found.timed.is_empty() && found.manual_timed.is_empty());
    }

    #[test]
    fn offline_even_when_forced() {
        let found = load_online(&video("Harvey", "Her's", 211.), 0., true, true);
        assert_eq!(found.status, "Sin conexión");
        assert!(found.timed.is_empty() && found.manual_timed.is_empty());
    }

    #[test]
    #[ignore = "Consulta LRCLIB en vivo sin imprimir letras"]
    fn live_online_lyrics() {
        for (track, mpv) in [
            (
                video(
                    "Daniel Caesar - Get You ft. Kali Uchis (Official Music Video)",
                    "Daniel Caesar",
                    278.,
                ),
                290.,
            ),
            (
                video("Her's - Harvey (Official Audio)", "Heist or Hit", 211.),
                0.,
            ),
            (video("Only She Knows", "Loving - Topic", 178.), 0.),
        ] {
            let found = load_online(&track, mpv, false, true);
            assert!(
                !found.timed.is_empty(),
                "{} · {}",
                track.title,
                found.status
            );
        }
    }
}
