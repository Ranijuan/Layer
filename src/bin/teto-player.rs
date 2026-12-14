use eframe::egui;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use teto_suite::*;

#[path = "teto_player/aur.rs"]
mod aur;
#[path = "teto_player/catalog.rs"]
mod catalog;
#[path = "teto_player/lyrics.rs"]
mod lyrics;
#[path = "teto_player/playback.rs"]
mod playback;
#[path = "teto_player/queue.rs"]
mod queue;
#[path = "teto_player/themes.rs"]
mod themes;
#[path = "teto_player/video.rs"]
mod video;
#[path = "teto_player/video_source.rs"]
mod video_source;

#[path = "teto_player/artist_views.rs"]
mod artist_views;
#[path = "teto_player/artists.rs"]
mod artists;
#[path = "teto_player/artwork.rs"]
mod artwork;
#[path = "teto_player/downloads.rs"]
mod downloads;
#[path = "teto_player/library_views.rs"]
mod library_views;
#[path = "teto_player/video_controller.rs"]
mod video_controller;
use artists::*;
use downloads::Downloader;

#[derive(PartialEq, Clone)]
enum View {
    Musica,
    Descargas,
    Reproductor,
    Biblioteca,
    Letras,
    Playlist(String),
    Artistas,
    Artista(String),
    Albumes,
    Album(String, String),
}

// ---------- colores (sacados de la captura) ----------
fn theme(ctx: &egui::Context) {
    let mut v = egui::Visuals::light();
    let bg = aur::colors().bg;
    let panel = aur::colors().white;
    let card = aur::colors().white;
    let hover = aur::colors().soft;
    let accent = aur::colors().yellow;
    v.panel_fill = panel;
    v.window_fill = bg;
    v.extreme_bg_color = bg;
    v.faint_bg_color = card;
    v.selection.bg_fill = accent;
    v.selection.stroke.color = egui::Color32::BLACK;
    v.hyperlink_color = accent;
    v.widgets.inactive.bg_fill = card;
    v.widgets.inactive.weak_bg_fill = card;
    v.widgets.hovered.bg_fill = hover;
    v.widgets.hovered.weak_bg_fill = hover;
    v.widgets.active.bg_fill = accent;
    v.widgets.active.weak_bg_fill = accent;
    v.override_text_color = Some(aur::colors().ink);
    v.window_stroke = egui::Stroke::new(1.0_f32, aur::colors().border);
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, aur::colors().border);
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, aur::colors().border);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, aur::colors().muted);
    let r = egui::Rounding::same(10.0);
    v.widgets.noninteractive.rounding = r;
    v.widgets.inactive.rounding = r;
    v.widgets.hovered.rounding = r;
    v.widgets.active.rounding = r;
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.interaction.selectable_labels = false;
        s.spacing.item_spacing = egui::vec2(12.0, 12.0);
        s.spacing.button_padding = egui::vec2(16.0, 10.0);
        s.text_styles
            .insert(egui::TextStyle::Heading, egui::FontId::proportional(30.0));
        s.text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
    });
}

fn configure_fonts(ctx: &egui::Context) {
    let mut definitions = egui::FontDefinitions::default();
    definitions.font_data.insert(
        "inter".into(),
        egui::FontData::from_static(include_bytes!("../../assets/fonts/Inter-Regular.ttf")),
    );
    definitions.font_data.insert(
        "inter-semibold".into(),
        egui::FontData::from_static(include_bytes!("../../assets/fonts/Inter-SemiBold.ttf")),
    );
    definitions
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .unwrap()
        .insert(0, "inter".into());
    definitions.families.insert(
        egui::FontFamily::Name("strong".into()),
        vec!["inter-semibold".into(), "inter".into()],
    );
    if let Ok(font) = fs::read("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc") {
        definitions
            .font_data
            .insert("noto-cjk".into(), egui::FontData::from_owned(font));
        for fonts in definitions.families.values_mut() {
            fonts.push("noto-cjk".into());
        }
    }
    ctx.set_fonts(definitions);
}

fn parse_progress(line: &str) -> Option<(u32, u32)> {
    let t = line.trim().strip_suffix("complete")?.trim();
    let (a, b) = t.split_once('/')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn tags(path: &Path) -> (String, String) {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format_tags=artist,album",
            "-of",
            "default=noprint_wrappers=1",
        ])
        .arg(path)
        .output();
    let mut artist = String::new();
    let mut album = String::new();
    if let Ok(out) = out {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if let Some(v) = line.strip_prefix("TAG:artist=") {
                artist = v.trim().to_string();
            }
            if let Some(v) = line.strip_prefix("TAG:album=") {
                album = v.trim().to_string();
            }
        }
    }
    if artist.is_empty() {
        artist = fallback_tags(path).0;
    }
    if album.is_empty() {
        album = "Sencillos".into();
    }
    (artist, album)
}

fn fallback_tags(path: &Path) -> (String, String) {
    let artist = song_name(path)
        .split_once(" - ")
        .map(|(a, _)| a.to_string())
        .unwrap_or_else(|| "Artista desconocido".into());
    (artist, "Sencillos".into())
}

