#![cfg_attr(
    all(windows, not(test), not(debug_assertions)),
    windows_subsystem = "windows"
)]
use eframe::egui;
use layer::*;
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

#[path = "layer/ui.rs"]
mod aur;
#[path = "layer/catalog.rs"]
mod catalog;
#[path = "layer/engine.rs"]
mod engine;
#[path = "layer/imports.rs"]
mod imports;
#[cfg(target_os = "linux")]
#[path = "layer/linux.rs"]
mod linux;
#[path = "layer/logo.rs"]
mod logo;
#[path = "layer/lyrics.rs"]
mod lyrics;
#[cfg(test)]
#[path = "layer/mixed_tests.rs"]
mod mixed_tests;
#[path = "layer/mixer.rs"]
mod mixer;
#[path = "layer/motion.rs"]
mod motion;
#[path = "layer/playback.rs"]
mod playback;
#[path = "layer/playlist_import.rs"]
mod playlist_import;
#[path = "layer/preload.rs"]
mod preload;
#[path = "layer/queue.rs"]
mod queue;
#[path = "layer/queue_view.rs"]
mod queue_view;
#[path = "layer/themes.rs"]
mod themes;
#[path = "layer/tour.rs"]
mod tour;
#[path = "layer/updater.rs"]
mod updater;
#[path = "layer/video.rs"]
mod video;
#[path = "layer/video_replay.rs"]
mod video_replay;
#[path = "layer/video_source.rs"]
mod video_source;

#[path = "layer/artist_views.rs"]
mod artist_views;
#[path = "layer/artists.rs"]
mod artists;
#[path = "layer/artwork.rs"]
mod artwork;
#[path = "layer/downloads.rs"]
mod downloads;
#[path = "layer/library_views.rs"]
mod library_views;
#[path = "layer/offline_save.rs"]
mod offline_save;
#[path = "layer/online.rs"]
mod online;
#[path = "layer/video_controller.rs"]
mod video_controller;
use artists::*;
use downloads::Downloader;