fn clean_artist_query(title: &str) -> String {
    let mut s = title.to_string();
    for mark in ["(Official Video)", "[Lyrics]", "(Lyrics)", "ft.", "feat."] {
        s = s.replace(mark, " ");
    }
    s.retain(|c| !matches!(c, '(' | ')' | '[' | ']' | '_'));
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn artist_cache_path() -> PathBuf {
    home().join(".cache/teto-player/artistas.json")
}

fn load_artist_cache() -> HashMap<String, String> {
    fs::read_to_string(artist_cache_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_artist_cache(cache: &HashMap<String, String>) {
    let path = artist_cache_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(cache) {
        let _ = fs::write(path, text);
    }
}

fn searched_artist(path: &Path, cache: &HashMap<String, String>) -> Option<String> {
    cache.get(&path.to_string_lossy().to_string()).cloned()
}

fn parse_synced_lyrics(text: &str) -> Vec<(f32, String)> {
    let mut output = Vec::new();
    for line in text.lines() {
        let mut rest = line;
        let mut times = Vec::new();
        while let Some(stamped) = rest.strip_prefix('[') {
            let Some((tag, after)) = stamped.split_once(']') else {
                break;
            };
            rest = after;
            if tag.starts_with("ar:")
                || tag.starts_with("ti:")
                || tag.starts_with("al:")
                || tag.starts_with("by:")
            {
                continue;
            }
            let Some((min, sec)) = tag.split_once(':') else {
                continue;
            };
            if let (Ok(min), Ok(sec)) = (min.parse::<f32>(), sec.parse::<f32>()) {
                times.push(min * 60.0 + sec);
            }
        }
        for time in times {
            output.push((time, rest.trim().to_string()));
        }
    }
    output.sort_by(|a, b| a.0.total_cmp(&b.0));
    output
}

#[cfg(test)]
mod lyrics_tests {
    use super::parse_synced_lyrics;

    #[test]
    fn parses_japanese_and_multiple_timestamps() {
        let lines =
            parse_synced_lyrics("[00:10][00:20]こんにちは世界\n[ar:Artista]\n¿Que pasó? [x2]");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].1, "こんにちは世界");
        assert_eq!(lines[1].0, 20.0);
    }
}

fn artist_from_deezer(path: &Path) -> Option<(String, Option<String>)> {
    let (_, _) = tags(path);
    let title = clean_artist_query(&song_name(path));
    let url = format!("https://api.deezer.com/search?q={}", url_encode(&title));
    let output = Command::new("curl")
        .args(["-fsSL", "--max-time", "5", &url])
        .output()
        .ok()?;
    let json: Value = serde_json::from_slice(&output.stdout).ok()?;
    let first = json.get("data")?.as_array()?.first()?;
    let returned = first.get("title")?.as_str()?;
    let norm = |s: &str| {
        s.to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
    };
    if !norm(returned).contains(&norm(&title)) && !norm(&title).contains(&norm(returned)) {
        return None;
    }
    let artist = first.get("artist")?.get("name")?.as_str()?.to_string();
    let picture = first
        .get("artist")?
        .get("picture_big")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    Some((artist, picture))
}

fn human_size(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 1.0 {
        format!("{mb:.1} MB")
    } else {
        format!("{} KB", bytes / 1024)
    }
}

fn rand_below(n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(1) as u64;
    let mut x = t ^ 0x9E37_79B9_7F4A_7C15;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    (x % n as u64) as usize
}

// "artista - titulo" -> (artista, titulo). Aguanta " - titulo" y "- titulo".
fn split_now(now: &str) -> (String, String) {
    let s = now.trim();
    let s = s.strip_prefix("- ").unwrap_or(s).trim();
    match s.split_once(" - ") {
        Some((a, t)) => (a.trim().to_string(), t.trim().to_string()),
        None => (String::new(), s.to_string()),
    }
}

// quita (Official Video), [HD], ft. X ... para buscar la letra
fn clean_title_for_lyrics(t: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in t.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => {
                if depth > 0 {
                    depth -= 1;
                }
            }
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let lower = out.to_ascii_lowercase();
    let mut cut = out.len();
    for m in [" ft.", " feat.", " ft ", " feat ", " | ", "｜"] {
        if let Some(i) = lower.find(m) {
            cut = cut.min(i);
        }
    }
    out.truncate(cut);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod more_tests {
    use super::*;

    #[test]
    fn cleans_titles() {
        assert_eq!(
            clean_title_for_lyrics("Song (Official Video) [HD] ft. X"),
            "Song"
        );
        assert_eq!(clean_title_for_lyrics("Canción  bonita"), "Canción bonita");
    }

    #[test]
    fn splits_now() {
        assert_eq!(
            split_now("- Teto - Hola"),
            ("Teto".to_string(), "Hola".to_string())
        );
        assert_eq!(
            split_now("Teto - Hola"),
            ("Teto".to_string(), "Hola".to_string())
        );
        assert_eq!(
            split_now("- Solo titulo"),
            (String::new(), "Solo titulo".to_string())
        );
    }
}

// ---------- rutas de cache ----------
fn path_key(path: &Path) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn covers_dir() -> PathBuf {
    home().join(".cache/teto-player/covers")
}

fn thumb_path(path: &Path) -> PathBuf {
    covers_dir().join(format!("{}_thumb.jpg", path_key(path)))
}

// marca "esta canción no tiene portada" para no volver a intentarlo
fn thumb_none_path(path: &Path) -> PathBuf {
    covers_dir().join(format!("{}_none", path_key(path)))
}

fn artist_pic_path(artist: &str) -> PathBuf {
    let key: String = artist_key(artist).into_iter().collect();
    let key = if key.is_empty() {
        path_key(Path::new(artist))
    } else {
        key
    };
    home()
        .join(".cache/teto-player/artistas")
        .join(format!("{key}.jpg"))
}

fn artist_legacy_pic_path(artist: &str) -> PathBuf {
    home()
        .join(".cache/teto-player/artistas")
        .join(format!("{}.jpg", path_key(Path::new(artist))))
}

fn existing_artist_pic_path(artist: &str) -> PathBuf {
    let canonical = artist_pic_path(artist);
    if canonical.is_file() {
        canonical
    } else {
        artist_legacy_pic_path(artist)
    }
}

fn artist_none_is_fresh(path: &Path) -> bool {
    let Ok(modified) = fs::metadata(path).and_then(|m| m.modified()) else {
        return false;
    };
    modified
        .elapsed()
        .map(|age| age < Duration::from_secs(7 * 24 * 60 * 60))
        .unwrap_or(false)
}

fn fetch_artist_picture(artist: &str, dest: &Path) -> bool {
    if let Some(parent) = dest.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let url = format!(
        "https://api.deezer.com/search/artist?q={}",
        url_encode(artist)
    );
    let Some(out) = Command::new("curl")
        .args(["-fsSL", "--max-time", "6", &url])
        .output()
        .ok()
        .filter(|o| o.status.success())
    else {
        return false;
    };
    let Ok(json) = serde_json::from_slice::<Value>(&out.stdout) else {
        return false;
    };
    let Some(first) = json
        .get("data")
        .and_then(|d| d.as_array())
        .and_then(|a| a.first())
    else {
        return false;
    };
    let stats = serde_json::json!({
        "nb_fan": first.get("nb_fan").and_then(|x| x.as_u64()).unwrap_or(0),
        "nb_album": first.get("nb_album").and_then(|x| x.as_u64()).unwrap_or(0),
    });
    let _ = fs::write(dest.with_extension("json"), stats.to_string());
    let Some(pic) = first
        .get("picture_xl")
        .or_else(|| first.get("picture_big"))
        .and_then(|v| v.as_str())
    else {
        return false;
    };
    let tmp = dest.with_extension("tmp");
    let ok = Command::new("curl")
        .args(["-fsSL", "--max-time", "10", "-o"])
        .arg(&tmp)
        .arg(pic)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok {
        fs::rename(&tmp, dest).is_ok()
    } else {
        let _ = fs::remove_file(&tmp);
        false
    }
}

// ---------- letras (LRCLIB) ----------
// ---------- mpv por socket ----------
fn mpv_socket() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("teto-player-mpv.sock")
}

// manda un comando a mpv en un hilo (no bloquea la ventana)
fn mpv_cmd(args: Vec<Value>) {
    mpv_commands(vec![args]);
}

fn mpv_commands(commands: Vec<Vec<Value>>) {
    thread::spawn(move || {
        use std::io::Write;
        if let Ok(mut s) = std::os::unix::net::UnixStream::connect(mpv_socket()) {
            let _ = s.set_write_timeout(Some(Duration::from_millis(500)));
            for command in commands {
                let line = format!("{}\n", serde_json::json!({ "command": command }));
                if s.write_all(line.as_bytes()).is_err() {
                    break;
                }
            }
        }
    });
}

// ---------- memoria: volumen, canción y minuto donde ibas ----------
fn state_path() -> PathBuf {
    conf_dir().join("teto-player-estado.json")
}
fn queue_path() -> PathBuf {
    conf_dir().join("teto-player-cola.json")
}

fn write_atomic(path: &Path, text: &str) {
    let _ = queue::atomic_write(path, text);
}

fn load_state() -> Value {
    fs::read_to_string(state_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

fn save_live_queue(last_saved: &Mutex<String>) {
    let mut previous = last_saved.lock().unwrap();
    if let Some(text) = queue::read_live(&mpv_socket(), &music_dir()) {
        if text != *previous && queue::atomic_write(&queue_path(), &text).is_ok() {
            *previous = text;
        }
    }
}

// 83 -> "1:23", 3725 -> "1:02:05"
fn fmt_clock(secs: f32) -> String {
    let s = if secs.is_finite() && secs > 0.0 {
        secs as u32
    } else {
        0
    };
    let (h, m, sec) = (s / 3600, (s / 60) % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m}:{sec:02}")
    }
}

fn stop_existing_mpv(socket: &Path) -> bool {
    use std::{io::Write, os::unix::net::UnixStream};
    let mut player = match UnixStream::connect(socket) {
        Ok(player) => player,
        Err(error) => {
            return matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
            )
        }
    };
    if player
        .set_write_timeout(Some(Duration::from_millis(150)))
        .is_err()
        || player.write_all(b"{\"command\":[\"quit\"]}\n").is_err()
    {
        return false;
    }
    for _ in 0..10 {
        if let Err(error) = UnixStream::connect(socket) {
            return matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
            );
        }
        thread::sleep(Duration::from_millis(50));
    }
    false
}

// ---------- botones con iconos dibujados (no dependen de la fuente) ----------
#[derive(Clone, Copy, PartialEq)]
enum Icon {
    Play,
    Pause,
    Next,
    Prev,
    Shuffle,
    Repeat,
}

fn draw_icon(painter: &egui::Painter, icon: Icon, c: egui::Pos2, u: f32, color: egui::Color32) {
    let v = egui::vec2;
    let poly = |pts: Vec<egui::Pos2>| {
        painter.add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE));
    };
    let stroke = egui::Stroke::new((u * 0.28).max(1.6), color);
    match icon {
        Icon::Play => poly(vec![c + v(-u * 0.6, -u), c + v(-u * 0.6, u), c + v(u, 0.0)]),
        Icon::Pause => {
            for dx in [-0.55, 0.55] {
                painter.rect_filled(
                    egui::Rect::from_center_size(c + v(dx * u, 0.0), v(u * 0.6, u * 2.0)),
                    1.5,
                    color,
                );
            }
        }
        Icon::Next => {
            poly(vec![
                c + v(-u, -u * 0.9),
                c + v(-u, u * 0.9),
                c + v(u * 0.6, 0.0),
            ]);
            painter.rect_filled(
                egui::Rect::from_center_size(c + v(u * 0.85, 0.0), v(u * 0.3, u * 1.8)),
                1.0,
                color,
            );
        }
        Icon::Prev => {
            poly(vec![
                c + v(u, -u * 0.9),
                c + v(u, u * 0.9),
                c + v(-u * 0.6, 0.0),
            ]);
            painter.rect_filled(
                egui::Rect::from_center_size(c + v(-u * 0.85, 0.0), v(u * 0.3, u * 1.8)),
                1.0,
                color,
            );
        }
        Icon::Shuffle => {
            painter.line_segment([c + v(-u, -u * 0.6), c + v(u * 0.5, u * 0.6)], stroke);
            painter.line_segment([c + v(-u, u * 0.6), c + v(u * 0.5, -u * 0.6)], stroke);
            poly(vec![
                c + v(u * 0.35, u * 1.0),
                c + v(u * 1.0, u * 0.6),
                c + v(u * 0.35, u * 0.1),
            ]);
            poly(vec![
                c + v(u * 0.35, -u * 1.0),
                c + v(u * 1.0, -u * 0.6),
                c + v(u * 0.35, -u * 0.1),
            ]);
        }
        Icon::Repeat => {
            painter.rect_stroke(
                egui::Rect::from_center_size(c, v(u * 2.0, u * 1.3)),
                u * 0.6,
                stroke,
            );
            poly(vec![
                c + v(u * 0.2, -u * 1.0),
                c + v(u * 0.2, -u * 0.3),
                c + v(u * 0.9, -u * 0.65),
            ]);
        }
    }
}

// botón redondo: crece al pasar el mouse, se achica al apretar.
// primary = botón principal (relleno rosado); active = encendido (mezclar, repetir, silencio)
fn round_button(
    ui: &mut egui::Ui,
    icon: Icon,
    diameter: f32,
    primary: bool,
    active: bool,
    tip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(diameter, diameter), egui::Sense::click());
    let hover_t = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);
    let press = resp.is_pointer_button_down_on();
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let scale = 1.0 + 0.08 * hover_t - if press { 0.1 } else { 0.0 };
    let r = diameter / 2.0 * scale;
    let c = rect.center();
    let painter = ui.painter();
    let mix = |a: egui::Color32, b: egui::Color32, t: f32| a.lerp_to_gamma(b, t);
    let (fill, fg) = if primary {
        (
            mix(aur::colors().ink, aur::colors().bg, hover_t * 0.12),
            aur::colors().white,
        )
    } else if active {
        (
            mix(aur::colors().soft, accent(), hover_t * 0.2),
            aur::colors().ink,
        )
    } else {
        (
            mix(aur::colors().bg, aur::colors().soft, hover_t),
            aur::colors().ink,
        )
    };
    painter.circle_filled(c, r, fill);
    if active && !primary {
        painter.circle_stroke(c, r, egui::Stroke::new(1.2_f32, accent()));
    }
    draw_icon(painter, icon, c, r * 0.42, fg);
    resp.on_hover_text(tip)
}

// botón rosado con texto oscuro (antes el texto blanco casi no se leía)
fn accent_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let r = ui.add(
        egui::Button::new(
            egui::RichText::new(text)
                .strong()
                .color(aur::colors().on_accent),
        )
        .fill(accent())
        .rounding(egui::Rounding::same(16.0))
        .min_size(egui::vec2(72.0, 28.0)),
    );
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

// ---------- álbumes y artistas: info de internet (Deezer) ----------
type Groups = std::collections::BTreeMap<String, std::collections::BTreeMap<String, Vec<PathBuf>>>;

#[derive(Clone, Default)]
#[allow(dead_code)]
struct AlbumInfo {
    title: String,
    artist: String,
    year: String,
    genre: String,
    label: String,
    nb_tracks: u32,
    duration: u32,
}

struct AlbumEntry {
    artist: String,
    album: String,
    songs: Vec<PathBuf>,
    id: u64,
}

fn albumes_dir() -> PathBuf {
    home().join(".cache/teto-player/albumes")
}

fn album_key(artist: &str, album: &str) -> String {
    path_key(Path::new(&format!(
        "{}|{}",
        artist.to_lowercase(),
        album.to_lowercase()
    )))
}

fn album_cover_path(artist: &str, album: &str) -> PathBuf {
    albumes_dir().join(format!("{}.jpg", album_key(artist, album)))
}

fn album_info_path(artist: &str, album: &str) -> PathBuf {
    albumes_dir().join(format!("{}.json", album_key(artist, album)))
}

fn song_albums_path() -> PathBuf {
    home().join(".cache/teto-player/albumes_canciones.json")
}

fn load_song_albums() -> HashMap<String, (String, u64)> {
    let mut out = HashMap::new();
    if let Some(Value::Object(map)) = fs::read_to_string(song_albums_path())
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    {
        for (k, v) in map {
            if let (Some(a), Some(id)) = (
                v.get(0).and_then(|x| x.as_str()),
                v.get(1).and_then(|x| x.as_u64()),
            ) {
                out.insert(k, (a.to_string(), id));
            }
        }
    }
    out
}

fn save_song_albums(map: &HashMap<String, (String, u64)>) {
    let obj: serde_json::Map<String, Value> = map
        .iter()
        .map(|(k, (a, id))| (k.clone(), serde_json::json!([a, id])))
        .collect();
    if let Some(parent) = song_albums_path().parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(song_albums_path(), Value::Object(obj).to_string());
}

fn deezer_json(url: &str) -> Option<Value> {
    let out = Command::new("curl")
        .args(["-fsSL", "--max-time", "8", url])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    serde_json::from_slice(&out.stdout).ok()
}

// ¿en qué álbum salió esta canción? (artista + título -> álbum e id de Deezer)
fn lookup_song_album(artist: &str, title: &str) -> Option<(String, u64)> {
    for q in [
        format!("artist:\"{artist}\" track:\"{title}\""),
        format!("{artist} {title}"),
    ] {
        let Some(v) = deezer_json(&format!(
            "https://api.deezer.com/search?q={}",
            url_encode(&q)
        )) else {
            continue;
        };
        if let Some(alb) = v
            .get("data")
            .and_then(|d| d.as_array())
            .and_then(|a| a.first())
            .and_then(|f| f.get("album"))
        {
            if let (Some(t), Some(id)) = (
                alb.get("title").and_then(|x| x.as_str()),
                alb.get("id").and_then(|x| x.as_u64()),
            ) {
                return Some((t.to_string(), id));
            }
        }
    }
    None
}

// baja la info del álbum (año, género, sello, canciones) y su portada
fn fetch_album_info(artist: &str, album: &str, id: u64) -> bool {
    let _ = fs::create_dir_all(albumes_dir());
    let id = if id != 0 {
        id
    } else {
        let mut found = 0;
        for q in [
            format!("artist:\"{artist}\" album:\"{album}\""),
            format!("{artist} {album}"),
        ] {
            if let Some(v) = deezer_json(&format!(
                "https://api.deezer.com/search/album?q={}",
                url_encode(&q)
            )) {
                if let Some(i) = v
                    .get("data")
                    .and_then(|d| d.as_array())
                    .and_then(|a| a.first())
                    .and_then(|f| f.get("id"))
                    .and_then(|x| x.as_u64())
                {
                    found = i;
                    break;
                }
            }
        }
        found
    };
    if id == 0 {
        return false;
    }
    let Some(v) = deezer_json(&format!("https://api.deezer.com/album/{id}")) else {
        return false;
    };
    let text = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let info = serde_json::json!({
        "title": text("title"),
        "artist": v.get("artist").and_then(|a| a.get("name")).and_then(|x| x.as_str()).unwrap_or(""),
        "year": text("release_date").chars().take(4).collect::<String>(),
        "genre": v.get("genres").and_then(|g| g.get("data")).and_then(|d| d.get(0)).and_then(|g| g.get("name")).and_then(|x| x.as_str()).unwrap_or(""),
        "label": text("label"),
        "nb_tracks": v.get("nb_tracks").and_then(|x| x.as_u64()).unwrap_or(0),
        "duration": v.get("duration").and_then(|x| x.as_u64()).unwrap_or(0),
    });
    let cover = v
        .get("cover_big")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if !cover.is_empty() {
        let dest = album_cover_path(artist, album);
        let tmp = dest.with_extension("tmp");
        let ok = Command::new("curl")
            .args(["-fsSL", "--max-time", "10", "-o"])
            .arg(&tmp)
            .arg(&cover)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            let _ = fs::rename(&tmp, &dest);
        } else {
            let _ = fs::remove_file(&tmp);
        }
    }
    fs::write(album_info_path(artist, album), info.to_string()).is_ok()
}