#[derive(PartialEq, Clone)]
enum View {
    Musica,
    EnLinea,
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
            .insert(egui::TextStyle::Heading, aur::semibold(19.0));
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
    // Fuentes del sistema para japonés, coreano y chino.
    #[cfg(windows)]
    let system_fonts: Vec<PathBuf> = {
        let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()))
            .join("Fonts");
        ["msgothic.ttc", "malgun.ttf", "msyh.ttc"]
            .iter()
            .map(|name| dir.join(name))
            .collect()
    };
    #[cfg(not(windows))]
    let system_fonts = vec![PathBuf::from(
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    )];
    for (index, path) in system_fonts.iter().enumerate() {
        let Ok(font) = fs::read(path) else {
            continue;
        };
        let name = format!("cjk-{index}");
        definitions
            .font_data
            .insert(name.clone(), egui::FontData::from_owned(font));
        for fonts in definitions.families.values_mut() {
            fonts.push(name.clone());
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

// Una respuesta sin coincidencias caduca; un error de transporte no es un resultado.
const ARTIST_MISS_TTL: u64 = 24 * 60 * 60;

fn artist_due(local: &str, cached: bool, missed: Option<u64>, now: u64) -> bool {
    local == "Artista desconocido"
        && !cached
        && !missed.is_some_and(|at| at <= now && now - at < ARTIST_MISS_TTL)
}

fn artist_misses_path() -> PathBuf {
    layer::cache_dir().join("artistas-no-encontrados.json")
}

fn artist_cache_path() -> PathBuf {
    layer::cache_dir().join("artistas.json")
}

fn load_artist_cache() -> HashMap<String, String> {
    fs::read_to_string(artist_cache_path())
        .ok()
        .and_then(|s| serde_json::from_str::<HashMap<String, String>>(&s).ok())
        .map(|mut cache| {
            // Versiones anteriores guardaban aquí los fallos de conexión.
            cache.retain(|_, artist| artist != "Artista desconocido");
            cache
        })
        .unwrap_or_default()
}

fn save_artist_cache(cache: &HashMap<String, String>) -> std::io::Result<()> {
    atomic_write(&artist_cache_path(), &serde_json::to_string_pretty(cache)?)
}

fn searched_artist(path: &Path, cache: &HashMap<String, String>) -> Option<String> {
    cache.get(&path.to_string_lossy().to_string()).cloned()
}

fn parse_synced_lyrics(text: &str) -> Vec<(f32, String)> {
    let mut output = Vec::new();
    let offset = text
        .lines()
        .find_map(|l| {
            l.trim()
                .strip_prefix("[offset:")?
                .strip_suffix(']')?
                .trim()
                .parse::<i32>()
                .ok()
        })
        .unwrap_or(0) as f32
        / 1000.;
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
            if time.is_finite() {
                output.push(((time - offset).max(0.), rest.trim().to_string()));
            }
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

/// La consulta no llegó a responder. No significa que la canción no exista.
#[derive(Debug, PartialEq)]
struct NetworkError;

/// Espera tras un fallo de red antes de volver a intentar.
const NETWORK_RETRY: Duration = Duration::from_secs(30);

fn same_text(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        s.to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
    };
    let (a, b) = (norm(a), norm(b));
    !a.is_empty() && !b.is_empty() && (a.contains(&b) || b.contains(&a))
}

fn artist_from_deezer(path: &Path) -> Result<Option<String>, NetworkError> {
    let title = clean_artist_query(&song_name(path));
    parse_artist_reply(&title, deezer_search(&title))
}

fn parse_artist_reply(
    title: &str,
    reply: Result<Value, NetworkError>,
) -> Result<Option<String>, NetworkError> {
    let json = reply?;
    Ok(json["data"]
        .as_array()
        .ok_or(NetworkError)?
        .get(0)
        .filter(|song| same_text(song["title"].as_str().unwrap_or(""), &title))
        .and_then(|song| song["artist"]["name"].as_str())
        .map(str::to_string))
}

fn human_size(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 1.0 {
        format!("{mb:.1} MB")
    } else {
        format!("{} KB", bytes / 1024)
    }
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
            split_now("- Demo - Hola"),
            ("Demo".to_string(), "Hola".to_string())
        );
        assert_eq!(
            split_now("Demo - Hola"),
            ("Demo".to_string(), "Hola".to_string())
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
    layer::cache_dir().join("covers")
}

fn thumb_path(path: &Path) -> PathBuf {
    covers_dir().join(format!("{}_thumb1080.jpg", path_key(path)))
}

// Las marcas anteriores (_none1080) también incluían fallos de FFmpeg.
fn thumb_none_path(path: &Path) -> PathBuf {
    covers_dir().join(format!("{}_audio_only_v2", path_key(path)))
}

fn artist_pic_path(artist: &str) -> PathBuf {
    let key: String = artist_key(artist).into_iter().collect();
    let key = if key.is_empty() {
        path_key(Path::new(artist))
    } else {
        key
    };
    layer::cache_dir()
        .join("artistas")
        .join(format!("{key}.jpg"))
}

fn artist_legacy_pic_path(artist: &str) -> PathBuf {
    layer::cache_dir()
        .join("artistas")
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
    let Some(out) = tool_command("curl")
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
    let ok = tool_command("curl")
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
// ---------- mpv por socket / named pipe ----------
fn mpv_socket() -> PathBuf {
    #[cfg(windows)]
    {
        #[cfg(test)]
        return PathBuf::from(format!(r"\\.\pipe\layer-test-{}", std::process::id()));
        #[cfg(not(test))]
        return PathBuf::from(r"\\.\pipe\layer-player-mpv");
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join("layer-mpv.sock")
    }
}

fn layer_lock_path() -> PathBuf {
    #[cfg(windows)]
    {
        return std::env::temp_dir().join("layer-player.lock");
    }
    #[cfg(not(windows))]
    {
        mpv_socket().with_file_name("layer-player.lock")
    }
}

fn acquire_instance_lock(path: &Path) -> std::io::Result<Option<fs::File>> {
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    match lock.try_lock() {
        Ok(()) => Ok(Some(lock)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    }
}

// ---------- memoria: volumen, canción y minuto donde ibas ----------
fn state_path() -> PathBuf {
    conf_dir().join("layer-estado.json")
}
fn queue_path() -> PathBuf {
    conf_dir().join("layer-cola-actual.json")
}

fn write_atomic(path: &Path, text: &str) {
    let _ = atomic_write(path, text);
}

fn load_state() -> Value {
    fs::read_to_string(state_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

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
// Los botones principales usan el par de colores elegido en Apariencia.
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
    let press = motion::toggle(
        ui.ctx(),
        resp.id.with("press"),
        resp.is_pointer_button_down_on(),
        0.08,
    );
    // Al pasar de reproducir a pausa, el icono nuevo entra creciendo.
    let swap = motion::since(
        ui.ctx(),
        resp.id.with("icon"),
        (std::mem::discriminant(&icon), active),
        0.28,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let scale = 1.0 + 0.08 * hover_t - 0.12 * press;
    let r = diameter / 2.0 * scale;
    let c = rect.center();
    let painter = ui.painter();
    let mix = |a: egui::Color32, b: egui::Color32, t: f32| a.lerp_to_gamma(b, t);
    let (fill, fg) = if primary {
        (
            mix(accent(), aur::colors().on_accent, hover_t * 0.06),
            aur::colors().on_accent,
        )
    } else if active {
        (
            mix(aur::colors().white, accent(), 0.22 + hover_t * 0.12),
            aur::colors().ink,
        )
    } else {
        (
            mix(aur::colors().white, aur::colors().soft, hover_t),
            aur::colors().ink,
        )
    };
    if swap < 1.0 {
        let ring = accent().gamma_multiply(0.7 * (1.0 - swap));
        painter.circle_stroke(c, r + 9.0 * swap, egui::Stroke::new(2.0_f32, ring));
    }
    painter.circle_filled(c, r, fill);
    if active && !primary {
        painter.circle_stroke(c, r, egui::Stroke::new(1.2_f32, accent()));
    }
    draw_icon(painter, icon, c, r * 0.42 * (0.55 + 0.45 * swap), fg);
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
struct AlbumInfo {
    year: String,
    genre: String,
    nb_tracks: u32,
}

struct AlbumEntry {
    artist: String,
    album: String,
    songs: Vec<PathBuf>,
    id: u64,
}

fn albumes_dir() -> PathBuf {
    layer::cache_dir().join("albumes")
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
    layer::cache_dir().join("albumes_canciones.json")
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
                // El id 0 es "no encontrado", también por falta de red: se vuelve a consultar.
                if id != 0 {
                    out.insert(k, (a.to_string(), id));
                }
            }
        }
    }
    out
}

fn save_song_albums(map: &HashMap<String, (String, u64)>) {
    let obj: serde_json::Map<String, Value> = map
        .iter()
        .filter(|(_, (_, id))| *id != 0)
        .map(|(k, (a, id))| (k.clone(), serde_json::json!([a, id])))
        .collect();
    if let Some(parent) = song_albums_path().parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(song_albums_path(), Value::Object(obj).to_string());
}

fn deezer_json(url: &str) -> Option<Value> {
    let out = tool_command("curl")
        .args(["-fsSL", "--max-time", "8", url])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    serde_json::from_slice(&out.stdout).ok()
}

fn deezer_search(query: &str) -> Result<Value, NetworkError> {
    let url = format!("https://api.deezer.com/search?q={}", url_encode(query));
    // Deezer avisa del límite de consultas con un "error" dentro de una respuesta normal.
    deezer_json(&url)
        .filter(|v| v.get("error").is_none())
        .ok_or(NetworkError)
}

// ¿en qué álbum salió esta canción? (artista + título -> álbum e id de Deezer)
fn lookup_song_album(artist: &str, title: &str) -> Result<Option<(String, u64)>, NetworkError> {
    for q in [
        format!("artist:\"{artist}\" track:\"{title}\""),
        format!("{artist} {title}"),
    ] {
        if let Some(found) = matching_album(&deezer_search(&q)?, artist, title) {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

// El primer resultado puede ser de otra canción: tienen que coincidir artista y título.
fn matching_album(json: &Value, artist: &str, title: &str) -> Option<(String, u64)> {
    json["data"].as_array()?.iter().find_map(|song| {
        if !same_text(song["artist"]["name"].as_str()?, artist)
            || !same_text(song["title"].as_str()?, title)
        {
            return None;
        }
        let album = &song["album"];
        Some((album["title"].as_str()?.to_string(), album["id"].as_u64()?))
    })
}

#[cfg(test)]
mod deezer_tests {
    use super::*;

    #[test]
    fn album_needs_matching_artist_and_title() {
        let json = serde_json::json!({"data": [
            {"title": "Otra", "artist": {"name": "Nadie"}, "album": {"title": "Mal", "id": 1}},
            {"title": "Clair de Lune", "artist": {"name": "Debussy"}, "album": {"title": "Bien", "id": 2}}
        ]});
        assert_eq!(
            matching_album(&json, "Debussy", "Clair de lune"),
            Some(("Bien".to_string(), 2))
        );
        assert_eq!(matching_album(&json, "Queen", "Clair de lune"), None);
        assert!(!same_text("!!!", "???"));
    }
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
        let ok = tool_command("curl")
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
        year: text("year"),
        genre: text("genre"),
        nb_tracks: v.get("nb_tracks").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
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
}

fn needs_instrumental_video_status(status: &str) -> bool {
    let s = status.trim().to_ascii_lowercase();
    s.starts_with("instrumental") || s.starts_with("no disponible")
}

fn video_tools_ready() -> bool {
    ["yt-dlp", "mpv", "ffmpeg"]
        .iter()
        .all(|tool| tool_available(tool))
}

enum VideoEvent {
    Source(String, Result<Option<String>, String>),
    Validated(String, Result<PathBuf, String>),
    Replay(String, Option<u32>),
}

// =====================================================
//  PLAYER
// =====================================================
struct Player {
    #[cfg(target_os = "linux")]
    quit_requested: bool,
    instance_lock: Option<fs::File>,
    restart: Option<Command>,
    aur: aur::State,
    online: online::Online,
    downloader: Downloader,
    view: View,
    before_player: View,
    songs: Vec<PathBuf>,
    filter: String,
    shuffle: bool,
    repeat: bool,
    mixer: mixer::Mixer,
    updater: updater::Updater,
    icon_level: usize,
    tour: Option<usize>,
    volume: f32,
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
    gfilter: String,
    metadata: Arc<Mutex<catalog::Catalog>>,
    metadata_scanning: Arc<AtomicBool>,
    catalog_songs: Arc<Mutex<Option<Vec<PathBuf>>>>,
    playlists: Vec<String>,
    pl_files: HashMap<String, Vec<String>>,
    new_name: Option<String>,
    new_pl_for: Option<PathBuf>,
    new_pl_name: String,
    confirm_pl: bool,
    last_scan: Instant,
    msg: Option<(bool, String)>,
    covers: HashMap<PathBuf, artwork::Cover>,
    frame_covers: Vec<egui::TextureHandle>,
    cover_order: VecDeque<PathBuf>,
    covers_missing: HashSet<PathBuf>,
    thumb_tx: mpsc::Sender<(PathBuf, egui::Context)>,
    thumb_pending: HashSet<PathBuf>,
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
    artist_misses: Arc<Mutex<HashMap<String, u64>>>,
    canonical_artist_cache: Arc<Mutex<HashMap<String, String>>>,
    artist_scanning: Arc<AtomicBool>,
    synced_lyrics: Arc<Mutex<Arc<Vec<(f32, String)>>>>,
    position: Arc<Mutex<f32>>,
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
        let online = online::Online::new();
        let position = Arc::new(Mutex::new(0.0f32));
        let pos_clock = Arc::new(Mutex::new(Instant::now()));
        let playing_flag = Arc::new(AtomicBool::new(false));
        // portadas: un solo hilo con ffmpeg
        let (thumb_tx, thumb_rx) = mpsc::channel::<(PathBuf, egui::Context)>();
        thread::spawn(move || {
            while let Ok((path, ctx)) = thumb_rx.recv() {
                let dest = thumb_path(&path);
                if !dest.exists() {
                    let _ = fs::create_dir_all(covers_dir());
                    let tmp = dest.with_extension(format!("{}.tmp.jpg", std::process::id()));
                    let extraction = tool_command("ffmpeg")
                        .args(["-y", "-loglevel", "error", "-i"])
                        .arg(&path)
                        .args([
                            "-an",
                            "-frames:v",
                            "1",
                            "-vf",
                            "crop=min(iw\\,ih):min(iw\\,ih),scale=min(1080\\,iw):min(1080\\,ih):flags=lanczos",
                            "-threads",
                            "1",
                        ])
                        .arg(&tmp)
                        .output();
                    if extraction.is_ok_and(|o| o.status.success())
                        && tmp.metadata().is_ok_and(|m| m.len() > 0)
                    {
                        let _ = fs::rename(&tmp, &dest);
                    } else {
                        let _ = fs::remove_file(&tmp);
                        if artwork::verified_audio_only(&path) {
                            let _ = fs::write(thumb_none_path(&path), b"");
                        }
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
            #[cfg(target_os = "linux")]
            quit_requested: false,
            instance_lock: None,
            restart: None,
            aur: aur::State::load(),
            online,
            downloader: Downloader::new(),
            view: View::Musica,
            before_player: View::Musica,
            songs,
            filter: String::new(),
            shuffle: st["shuffle"].as_bool().unwrap_or(false),
            repeat: st["repeat"].as_bool().unwrap_or(false),
            mixer: mixer::Mixer::new(st["volume"].as_f64().unwrap_or(0.7).clamp(0., 1.) as f32),
            updater: updater::Updater::default(),
            icon_level: 0,
            tour: None,
            volume: st["volume"]
                .as_f64()
                .map(|v| (v as f32).clamp(0.0, 1.0))
                .unwrap_or(0.7),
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
            msg: None,
            covers: HashMap::new(),
            frame_covers: Vec::new(),
            cover_order: VecDeque::new(),
            covers_missing: HashSet::new(),
            thumb_tx,
            thumb_pending: HashSet::new(),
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
            artist_misses: Arc::new(Mutex::new(
                fs::read(artist_misses_path())
                    .ok()
                    .and_then(|b| serde_json::from_slice(&b).ok())
                    .unwrap_or_default(),
            )),
            canonical_artist_cache: Arc::new(Mutex::new(load_canonical_artist_cache())),
            artist_scanning: Arc::new(AtomicBool::new(false)),
            synced_lyrics: Arc::new(Mutex::new(Arc::new(Vec::new()))),
            position,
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
        me.resume_last();
        me
    }

    // estado que se guarda cada 2 s (solo si cambió)
    fn save_state(&mut self, current: Option<&Path>) {
        if let Some(key) = self
            .mixer
            .current()
            .map(queue::Item::key)
            .or_else(|| current.map(file_name))
        {
            self.saved_current = Some(key);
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

    fn apply_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        self.vol_changed_at = Instant::now();
        self.audio_cmd(vec![
            "set_property".into(),
            "volume".into(),
            (self.volume * 100.0).into(),
        ]);
    }

    fn sync_audio_state(&mut self, current: Option<&Path>) {
        if self.vol_changed_at.elapsed() > Duration::from_secs(2) {
            if let Some(v) = *self.real_volume.lock().unwrap() {
                let v = v.clamp(0.0, 1.0);
                if (v - self.volume).abs() > 0.015 {
                    self.volume = v;
                }
            }
        }
        if self.last_save.elapsed() > Duration::from_secs(2) {
            self.last_save = Instant::now();
            self.save_state(current);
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
                    self.audio_cmd(vec![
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
        } else if let Some(seconds) = self.online.stream.as_ref().and_then(|s| s.track.duration) {
            fmt_clock(seconds as f32)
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
        let grow = motion::toggle(ui.ctx(), resp.id.with("grow"), active, 0.12);
        let h = 4.0 + 2.0 * grow;
        let track = egui::Rect::from_center_size(bar.center(), egui::vec2(bar.width(), h));
        p.rect_filled(track, h / 2.0, aur::colors().border);
        let x = track.left() + track.width() * frac;
        if frac > 0.0 {
            p.rect_filled(
                egui::Rect::from_min_max(track.min, egui::pos2(x, track.bottom())),
                h / 2.0,
                aur::colors().accent_bar(),
            );
        }
        let knob = if len > 0.0 { 4.5 + 2.5 * grow } else { 0.0 };
        if knob > 0.0 {
            p.circle_filled(
                egui::pos2(x, track.center().y),
                knob,
                aur::colors().accent_bar(),
            );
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
                .filter(|path| cached.get(path).is_none())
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
                catalog::scan(&path, &metadata);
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
        let misses = self.artist_misses.clone();
        let metadata = self.metadata.clone();
        let scanning = self.artist_scanning.clone();
        thread::spawn(move || {
            for path in songs {
                let key = path.to_string_lossy().to_string();
                let local = metadata
                    .lock()
                    .unwrap()
                    .get(&path)
                    .map(|tags| tags.0.clone())
                    .unwrap_or_else(|| fallback_tags(&path).0);
                if !artist_due(
                    &local,
                    cache.lock().unwrap().contains_key(&key),
                    misses.lock().unwrap().get(&key).copied(),
                    now_secs(),
                ) {
                    continue;
                }
                let Ok(found) = artist_from_deezer(&path) else {
                    thread::sleep(NETWORK_RETRY);
                    break;
                };
                {
                    let latest = metadata.lock().unwrap();
                    if latest.get(&path).is_some_and(|tags| tags.0 != local) {
                        continue;
                    }
                    match found {
                        Some(found) => {
                            let mut c = cache.lock().unwrap();
                            c.insert(key, found);
                            let snapshot = c.clone();
                            drop(c);
                            drop(latest);
                            if let Err(e) = save_artist_cache(&snapshot) {
                                log_line(&format!("No se pudo guardar la caché de artistas: {e}"));
                            }
                        }
                        None => {
                            let now = now_secs();
                            let mut m = misses.lock().unwrap();
                            m.retain(|_, at| *at <= now && now - *at < ARTIST_MISS_TTL);
                            m.insert(key, now);
                            let snapshot = m.clone();
                            drop(m);
                            drop(latest);
                            if let Ok(json) = serde_json::to_string(&snapshot) {
                                if let Err(e) = atomic_write(&artist_misses_path(), &json) {
                                    log_line(&format!("No se pudo guardar la caché de búsquedas sin resultado: {e}"));
                                }
                            }
                        }
                    }
                }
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
        let remote = self.online.stream.as_ref().map(|s| s.track.clone());
        let duration = *self.length.lock().unwrap() as f64;
        if let Some(t) = remote.as_ref().filter(|_| !offline && !force) {
            if let Some((_, _, found)) = self
                .online
                .lyrics
                .iter()
                .find(|(id, d, _)| id == &t.id && *d == duration.round() as i32)
            {
                let _ = tx.send((generation, found.clone()));
                return;
            }
        }
        thread::spawn(move || {
            let found = if let Some(track) = remote {
                lyrics::load_online(&track, duration, offline, force)
            } else {
                lyrics::load(path.as_deref(), &now, offline, force)
            };
            if tx.send((generation, found)).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    fn open_lyrics(&mut self) {
        if !matches!(self.view, View::Letras | View::Reproductor) {
            self.before_player = self.view.clone();
        }
        self.aur.entered = Instant::now();
        self.view = View::Letras;
    }

    fn open_player(&mut self) {
        if !matches!(self.view, View::Letras | View::Reproductor) {
            self.before_player = self.view.clone();
        }
        self.aur.entered = Instant::now();
        self.view = View::Reproductor;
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

    fn add_to_playlist(&mut self, name: &str, p: &Path) -> bool {
        let mut v = load_playlist(name);
        let f = file_name(p);
        if !v.contains(&f) {
            v.push(f);
            if let Err(error) = save_playlist(name, &v) {
                self.msg = Some((false, format!("No se pudo guardar la lista: {error}")));
                return false;
            }
        }
        true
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
            if let Err(error) = save_playlist(&n, &v) {
                self.msg = Some((false, format!("No se pudo guardar la lista: {error}")));
            }
            self.refresh_playlists();
        }
        if out.new_pl {
            self.new_pl_for = Some(p.to_path_buf());
            self.new_pl_name.clear();
        }
        out.play
    }

    /// Espacio pausa, las flechas adelantan 5 s y Ctrl+F lleva al buscador.
    fn shortcuts(&mut self, ctx: &egui::Context, current: Option<&Path>) {
        if self.tour.is_some() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            if matches!(self.view, View::Letras | View::Reproductor) {
                self.view = View::Musica;
            }
            ctx.memory_mut(|m| {
                m.request_focus(egui::Id::new((SEARCH_ID, self.view == View::EnLinea)))
            });
            return;
        }
        // Mientras se escribe, las teclas son del campo de texto.
        if ctx.wants_keyboard_input() {
            return;
        }
        let (space, left, right) = ctx.input(|i| {
            let plain = i.modifiers.is_none();
            (
                plain && i.key_pressed(egui::Key::Space),
                plain && i.key_pressed(egui::Key::ArrowLeft),
                plain && i.key_pressed(egui::Key::ArrowRight),
            )
        });
        if space {
            self.toggle_playback(current);
        }
        if left != right && self.mixer.active && !self.mixer.loading {
            self.audio_cmd(vec![
                Value::from("seek"),
                Value::from(if right { 5 } else { -5 }),
                Value::from("relative"),
            ]);
        }
    }

    // ---------- artistas y álbumes ----------
}

/// Buscador de la barra superior, para poder enfocarlo con el teclado.
const SEARCH_ID: &str = "layer-search";

impl eframe::App for Player {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_state(None);
        self.mixer.save();
        self.mixer.preload.cancel_active();
        if let Some(mut child) = self.video_download.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.video.stop();
        self.mixer.engine.shutdown();
        // El nuevo proceso ya puede tomar el candado y abrir su propio motor.
        drop(self.instance_lock.take());
        if let Some(mut command) = self.restart.take() {
            if let Err(error) = command.spawn() {
                log_line(&format!("No se pudo iniciar la actualización: {error}"));
            }
        }
    }

    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        // El cierre se procesa antes de escaneos o creación de nuevas texturas.
        if ctx.input(|input| input.viewport().close_requested()) {
            return;
        }
        self.frame_covers.clear();
        self.aur.theme.update(ctx);
        motion::set(ctx, self.aur.theme.motion);
        let level = logo::lit(self.songs.len());
        if self.icon_level != level {
            self.icon_level = level;
            ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(Arc::new(logo::icon(
                level,
            )))));
        }
        // La primera vez el tutorial se abre solo.
        if !self.aur.tutorial_seen && self.tour.is_none() {
            self.start_tour();
        }
        self.poll_online(ctx);
        let in_lyrics = matches!(self.view, View::Letras | View::Reproductor);
        if !in_lyrics
            && (!self.video_key.is_empty() || self.video.running() || self.video_download.is_some())
        {
            self.stop_video();
        }
        let playing = self.playing_flag.load(Ordering::Acquire);
        let animated = in_lyrics && ctx.input(|i| i.viewport().focused.unwrap_or(true));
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
        let now = self
            .online
            .stream
            .as_ref()
            .map(|s| online::track_name(&s.track))
            .unwrap_or_else(|| self.now.lock().unwrap().clone());
        let now_path = self.now_path.lock().unwrap().clone();
        let current: Option<PathBuf> = if self.online.stream.is_some() {
            None
        } else {
            now_path.filter(|p| p.exists()).or_else(|| {
                if now.is_empty() {
                    None
                } else {
                    self.songs
                        .iter()
                        .find(|p| now.contains(&song_name(p)))
                        .cloned()
                }
            })
        };

        self.shortcuts(ctx, current.as_deref());
        self.sync_audio_state(current.as_deref());

        // la letra se busca sola cuando cambia la canción
        if in_lyrics && (!now.is_empty() || current.is_some()) && !self.mixer.loading {
            let key = format!(
                "{}:{}",
                self.aur.offline,
                self.mixer
                    .current()
                    .map(queue::Item::key)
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
                if let Some(s) = self
                    .online
                    .stream
                    .as_ref()
                    .filter(|_| found.status.contains("LRCLIB"))
                {
                    let duration = self.length.lock().unwrap().round() as i32;
                    self.online.lyrics.retain(|(id, _, _)| id != &s.track.id);
                    self.online
                        .lyrics
                        .push_front((s.track.id.clone(), duration, found.clone()));
                    self.online.lyrics.truncate(8);
                }
                self.mixer.manual = found.manual_timed;
                let mut timed = found.timed;
                let mut status = found.status.clone();
                if timed.is_empty()
                    && !self.mixer.manual.is_empty()
                    && self
                        .mixer
                        .current()
                        .is_some_and(|item| self.mixer.offsets.contains_key(&item.key()))
                {
                    timed = self.mixer.manual.clone();
                    status = "Sincronizada · ajuste manual".into();
                }
                *self.synced_lyrics.lock().unwrap() = Arc::new(timed);
                *self.lyrics.lock().unwrap() = found.text;
                *self.lyrics_status.lock().unwrap() = status;
                if in_lyrics {
                    self.ensure_instrumental_video(ctx, current.as_deref(), &found.status);
                }
            }
        }

        self.poll_video_download(ctx);
        self.video.set_paused(!playing);

        self.aur_shell(ctx, current.clone(), now.clone(), playing);
        self.queue_window(ctx);
        self.import_window(ctx);
        if self.aur.auto_update
            && !self.aur.offline
            && !self.updater.auto_started
            && matches!(self.updater.state, updater::UpdateState::Idle)
        {
            self.updater.auto_started = true;
            self.updater.check_now();
        }
        self.updater.poll();
        self.updater_window(ctx);
        self.tour_window(ctx);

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
                    if self.add_to_playlist(&name, &p) {
                        self.refresh_playlists();
                        self.new_pl_for = None;
                    }
                }
            }
            if cancel {
                self.new_pl_for = None;
            }
        }
    }
}

fn completed_lyrics<'a>(entries: impl Iterator<Item = &'a str>) -> HashSet<PathBuf> {
    let mut completed = HashSet::new();
    for entry in entries {
        let Ok(record) = serde_json::from_str::<Value>(entry) else {
            continue;
        };
        let (Some(path), Some(status)) = (record["archivo"].as_str(), record["estado"].as_str())
        else {
            continue;
        };
        let status = status.split(" · ").next().unwrap_or_default();
        if matches!(
            status,
            "Sincronizada" | "Sin sincronización" | "Instrumental" | "No disponible"
        ) {
            completed.insert(PathBuf::from(path));
        } else {
            completed.remove(Path::new(path));
        }
    }
    completed
}

#[test]
fn lyrics_resume_retries_network_errors_and_ignores_partial_lines() {
    let entries = [
        r#"{"archivo":"hecha.mp3","estado":"Sincronizada · LRCLIB · guardada"}"#,
        r#"{"archivo":"reintentar.mp3","estado":"Sin sincronización · LRCLIB"}"#,
        r#"{"archivo":"reintentar.mp3","estado":"Error de conexión"}"#,
        r#"{"archivo":"sin_letra.mp3","estado":"No disponible"}"#,
        r#"{"archivo":"rota.mp3""#,
    ];
    assert_eq!(
        completed_lyrics(entries.into_iter()),
        HashSet::from([PathBuf::from("hecha.mp3"), PathBuf::from("sin_letra.mp3")])
    );
}

fn review_library_lyrics(limit: Option<usize>, resume: bool) -> std::io::Result<()> {
    use std::io::Write;
    let songs = list_songs();
    let report = layer::cache_dir().join("auditoria-letras.jsonl");
    fs::create_dir_all(report.parent().unwrap())?;
    let (completed, needs_newline) = if resume {
        match fs::read(&report) {
            Ok(previous) => (
                completed_lyrics(String::from_utf8_lossy(&previous).lines()),
                previous.last().is_some_and(|byte| *byte != b'\n'),
            ),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (HashSet::new(), false),
            Err(error) => return Err(error),
        }
    } else {
        (HashSet::new(), false)
    };
    let mut verified = songs
        .iter()
        .filter(|path| completed.contains(*path))
        .count();
    if resume {
        println!(
            "{verified}/{} · Resultados del registro previo",
            songs.len()
        );
    }
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(report)?;
    if needs_newline {
        // Separa el próximo registro de una escritura anterior interrumpida.
        writeln!(file)?;
    }
    let mut failures = 0;
    for (index, path) in songs
        .iter()
        .filter(|path| !completed.contains(*path))
        .take(limit.unwrap_or(usize::MAX))
        .enumerate()
    {
        let found = lyrics::load(Some(path), "", false, false);
        let entry = serde_json::json!({"archivo":path,"estado":found.status,"revisado":now_secs()});
        writeln!(file, "{entry}")?;
        file.flush()?;
        if found.status == "Error de conexión" {
            failures += 1;
        } else {
            failures = 0;
            verified += 1;
        }
        let progress = if resume { verified } else { index + 1 };
        println!("{progress}/{} · {}", songs.len(), found.status);
        if failures >= 3 {
            return Err(std::io::Error::other(
                "Se detuvo tras tres errores de conexión; vuelve a ejecutarlo para reanudar.",
            ));
        }
    }
    Ok(())
}

/// En Windows no hay consola: el diagnóstico queda en `layer-log.txt`.
fn log_line(message: &str) {
    eprintln!("{message}");
    #[cfg(windows)]
    {
        use std::io::Write;
        let beside = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("layer-log.txt")));
        for path in beside.into_iter().chain([conf_dir().join("layer-log.txt")]) {
            if let Some(dir) = path.parent() {
                let _ = fs::create_dir_all(dir);
            }
            let file = fs::OpenOptions::new().create(true).append(true).open(path);
            if let Ok(mut file) = file {
                if writeln!(file, "{message}").is_ok() {
                    break;
                }
            }
        }
    }
}

fn main() -> eframe::Result<()> {
    layer::ensure_portable_bin_on_path();
    #[cfg(windows)]
    std::panic::set_hook(Box::new(|info| log_line(&format!("Fallo: {info}"))));
    log_line(concat!("Layer ", env!("CARGO_PKG_VERSION"), " iniciando"));
    let result = run();
    if let Err(error) = &result {
        log_line(&format!("No se pudo abrir la ventana: {error}"));
    }
    result
}

/// DirectX en Windows: funciona también sin OpenGL, por ejemplo en máquinas virtuales.
fn renderer() -> eframe::Renderer {
    #[cfg(windows)]
    {
        eframe::Renderer::Wgpu
    }
    #[cfg(not(windows))]
    {
        eframe::Renderer::Glow
    }
}

fn run() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    #[cfg(target_os = "linux")]
    if args.iter().any(|a| a == "--quit") {
        if let Err(error) = linux::request("Quit") {
            log_line(&format!("No se pudo cerrar Layer: {error}"));
            std::process::exit(1);
        }
        return Ok(());
    }
    if let Some(index) = args.iter().position(|a| a == "--revisar-letras") {
        std::env::set_var("LAYER_BATCH_LETRAS", "1");
        let limit = args.get(index + 1).and_then(|s| s.parse::<usize>().ok());
        let resume = args.iter().any(|arg| arg == "--pendientes");
        if let Err(e) = review_library_lyrics(limit, resume) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if std::env::args().any(|a| a == "--descargas") {
        let options = eframe::NativeOptions {
            // En Wayland el último SwapBuffers con VSync puede esperar un
            // frame callback que ya no llegará tras cerrar la superficie.
            // La interfaz programa sus repintados; no necesita bloquear EGL.
            renderer: renderer(),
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
    // No abrir otro motor ni escribir sobre la cola de una sesión existente.
    let lock = match acquire_instance_lock(&layer_lock_path()) {
        Ok(lock) => lock,
        Err(error) => {
            log_line(&format!("No se pudo abrir el candado de Layer: {error}"));
            return Ok(());
        }
    };
    if lock.is_none() {
        log_line("Layer ya está abierto.");
        #[cfg(target_os = "linux")]
        if let Err(error) = linux::request("Raise") {
            log_line(&format!("No se pudo recuperar la ventana: {error}"));
        }
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
            let _ = Command::new("hyprctl")
                .args(["dispatch", "hl.dsp.focus({window=\"class:^(layer)$\"})"])
                .status();
        }
        return Ok(());
    }
    let options = eframe::NativeOptions {
        renderer: renderer(),
        vsync: false,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240.0, 820.0])
            .with_min_inner_size([760.0, 600.0])
            .with_title("Layer")
            .with_icon(logo::icon(logo::lit(0)))
            .with_app_id("layer"),
        ..Default::default()
    };
    let create = move |cc: &eframe::CreationContext<'_>| {
        let mut player = Player::new();
        player.instance_lock = lock;
        if !player.aur.offline
            && !player.aur.searched_online
            && player.songs.is_empty()
            && player.mixer.queue.tracks.is_empty()
            && std::env::var_os("LAYER_VIEW").is_none()
        {
            player.view = View::EnLinea;
        }
        match std::env::var("LAYER_VIEW").ok().as_deref() {
            Some("en-linea") if !player.aur.offline => player.view = View::EnLinea,
            Some(v) if v.starts_with("en-linea:") && !player.aur.offline => {
                player.filter = v["en-linea:".len()..].to_string();
                player.online_search(&cc.egui_ctx);
            }
            Some("biblioteca") => player.view = View::Biblioteca,
            Some("cola") => {
                player.view = View::Biblioteca;
                player.mixer.open = true;
            }
            Some("importar") => {
                player.view = View::Biblioteca;
                player.mixer.imports.open = true;
            }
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
        if std::env::var("LAYER_VIEW").ok().as_deref() == Some("letras") {
            player.open_lyrics();
        }
        player
    };
    #[cfg(target_os = "linux")]
    return linux::run(options, create);
    #[cfg(not(target_os = "linux"))]
    eframe::run_native(
        "layer",
        options,
        Box::new(move |cc| {
            theme(&cc.egui_ctx);
            configure_fonts(&cc.egui_ctx);
            Ok(Box::new(create(cc)))
        }),
    )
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

#[cfg(test)]
mod artist_retry_tests {
    use super::*;
    #[test]
    #[ignore = "Ejecutar solo con curl simulado en perfil aislado"]
    fn simulated_curl() {
        let mock = PathBuf::from(std::env::var_os("ARTIST_MOCK_BIN").expect("fixture"));
        assert_eq!(
            std::env::split_paths(&std::env::var_os("PATH").unwrap()).next(),
            Some(mock)
        );
        let expected = match std::env::var("ARTIST_CASE").unwrap().as_str() {
            "offline" | "timeout" => Err(NetworkError),
            "missing" => Ok(None),
            "success" => Ok(Some("Cali".to_string())),
            _ => panic!("fixture desconocido"),
        };
        assert_eq!(artist_from_deezer(Path::new("Tono propio.mp3")), expected);
    }
    #[test]
    fn transport_misses_and_tags() {
        let title = "Tono propio";
        for response in [
            Err(NetworkError),
            Ok(serde_json::json!({"error":"timeout"})),
        ] {
            assert_eq!(parse_artist_reply(title, response), Err(NetworkError));
        }
        assert_eq!(
            parse_artist_reply(title, Ok(serde_json::json!({"data":[]}))),
            Ok(None)
        );
        let miss = Some(100);
        assert!(!artist_due(
            "Artista desconocido",
            false,
            miss,
            100 + ARTIST_MISS_TTL - 1
        ));
        assert!(artist_due(
            "Artista desconocido",
            false,
            miss,
            100 + ARTIST_MISS_TTL
        ));
        assert!(artist_due("Artista desconocido", false, None, 130));
        assert!(!artist_due("Etiqueta manual", false, None, 130));
        assert!(!artist_due("Artista desconocido", true, None, 130));
        assert_eq!(
            parse_artist_reply(
                title,
                Ok(serde_json::json!({"data":[{"title":title,"artist":{"name":"Cali"}}]}))
            ),
            Ok(Some("Cali".into()))
        );
    }
}

#[cfg(test)]
mod artist_disk_tests {
    use super::*;
    #[test]
    #[ignore = "Requiere perfil sintético y simuladores de curl y ffprobe"]
    fn isolated_scan() {
        let root = PathBuf::from(std::env::var_os("ARTIST_LAB").unwrap());
        assert_eq!(home(), root.join("home"));
        assert_eq!(music_dir(), root.join("music"));
        assert_eq!(
            std::env::split_paths(&std::env::var_os("PATH").unwrap()).next(),
            Some(root.join("bin"))
        );
        let path = music_dir().join("Tono propio.mp3");
        let key = path.to_string_lossy();
        let phase = std::env::var("ARTIST_CASE").unwrap();
        let p = Player::new();
        assert_eq!(p.songs, vec![path.clone()]);
        assert_eq!(
            p.artist_cache.lock().unwrap().get("viejo").unwrap(),
            "Conservado"
        );
        assert!(!p.artist_cache.lock().unwrap().contains_key("marcador"));
        if phase == "denied" {
            let before = fs::read(artist_cache_path()).unwrap();
            let mut changed = load_artist_cache();
            changed.insert("nuevo".into(), "Cali".into());
            assert_eq!(
                save_artist_cache(&changed).unwrap_err().kind(),
                std::io::ErrorKind::PermissionDenied
            );
            assert_eq!(fs::read(artist_cache_path()).unwrap(), before);
            return;
        }
        p.ensure_artist_scan();
        let deadline = Instant::now() + Duration::from_secs(8);
        if phase.starts_with("race") {
            while !root.join("consulta").exists() {
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(10));
            }
            catalog::scan(&path, &p.metadata);
            assert_eq!(p.metadata.lock().unwrap().get(&path).unwrap().0, "Manual");
            fs::write(root.join("continuar"), b"ok").unwrap();
        }
        while p.artist_scanning.load(Ordering::Acquire) {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(10));
        }
        let hits = load_artist_cache();
        if phase.starts_with("race") {
            assert!(
                !hits.contains_key(key.as_ref()),
                "respuesta obsoleta persistida"
            );
            assert!(!p.artist_misses.lock().unwrap().contains_key(key.as_ref()));
        } else if phase == "missing" || phase == "restart" {
            assert!(p.artist_misses.lock().unwrap().contains_key(key.as_ref()));
            assert_eq!(
                fs::read_to_string(root.join("calls"))
                    .unwrap()
                    .lines()
                    .count(),
                1
            );
        } else if phase == "success" || phase == "cached" {
            assert_eq!(hits.get(key.as_ref()).unwrap(), "Cali");
            assert_eq!(
                fs::read_to_string(root.join("calls"))
                    .unwrap()
                    .lines()
                    .count(),
                2
            );
        }
    }
}