fn read_album_info(artist: &str, album: &str) -> Option<AlbumInfo> {
    let v: Value =
        serde_json::from_str(&fs::read_to_string(album_info_path(artist, album)).ok()?).ok()?;
    let text = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    Some(AlbumInfo {
        title: text("title"),
        artist: text("artist"),
        year: text("year"),
        genre: text("genre"),
        label: text("label"),
        nb_tracks: v.get("nb_tracks").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
        duration: v.get("duration").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
    })
}

fn cover_uv_for_texture(texture: egui::Vec2, rect: egui::Vec2, focus_y: f32) -> egui::Rect {
    let texture_aspect = texture.x / texture.y.max(1.0);
    let rect_aspect = rect.x / rect.y.max(1.0);
    if texture_aspect > rect_aspect {
        let visible_w = rect_aspect / texture_aspect;
        let left = (1.0 - visible_w) * 0.5;
        egui::Rect::from_min_max(egui::pos2(left, 0.0), egui::pos2(left + visible_w, 1.0))
    } else {
        let visible_h = texture_aspect / rect_aspect.max(0.001);
        let top = (focus_y - visible_h * focus_y).clamp(0.0, 1.0 - visible_h);
        egui::Rect::from_min_max(egui::pos2(0.0, top), egui::pos2(1.0, top + visible_h))
    }
}

fn hue_color(name: &str, s: f32, v: f32) -> egui::Color32 {
    let key = artist_key(name).into_iter().collect::<String>();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut h);
    egui::ecolor::Hsva::new((h.finish() % 360) as f32 / 360.0, s, v, 1.0).into()
}

fn grid_layout(avail: f32, min_w: f32, gap: f32) -> (usize, f32) {
    let cols = (((avail + gap) / (min_w + gap)).floor() as usize).max(1);
    let w = (avail - gap * (cols as f32 - 1.0)) / cols as f32;
    (cols, w)
}

// portadas rectangulares (16:9 de YouTube...) -> cuadrado del centro, sin estirar
fn square_crop(img: image::RgbaImage) -> image::RgbaImage {
    let (w, h) = (img.width(), img.height());
    if w == h {
        return img;
    }
    let side = w.min(h);
    image::imageops::crop_imm(&img, (w - side) / 2, (h - side) / 2, side, side).to_image()
}

fn downscale_max_rgba(img: image::RgbaImage, max_side: u32) -> image::RgbaImage {
    let max_dim = img.width().max(img.height());
    if max_dim <= max_side {
        return img;
    }
    let scale = max_side as f32 / max_dim as f32;
    let w = ((img.width() as f32 * scale).round() as u32).max(1);
    let h = ((img.height() as f32 * scale).round() as u32).max(1);
    image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle)
}

const ROW_H: f32 = 56.0;

fn accent() -> egui::Color32 {
    aur::colors().yellow
}

// lo que pasó en una fila de canción
#[derive(Default)]
struct RowOut {
    play: bool,
    toggle: Option<String>,
    new_pl: bool,
    delete: bool,
}

fn needs_instrumental_video_status(status: &str) -> bool {
    let s = status.trim().to_ascii_lowercase();
    s.starts_with("instrumental") || s.starts_with("no disponible")
}

fn video_tools_ready() -> bool {
    ["yt-dlp", "mpv", "ffmpeg"].iter().all(|tool| {
        Command::new("sh")
            .args(["-lc", &format!("command -v {tool}")])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    })
}

enum VideoEvent {
    Source(String, Result<Option<String>, String>),
    Validated(String, Result<PathBuf, String>),
}

// =====================================================
//  PLAYER
// =====================================================
struct Player {
    aur: aur::State,
    downloader: Downloader,
    view: View,
    songs: Vec<PathBuf>,
    filter: String,
    shuffle: bool,
    repeat: bool,
    muted: bool,
    volume: f32,
    child: Option<Child>,
    video_download: Option<Child>,
    video: video::Player,
    video_key: String,
    video_target: Option<PathBuf>,
    video_status: String,
    video_events_tx: mpsc::Sender<VideoEvent>,
    video_events_rx: mpsc::Receiver<VideoEvent>,
    now: Arc<Mutex<String>>,
    now_album: Arc<Mutex<String>>,
    now_path: Arc<Mutex<Option<PathBuf>>>,
    confirm: Option<PathBuf>,
    gfilter: String,
    metadata: Arc<Mutex<HashMap<PathBuf, (String, String)>>>,
    metadata_scanning: Arc<AtomicBool>,
    catalog_songs: Arc<Mutex<Option<Vec<PathBuf>>>>,
    playlists: Vec<String>,
    pl_files: HashMap<String, Vec<String>>,
    new_name: Option<String>,
    new_pl_for: Option<PathBuf>,
    new_pl_name: String,
    confirm_pl: bool,
    last_scan: Instant,
    duplicate_groups: Vec<Vec<PathBuf>>,
    pending_delete: Option<Vec<PathBuf>>,
    dup_one: Option<PathBuf>,
    msg: Option<(bool, String)>,
    covers: HashMap<PathBuf, egui::TextureHandle>,
    cover_order: VecDeque<PathBuf>,
    covers_missing: HashSet<PathBuf>,
    thumb_tx: mpsc::Sender<(PathBuf, egui::Context)>,
    thumb_pending: HashSet<PathBuf>,
    background_covers: HashMap<(PathBuf, egui::Color32, bool), egui::TextureHandle>,
    background_missing: HashSet<PathBuf>,
    artist_pics_pending: HashSet<String>,
    artist_tx: mpsc::Sender<(String, egui::Context)>,
    artist_textures: HashMap<String, egui::TextureHandle>,
    artist_tex_missing: HashSet<String>,
    song_album: Arc<Mutex<HashMap<String, (String, u64)>>>,
    song_album_scanning: Arc<AtomicBool>,
    album_tx: mpsc::Sender<(String, String, u64, egui::Context)>,
    album_pending: HashSet<(String, String)>,
    album_infos: HashMap<(String, String), Option<AlbumInfo>>,
    album_textures: HashMap<(String, String), egui::TextureHandle>,
    album_tex_missing: HashSet<(String, String)>,
    afilter: String,
    last_kick: Instant,
    lyrics: Arc<Mutex<String>>,
    lyrics_key: String,
    lyrics_force_next: bool,
    lyrics_status: Arc<Mutex<String>>,
    lyrics_tx: mpsc::Sender<(u64, lyrics::Found)>,
    lyrics_rx: mpsc::Receiver<(u64, lyrics::Found)>,
    lyrics_gen: Arc<AtomicU64>,
    disc_angle: f32,
    last_disc_tick: Instant,
    playing_flag: Arc<AtomicBool>,
    artist_cache: Arc<Mutex<HashMap<String, String>>>,
    canonical_artist_cache: Arc<Mutex<HashMap<String, String>>>,
    artist_scanning: Arc<AtomicBool>,
    synced_lyrics: Arc<Mutex<Arc<Vec<(f32, String)>>>>,
    position: Arc<Mutex<f32>>,
    lyrics_visible: Arc<AtomicBool>,
    length: Arc<Mutex<f32>>,
    real_volume: Arc<Mutex<Option<f32>>>,
    pos_clock: Arc<Mutex<Instant>>,
    seek_drag: Option<f32>,
    seek_hold: Option<(f32, Instant)>,
    vol_changed_at: Instant,
    last_save: Instant,
    last_saved_json: String,
    saved_current: Option<String>,
    saved_pos: f32,
}

impl Player {
    fn new() -> Self {
        let now = Arc::new(Mutex::new(String::new()));
        let now_album = Arc::new(Mutex::new(String::new()));
        let now_path = Arc::new(Mutex::new(None));
        let length = Arc::new(Mutex::new(0.0f32));
        let real_volume = Arc::new(Mutex::new(None::<f32>));
        let position = Arc::new(Mutex::new(0.0f32));
        let pos_clock = Arc::new(Mutex::new(Instant::now()));
        let playing_flag = Arc::new(AtomicBool::new(false));
        let lyrics_visible = Arc::new(AtomicBool::new(false));
        {
            let n = now.clone();
            let alb = now_album.clone();
            let np = now_path.clone();
            let len = length.clone();
            let volume = real_volume.clone();
            let pos = position.clone();
            let clock = pos_clock.clone();
            let playing = playing_flag.clone();
            let visible = lyrics_visible.clone();
            thread::spawn(move || {
                let saved = Mutex::new(String::new());
                let mut last_queue = Instant::now() - Duration::from_secs(3);
                loop {
                    // Una sola fuente: el socket de este reproductor, nunca otro mpv.
                    if let Some(s) = playback::read(&mpv_socket()) {
                        *n.lock().unwrap() = s.now;
                        *np.lock().unwrap() = s.path;
                        *alb.lock().unwrap() = s.album;
                        *len.lock().unwrap() = s.duration;
                        *volume.lock().unwrap() = s.volume;
                        *pos.lock().unwrap() = s.position;
                        *clock.lock().unwrap() = Instant::now();
                        playing.store(s.playing, Ordering::Release);
                    } else {
                        playing.store(false, Ordering::Release);
                    }
                    if last_queue.elapsed() > Duration::from_secs(2) {
                        save_live_queue(&saved);
                        last_queue = Instant::now();
                    }
                    thread::sleep(Duration::from_millis(
                        if visible.load(Ordering::Acquire) || playing.load(Ordering::Acquire) {
                            200
                        } else {
                            800
                        },
                    ));
                }
            });
        }
        // portadas: un solo hilo con ffmpeg
        let (thumb_tx, thumb_rx) = mpsc::channel::<(PathBuf, egui::Context)>();
        thread::spawn(move || {
            while let Ok((path, ctx)) = thumb_rx.recv() {
                let dest = thumb_path(&path);
                if !dest.exists() {
                    let _ = fs::create_dir_all(covers_dir());
                    let tmp = dest.with_extension("tmp.jpg");
                    let ok = Command::new("ffmpeg")
                        .args(["-y", "-loglevel", "error", "-i"])
                        .arg(&path)
                        .args([
                            "-an",
                            "-frames:v",
                            "1",
                            "-vf",
                            "crop=min(iw\\,ih):min(iw\\,ih),scale=1024:1024:flags=lanczos",
                            "-threads",
                            "1",
                        ])
                        .arg(&tmp)
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                        && tmp.exists();
                    if ok {
                        let _ = fs::rename(&tmp, &dest);
                    } else {
                        let _ = fs::remove_file(&tmp);
                        let _ = fs::write(thumb_none_path(&path), b"");
                    }
                }
                ctx.request_repaint();
            }
        });
        // fotos de artistas: un solo hilo, de a una
        let (artist_tx, artist_rx) = mpsc::channel::<(String, egui::Context)>();
        thread::spawn(move || {
            while let Ok((artist, ctx)) = artist_rx.recv() {
                let dest = artist_pic_path(&artist);
                let none = dest.with_extension("none");
                if !existing_artist_pic_path(&artist).is_file()
                    && (!none.exists() || !artist_none_is_fresh(&none))
                {
                    let _ = fs::remove_file(&none);
                    if !fetch_artist_picture(&artist, &dest) {
                        let _ = fs::write(&none, b"");
                    }
                    thread::sleep(Duration::from_millis(150));
                }
                ctx.request_repaint();
            }
        });
        // info de álbumes: un solo hilo, de a uno
        let (album_tx, album_rx) = mpsc::channel::<(String, String, u64, egui::Context)>();
        thread::spawn(move || {
            while let Ok((artist, album, id, ctx)) = album_rx.recv() {
                let info = album_info_path(&artist, &album);
                if !info.exists() && !info.with_extension("none").exists() {
                    if !fetch_album_info(&artist, &album, id) {
                        let _ = fs::create_dir_all(albumes_dir());
                        let _ = fs::write(info.with_extension("none"), b"");
                    }
                    thread::sleep(Duration::from_millis(200));
                }
                ctx.request_repaint();
            }
        });
        let st = load_state();
        let songs = list_songs();
        let tags = catalog::load_tags(&songs);
        let (lyrics_tx, lyrics_rx) = mpsc::channel();
        let (video_events_tx, video_events_rx) = mpsc::channel();
        let mut me = Self {
            aur: aur::State::load(),
            downloader: Downloader::new(),
            view: View::Musica,
            songs,
            filter: String::new(),
            shuffle: st["shuffle"].as_bool().unwrap_or(false),
            repeat: st["repeat"].as_bool().unwrap_or(false),
            muted: false,
            volume: st["volume"]
                .as_f64()
                .map(|v| (v as f32).clamp(0.0, 1.0))
                .unwrap_or(0.7),
            child: None,
            video_download: None,
            video: video::Player::default(),
            video_key: String::new(),
            video_target: None,
            video_status: String::new(),
            video_events_tx,
            video_events_rx,
            now,
            now_album,
            now_path,
            confirm: None,
            gfilter: String::new(),
            metadata: Arc::new(Mutex::new(tags)),
            metadata_scanning: Arc::new(AtomicBool::new(false)),
            catalog_songs: Arc::new(Mutex::new(None)),
            playlists: Vec::new(),
            pl_files: HashMap::new(),
            new_name: None,
            new_pl_for: None,
            new_pl_name: String::new(),
            confirm_pl: false,
            last_scan: Instant::now(),
            duplicate_groups: Vec::new(),
            pending_delete: None,
            dup_one: None,
            msg: None,
            covers: HashMap::new(),
            cover_order: VecDeque::new(),
            covers_missing: HashSet::new(),
            thumb_tx,
            thumb_pending: HashSet::new(),
            background_covers: HashMap::new(),
            background_missing: HashSet::new(),
            artist_pics_pending: HashSet::new(),
            artist_tx,
            artist_textures: HashMap::new(),
            artist_tex_missing: HashSet::new(),
            song_album: Arc::new(Mutex::new(load_song_albums())),
            song_album_scanning: Arc::new(AtomicBool::new(false)),
            album_tx,
            album_pending: HashSet::new(),
            album_infos: HashMap::new(),
            album_textures: HashMap::new(),
            album_tex_missing: HashSet::new(),
            afilter: String::new(),
            last_kick: Instant::now() - Duration::from_secs(10),
            lyrics: Arc::new(Mutex::new("Nada sonando.".into())),
            lyrics_key: String::new(),
            lyrics_force_next: false,
            lyrics_status: Arc::new(Mutex::new("Nada sonando".into())),
            lyrics_tx,
            lyrics_rx,
            lyrics_gen: Arc::new(AtomicU64::new(0)),
            disc_angle: 0.0,
            last_disc_tick: Instant::now(),
            playing_flag,
            artist_cache: Arc::new(Mutex::new(load_artist_cache())),
            canonical_artist_cache: Arc::new(Mutex::new(load_canonical_artist_cache())),
            artist_scanning: Arc::new(AtomicBool::new(false)),
            synced_lyrics: Arc::new(Mutex::new(Arc::new(Vec::new()))),
            position,
            lyrics_visible,
            length,
            real_volume,
            pos_clock,
            seek_drag: None,
            seek_hold: None,
            vol_changed_at: Instant::now() - Duration::from_secs(10),
            last_save: Instant::now(),
            last_saved_json: String::new(),
            saved_current: st["current"].as_str().map(|s| s.to_string()),
            saved_pos: st["position"].as_f64().unwrap_or(0.0) as f32,
        };
        me.refresh_playlists();
        // Solo un mpv de Teto evita restaurar. Otro reproductor puede estar abierto.
        let mpv_vivo = std::os::unix::net::UnixStream::connect(mpv_socket()).is_ok();
        if !mpv_vivo {
            me.resume_last();
        }
        me
    }

    // abre la última canción, en el minuto donde quedó, en pausa
    fn resume_last(&mut self) {
        let saved = fs::read_to_string(queue_path())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null);
        let Some(restored) = queue::load(&saved, &music_dir(), self.saved_current.as_deref())
        else {
            return;
        };
        let name = file_name(&restored.tracks[restored.index]);
        let start = if self.saved_current.as_deref() == Some(&name) {
            self.saved_pos
        } else {
            0.0
        };
        self.start_mpv(
            restored.tracks,
            restored.index,
            start,
            true,
            self.shuffle && !restored.exact_order,
        );
    }

    // estado que se guarda cada 2 s (solo si cambió)
    fn save_state(&mut self, current: Option<&Path>) {
        if let Some(p) = current {
            self.saved_current = Some(file_name(p));
            let len = *self.length.lock().unwrap();
            let pos = self.estimated_pos(self.playing_flag.load(Ordering::Acquire));
            self.saved_pos = if len > 0.0 && pos > len - 3.0 {
                0.0
            } else {
                pos
            };
        }
        let json = serde_json::json!({
            "volume": ((self.volume as f64) * 100.0).round() / 100.0,
            "shuffle": self.shuffle,
            "repeat": self.repeat,
            "current": self.saved_current,
            "position": ((self.saved_pos as f64) * 10.0).round() / 10.0,
        })
        .to_string();
        if json != self.last_saved_json {
            write_atomic(&state_path(), &json);
            self.last_saved_json = json;
        }
    }

    // por dónde va la canción (suaviza entre una lectura y otra)
    fn estimated_pos(&self, playing: bool) -> f32 {
        let len = *self.length.lock().unwrap();
        let cap = if len > 0.0 { len } else { f32::MAX };
        if let Some((t, at)) = self.seek_hold {
            if at.elapsed() < Duration::from_millis(900) {
                return (t + if playing {
                    at.elapsed().as_secs_f32()
                } else {
                    0.0
                })
                .min(cap);
            }
        }
        let p = *self.position.lock().unwrap();
        let extra = if playing {
            self.pos_clock
                .lock()
                .unwrap()
                .elapsed()
                .as_secs_f32()
                .min(1.0)
        } else {
            0.0
        };
        (p + extra).min(cap)
    }

    // barra de tiempo: "1:23  ──●────  3:45". Click o arrastre para saltar.
    fn progress_row(&mut self, ui: &mut egui::Ui, width: f32, playing: bool) {
        let len = *self.length.lock().unwrap();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 20.0), egui::Sense::hover());
        let pad = 42.0;
        let bar = egui::Rect::from_min_max(
            egui::pos2(rect.left() + pad, rect.top()),
            egui::pos2(rect.right() - pad, rect.bottom()),
        );
        let resp = ui.interact(
            bar,
            ui.id().with("seek-bar"),
            if len > 0.0 {
                egui::Sense::click_and_drag()
            } else {
                egui::Sense::hover()
            },
        );
        let est = self.estimated_pos(playing);
        let mut frac = if len > 0.0 {
            (est / len).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if len > 0.0 {
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let pointer_frac = resp
                .interact_pointer_pos()
                .or_else(|| ui.ctx().pointer_latest_pos())
                .map(|p| ((p.x - bar.left()) / bar.width().max(1.0)).clamp(0.0, 1.0));
            if resp.dragged() || resp.drag_started() || resp.clicked() {
                if let Some(f) = pointer_frac {
                    self.seek_drag = Some(f);
                }
            }
            if let Some(f) = self.seek_drag {
                frac = f;
            }
            if resp.drag_stopped() || resp.clicked() {
                if let Some(f) = self.seek_drag.take() {
                    let target = f * len;
                    self.seek_hold = Some((target, Instant::now()));
                    mpv_cmd(vec![
                        Value::from("seek"),
                        Value::from(target as f64),
                        Value::from("absolute"),
                    ]);
                    frac = f;
                }
            }
        }
        let active = len > 0.0 && (resp.hovered() || self.seek_drag.is_some());
        let shown = if len > 0.0 { frac * len } else { 0.0 };
        let total = if len > 0.0 {
            fmt_clock(len)
        } else {
            "--:--".to_string()
        };
        let color = aur::colors().muted;
        let font = egui::FontId::proportional(12.5);
        let p = ui.painter();
        p.text(
            egui::pos2(rect.left(), rect.center().y),
            egui::Align2::LEFT_CENTER,
            fmt_clock(shown),
            font.clone(),
            color,
        );
        p.text(
            egui::pos2(rect.right(), rect.center().y),
            egui::Align2::RIGHT_CENTER,
            total,
            font,
            color,
        );
        let h = if active { 5.0 } else { 3.0 };
        let track = egui::Rect::from_center_size(bar.center(), egui::vec2(bar.width(), h));
        p.rect_filled(track, h / 2.0, aur::colors().border);
        let x = track.left() + track.width() * frac;
        if frac > 0.0 {
            p.rect_filled(
                egui::Rect::from_min_max(track.min, egui::pos2(x, track.bottom())),
                h / 2.0,
                aur::colors().ink,
            );
        }
        let knob = if active {
            7.0
        } else if len > 0.0 {
            4.5
        } else {
            0.0
        };
        if knob > 0.0 {
            p.circle_filled(egui::pos2(x, track.center().y), knob, accent());
        }
    }

    fn refresh_playlists(&mut self) {
        self.playlists = list_playlists();
        self.pl_files = self
            .playlists
            .iter()
            .map(|n| (n.clone(), load_playlist(n)))
            .collect();
    }

    fn ensure_metadata_scan(&self) {
        let metadata = self.metadata.clone();
        let songs: Vec<_> = {
            let cached = metadata.lock().unwrap();
            self.songs
                .iter()
                .filter(|path| !cached.contains_key(*path))
                .cloned()
                .collect()
        };
        let catalog_songs = self.catalog_songs.clone();
        if songs.is_empty() && catalog_songs.lock().unwrap().as_ref() == Some(&self.songs) {
            return;
        }
        if self
            .metadata_scanning
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let scanning = self.metadata_scanning.clone();
        let library = self.songs.clone();
        thread::spawn(move || {
            // La búsqueda por nombre puede empezar mientras ffprobe lee las etiquetas.
            if !songs.is_empty() {
                let cached = metadata.lock().unwrap().clone();
                let _ = catalog::write(&library, &cached);
            }
            for path in songs {
                if metadata.lock().unwrap().contains_key(&path) {
                    continue;
                }
                let value = tags(&path);
                metadata.lock().unwrap().insert(path, value);
            }
            let cached = metadata.lock().unwrap().clone();
            if catalog::write(&library, &cached).is_ok() {
                *catalog_songs.lock().unwrap() = Some(library);
            }
            scanning.store(false, Ordering::Release);
        });
    }

    fn ensure_artist_scan(&self) {
        if self
            .artist_scanning
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let songs = self.songs.clone();
        let cache = self.artist_cache.clone();
        let scanning = self.artist_scanning.clone();
        thread::spawn(move || {
            for path in songs {
                let key = path.to_string_lossy().to_string();
                if cache.lock().unwrap().contains_key(&key) {
                    continue;
                }
                let artist = fallback_tags(&path).0;
                if artist != "Artista desconocido" {
                    continue;
                }
                let found = artist_from_deezer(&path)
                    .map(|(name, _)| name)
                    .unwrap_or_else(|| "Artista desconocido".into());
                cache.lock().unwrap().insert(key, found);
                save_artist_cache(&cache.lock().unwrap());
                thread::sleep(Duration::from_millis(400));
            }
            scanning.store(false, Ordering::Release);
        });
    }

    // artista para mostrar en una fila / en la letra
    fn subtitle_for(&self, p: &Path) -> String {
        let artist = self
            .metadata
            .lock()
            .unwrap()
            .get(p)
            .map(|m| m.0.clone())
            .unwrap_or_else(|| fallback_tags(p).0);
        if artist == "Artista desconocido" {
            if let Some(found) = searched_artist(p, &self.artist_cache.lock().unwrap()) {
                if found != "Artista desconocido" {
                    return format!("~{found}");
                }
            }
        }
        artist
    }

    // busca la letra en un hilo; si cambia la canción, la anterior se descarta
    fn fetch_lyrics(&mut self, ctx: &egui::Context, now: String, path: Option<PathBuf>) {
        let generation = self.lyrics_gen.fetch_add(1, Ordering::AcqRel) + 1;
        *self.synced_lyrics.lock().unwrap() = Arc::new(Vec::new());
        *self.lyrics.lock().unwrap() = "Buscando letra…".into();
        *self.lyrics_status.lock().unwrap() = "Buscando…".into();
        let tx = self.lyrics_tx.clone();
        let offline = self.aur.offline;
        let force = std::mem::take(&mut self.lyrics_force_next);
        let ctx = ctx.clone();
        thread::spawn(move || {
            let found = lyrics::load(path.as_deref(), &now, offline, force);
            if tx.send((generation, found)).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    fn open_lyrics(&mut self) {
        self.aur.entered = Instant::now();
        self.view = View::Letras;
    }

    fn open_player(&mut self) {
        self.aur.entered = Instant::now();
        self.view = View::Reproductor;
    }

    fn play_list(&mut self, list: Vec<PathBuf>, idx: usize) {
        if list.is_empty() {
            return;
        }
        self.start_mpv(list, idx, 0.0, false, self.shuffle);
    }

    // start > 1: empieza en ese segundo; paused: queda en pausa
    fn start_mpv(
        &mut self,
        list: Vec<PathBuf>,
        idx: usize,
        start: f32,
        paused: bool,
        shuffle: bool,
    ) {
        if list.is_empty() {
            return;
        }
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let sock = mpv_socket();
        if !stop_existing_mpv(&sock) {
            self.msg = Some((
                false,
                "Teto Player no pudo cerrar su sesión anterior de mpv.".into(),
            ));
            return;
        }
        let idx = idx.min(list.len() - 1);
        let _ = fs::remove_file(&sock);
        let mut c = Command::new("mpv");
        c.args(["--no-video", "--no-terminal", "--script-opts=player=1"])
            .arg(if shuffle {
                "--shuffle=yes"
            } else {
                "--shuffle=no"
            })
            .arg(format!("--volume={}", (self.volume * 100.0) as i32))
            .arg(format!("--input-ipc-server={}", sock.display()))
            .arg(format!("--playlist-start={idx}"));
        if self.repeat {
            c.arg("--loop-playlist=inf");
        }
        if self.muted {
            c.arg("--mute=yes");
        }
        if paused {
            c.arg("--pause");
        }
        for (i, p) in list.iter().enumerate() {
            if i == idx && start > 1.0 {
                // la opción --start vale solo para esta canción
                c.arg("--{")
                    .arg(format!("--start={start:.1}"))
                    .arg(p)
                    .arg("--}");
            } else {
                c.arg(p);
            }
        }
        self.child = c.spawn().ok();
    }

    fn playlist_songs(&self, name: &str) -> Vec<PathBuf> {
        self.pl_files
            .get(name)
            .map(|v| {
                v.iter()
                    .map(|f| music_dir().join(f))
                    .filter(|p| p.exists())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn add_to_playlist(&self, name: &str, p: &Path) {
        let mut v = load_playlist(name);
        let f = file_name(p);
        if !v.contains(&f) {
            v.push(f);
            save_playlist(name, &v);
        }
    }

    // aplica lo que pasó en una fila; devuelve true si hay que tocar
    fn apply_row(&mut self, p: &Path, out: RowOut) -> bool {
        if let Some(n) = out.toggle {
            let mut v = load_playlist(&n);
            let f = file_name(p);
            if v.contains(&f) {
                v.retain(|x| x != &f);
            } else {
                v.push(f);
            }
            save_playlist(&n, &v);
            self.refresh_playlists();
        }
        if out.new_pl {
            self.new_pl_for = Some(p.to_path_buf());
            self.new_pl_name.clear();
        }
        if out.delete {
            self.confirm = Some(p.to_path_buf());
        }
        out.play
    }

    fn delete_files(&mut self, paths: &[PathBuf]) {
        let mut ok = 0;
        let mut errors = Vec::new();
        for p in paths {
            if !p.exists() {
                errors.push(format!("{}: ya no existe", file_name(p)));
                continue;
            }
            match fs::remove_file(p) {
                Ok(_) => ok += 1,
                Err(e) => errors.push(format!("{}: {}", file_name(p), e)),
            }
        }
        self.songs = list_songs();
        self.duplicate_groups = find_dup_groups(&self.songs);
        self.msg = Some(if errors.is_empty() {
            (true, format!("Borrados {ok} archivos."))
        } else {
            (
                false,
                format!("Borrados {ok}. No pude borrar:\n{}", errors.join("\n")),
            )
        });
    }

    // ---------- artistas y álbumes ----------
}

impl eframe::App for Player {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // La cola se guarda continuamente desde el lector de estado de mpv.
        // El cierre de la ventana no debe bloquearse esperando al socket.
        if let Some(mut player) = self.child.take() {
            let _ = player.kill();
        }
        if let Some(mut child) = self.video_download.take() {
            let _ = child.kill();
        }
        self.video.stop();
    }

    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        // El cierre se procesa antes de escaneos o creación de nuevas texturas.
        if ctx.input(|input| input.viewport().close_requested()) {
            return;
        }
        self.aur.theme.update(ctx);
        let in_lyrics = matches!(self.view, View::Letras | View::Reproductor);
        self.lyrics_visible.store(in_lyrics, Ordering::Release);
        if !in_lyrics && (self.video.running() || self.video_download.is_some()) {
            self.stop_video();
        }
        let playing = self.playing_flag.load(Ordering::Acquire);
        let animated = in_lyrics || matches!(self.view, View::Reproductor);
        ctx.request_repaint_after(if playing {
            Duration::from_millis(if animated { 33 } else { 250 })
        } else if animated {
            Duration::from_millis(250)
        } else {
            Duration::from_secs(1)
        });
        // mira la carpeta cada 3 s (así ve lo que baja la ventana de descargas)
        if self.last_scan.elapsed() > Duration::from_secs(3) {
            self.songs = list_songs();
            self.refresh_playlists();
            self.last_scan = Instant::now();
        }

        // escaneos en segundo plano (metadatos, artistas, álbumes) solo en las vistas que los usan
        if self.last_kick.elapsed() > Duration::from_secs(2) {
            self.last_kick = Instant::now();
            self.ensure_metadata_scan();
            if !self.aur.offline
                && matches!(
                    self.view,
                    View::Biblioteca
                        | View::Artistas
                        | View::Artista(_)
                        | View::Albumes
                        | View::Album(_, _)
                )
            {
                self.ensure_artist_scan();
                self.ensure_song_album_scan();
            }
        }

        // qué canción suena
        let now = self.now.lock().unwrap().clone();
        let now_path = self.now_path.lock().unwrap().clone();
        let current: Option<PathBuf> = now_path.filter(|p| p.exists()).or_else(|| {
            if now.is_empty() {
                None
            } else {
                self.songs
                    .iter()
                    .find(|p| now.contains(&song_name(p)))
                    .cloned()
            }
        });

        // el volumen real de mpv (por si lo cambiaste con las teclas Fn): la barra lo sigue
        if self.vol_changed_at.elapsed() > Duration::from_secs(2) {
            if let Some(v) = *self.real_volume.lock().unwrap() {
                let v = v.clamp(0.0, 1.0);
                if (v - self.volume).abs() > 0.015 {
                    self.volume = v;
                }
            }
        }
        // memoria: volumen, canción y minuto
        if self.last_save.elapsed() > Duration::from_secs(2) {
            self.last_save = Instant::now();
            self.save_state(current.as_deref());
        }

        // la letra se busca sola cuando cambia la canción
        if in_lyrics && (!now.is_empty() || current.is_some()) {
            let key = format!(
                "{}:{}",
                self.aur.offline,
                current
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| now.clone())
            );
            if key != self.lyrics_key {
                self.lyrics_key = key;
                self.fetch_lyrics(ctx, now.clone(), current.clone());
            }
        }

        if in_lyrics {
            let status = self
                .lyrics_status
                .lock()
                .map(|s| s.clone())
                .unwrap_or_default();
            self.ensure_instrumental_video(ctx, current.as_deref(), &status);
        }

        // Se acepta cada respuesta en el hilo de la ventana. Una búsqueda
        // anterior nunca puede escribir la letra de la canción siguiente.
        let lyric_updates: Vec<_> = self.lyrics_rx.try_iter().collect();
        for (generation, found) in lyric_updates {
            if generation == self.lyrics_gen.load(Ordering::Acquire) {
                *self.synced_lyrics.lock().unwrap() = Arc::new(found.timed);
                *self.lyrics.lock().unwrap() = found.text;
                *self.lyrics_status.lock().unwrap() = found.status.clone();
                self.ensure_instrumental_video(ctx, current.as_deref(), &found.status);
            }
        }

        self.poll_video_download(ctx);

        self.aur_shell(ctx, current.clone(), now.clone(), playing);

        // ----- ventana: borrar canción -----
        if let Some(p) = self.confirm.clone() {
            let mut yes = false;
            let mut no = false;
            egui::Window::new("¿Borrar canción?")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(song_name(&p));
                    ui.label("Se borra el archivo del disco.");
                    ui.horizontal(|ui| {
                        if ui.button("Sí, borrar").clicked() {
                            yes = true;
                        }
                        if ui.button("Cancelar").clicked() {
                            no = true;
                        }
                    });
                });
            if yes {
                self.delete_files(std::slice::from_ref(&p));
                self.confirm = None;
            }
            if no {
                self.confirm = None;
            }
        }

        // ----- ventana: nueva playlist para una canción -----
        if let Some(p) = self.new_pl_for.clone() {
            let mut make = false;
            let mut cancel = false;
            egui::Window::new("Nueva playlist")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(format!("Para: {}", song_name(&p)));
                    let r = ui.text_edit_singleline(&mut self.new_pl_name);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        make = true;
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Crear y agregar").clicked() {
                            make = true;
                        }
                        if ui.button("Cancelar").clicked() {
                            cancel = true;
                        }
                    });
                });
            if make {
                let name = self.new_pl_name.trim().replace(['/', '\\'], "-");
                if !name.is_empty() {
                    if !self.playlists.contains(&name) {
                        save_playlist(&name, &[]);
                    }
                    self.add_to_playlist(&name, &p);
                    self.refresh_playlists();
                    self.new_pl_for = None;
                }
            }
            if cancel {
                self.new_pl_for = None;
            }
        }
    }
}

fn main() -> eframe::Result<()> {
    if std::env::args().any(|a| a == "--descargas") {
        let options = eframe::NativeOptions {
            // En Wayland el último SwapBuffers con VSync puede esperar un
            // frame callback que ya no llegará tras cerrar la superficie.
            // La interfaz programa sus repintados; no necesita bloquear EGL.
            vsync: false,
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([700.0, 780.0])
                .with_app_id("layer-descargas"),
            ..Default::default()
        };
        return eframe::run_native(
            "layer · Descargas",
            options,
            Box::new(|cc| {
                theme(&cc.egui_ctx);
                configure_fonts(&cc.egui_ctx);
                let mut downloader = Downloader::new();
                downloader.appearance = Some(aur::State::load());
                Ok(Box::new(downloader))
            }),
        );
    }
    let options = eframe::NativeOptions {
        vsync: false,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240.0, 820.0])
            .with_min_inner_size([760.0, 600.0])
            .with_app_id("layer"),
        ..Default::default()
    };
    eframe::run_native(
        "layer",
        options,
        Box::new(|cc| {
            theme(&cc.egui_ctx);
            configure_fonts(&cc.egui_ctx);
            let mut player = Player::new();
            match std::env::var("TETO_VIEW").ok().as_deref() {
                Some("biblioteca") => player.view = View::Biblioteca,
                Some("artistas") => player.view = View::Artistas,
                Some("albumes") => player.view = View::Albumes,
                Some("descargas") => player.view = View::Descargas,
                Some("reproductor") => player.view = View::Reproductor,
                Some(v) if v.starts_with("artista:") => {
                    player.view = View::Artista(v["artista:".len()..].to_string())
                }
                Some(v) if v.starts_with("album:") => {
                    if let Some((a, b)) = v["album:".len()..].split_once('|') {
                        player.view = View::Album(a.to_string(), b.to_string());
                    }
                }
                _ => {}
            }
            if std::env::var("TETO_VIEW").ok().as_deref() == Some("letras") {
                player.view = View::Letras;
                player.open_lyrics();
            }
            Ok(Box::new(player))
        }),
    )
}

fn norm_name(p: &PathBuf) -> String {
    let mut s = song_name(p).to_lowercase();
    for t in ["mp3m", ".mp3", "mp3", "(1)", "(2)", "(3)", "copia", "copy"] {
        s = s.replace(t, "");
    }
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

fn find_dup_groups(songs: &[PathBuf]) -> Vec<Vec<PathBuf>> {
    let mut m: HashMap<String, Vec<PathBuf>> = Default::default();
    for p in songs {
        m.entry(norm_name(p)).or_default().push(p.clone());
    }
    let mut groups: Vec<Vec<PathBuf>> = m.into_values().filter(|v| v.len() > 1).collect();
    groups.sort_by_key(|g| song_name(&g[0]).to_lowercase());
    groups
}

#[cfg(test)]
mod video_tests {
    use super::*;

    #[test]
    fn recognizes_all_instrumental_status_variants() {
        assert!(needs_instrumental_video_status("Instrumental"));
        assert!(needs_instrumental_video_status("Instrumental · LRCLIB"));
        assert!(needs_instrumental_video_status(
            "Instrumental · LRCLIB · guardada"
        ));
        assert!(needs_instrumental_video_status("No disponible"));
        assert!(!needs_instrumental_video_status("Sincronizada · LRCLIB"));
        assert!(!needs_instrumental_video_status("Buscando…"));
        assert!(!needs_instrumental_video_status("Sin conexión"));
        assert!(!needs_instrumental_video_status("Error de conexión"));
    }
}

#[cfg(test)]
mod dup_tests {
    use super::*;

    #[test]
    fn dup_groups_three_copies() {
        let songs: Vec<PathBuf> = [
            "Tema.mp3",
            "Tema (1).mp3",
            "Tema copia.mp3",
            "Otra cancion.mp3",
        ]
        .iter()
        .map(|n| PathBuf::from("/tmp/teto-test/Music").join(n))
        .collect();
        let groups = find_dup_groups(&songs);
        // un solo grupo con las 3 copias; la canción distinta no entra
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].len(), 3);
        // sin rutas repetidas dentro del grupo ni en dos grupos
        let mut all: Vec<&PathBuf> = groups.iter().flatten().collect();
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
        assert!(!groups[0].iter().any(|p| p.ends_with("Otra cancion.mp3")));
    }

    #[test]
    fn dup_groups_none_when_all_different() {
        let songs: Vec<PathBuf> = ["A.mp3", "B.mp3", "C.mp3"]
            .iter()
            .map(PathBuf::from)
            .collect();
        assert!(find_dup_groups(&songs).is_empty());
    }
}

#[cfg(test)]
mod memory_tests {
    use super::*;

    #[test]
    fn clock_format() {
        assert_eq!(fmt_clock(0.0), "0:00");
        assert_eq!(fmt_clock(83.4), "1:23");
        assert_eq!(fmt_clock(215.0), "3:35");
        assert_eq!(fmt_clock(3725.0), "1:02:05");
        assert_eq!(fmt_clock(-5.0), "0:00");
        assert_eq!(fmt_clock(f32::NAN), "0:00");
    }
}
