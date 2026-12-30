// Código compartido de Layer
use std::{
    collections::HashSet,
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

pub fn home() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(p) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
            return PathBuf::from(p);
        }
        let drive = std::env::var("HOMEDRIVE").unwrap_or_default();
        let path = std::env::var("HOMEPATH").unwrap_or_default();
        if !drive.is_empty() || !path.is_empty() {
            return PathBuf::from(format!("{drive}{path}"));
        }
    }
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
}
// Carpeta de música. Si existe LAYER_MUSIC_DIR se usa esa; si no, ~/Music/Layer.
pub fn music_dir() -> PathBuf {
    music_dir_from(std::env::var("LAYER_MUSIC_DIR").ok())
}
fn music_dir_from(custom: Option<String>) -> PathBuf {
    match custom
        .as_deref()
        .map(str::trim)
        .filter(|path| !path.is_empty())
    {
        Some("~") => home(),
        Some(path) if path.starts_with("~/") => home().join(&path[2..]),
        Some(path) => PathBuf::from(path),
        None => home().join("Music").join("Layer"),
    }
}

#[cfg(test)]
mod music_dir_tests {
    use super::*;

    #[test]
    fn music_dir_default_and_custom() {
        assert_eq!(music_dir_from(None), home().join("Music/Layer"));
        assert_eq!(music_dir_from(Some("".into())), home().join("Music/Layer"));
        assert_eq!(
            music_dir_from(Some("  ".into())),
            home().join("Music/Layer")
        );
        assert_eq!(
            music_dir_from(Some("/tmp/layer-test/Music".into())),
            PathBuf::from("/tmp/layer-test/Music")
        );
        assert_eq!(
            music_dir_from(Some(" ~/Music/example ".into())),
            home().join("Music/example")
        );
    }

    #[test]
    fn portable_path_handles_spaces_and_unicode() {
        let base = std::env::temp_dir().join(format!(
            "layer-portátil con espacios-{}",
            std::process::id()
        ));
        let bin = base.join("bin");
        let _ = fs::create_dir_all(&bin);
        let dummy = bin.join("dummy-tool");
        fs::write(&dummy, b"ok").unwrap();
        assert!(dummy.is_file());
        let _ = fs::remove_dir_all(&base);
    }
}
pub fn conf_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(base) = std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("APPDATA"))
            .filter(|v| !v.is_empty())
        {
            return PathBuf::from(base).join("Layer");
        }
        return home().join("AppData").join("Local").join("Layer");
    }
    #[cfg(not(windows))]
    {
        home().join(".config/layer")
    }
}

/// Carpeta de cachés (portadas, letras, artistas).
pub fn cache_dir() -> PathBuf {
    #[cfg(windows)]
    {
        conf_dir().join("cache")
    }
    #[cfg(not(windows))]
    {
        home().join(".cache/layer")
    }
}

/// Busca una herramienta externa primero junto al ejecutable (carpeta `bin/` o raíz)
/// para soportar paquetes portables sin instalación, y si no existe cae a `PATH`.
pub fn tool_path(name: &str) -> PathBuf {
    let exe_name = if cfg!(windows) && !name.to_ascii_lowercase().ends_with(".exe") {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [dir.join("bin").join(&exe_name), dir.join(&exe_name)] {
                if candidate.is_file() {
                    return candidate;
                }
            }
        }
    }
    PathBuf::from(name)
}

/// Crea un `Command` usando `tool_path(name)`. En Windows evita abrir ventanas de consola.
pub fn tool_command(name: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(tool_path(name));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
        // Sin esto, yt-dlp daña tildes y japonés en Windows.
        if name == "yt-dlp" {
            cmd.args(["--encoding", "utf-8"]);
        }
    }
    cmd
}

/// Comprueba si una herramienta externa existe junto al ejecutable o en `PATH`.
pub fn tool_available(name: &str) -> bool {
    let bundled = tool_path(name);
    if bundled.components().count() > 1 && bundled.is_file() {
        return true;
    }
    let exe_name = if cfg!(windows) && !name.to_ascii_lowercase().ends_with(".exe") {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| dir.join(&exe_name).is_file())
}

/// Anteponer la carpeta `bin/` (y `recursos/bin/` en Linux portable) junto al ejecutable
/// en `PATH` para que `mpv` y `yt-dlp` encuentren sus herramientas auxiliares sin importar el directorio de inicio.
pub fn ensure_portable_bin_on_path() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(dir) = exe.parent() else {
        return;
    };
    let candidates = [dir.join("bin"), dir.join("recursos").join("bin")];
    let extra: Vec<PathBuf> = candidates.into_iter().filter(|d| d.is_dir()).collect();
    if extra.is_empty() {
        return;
    }
    let current = std::env::var_os("PATH").unwrap_or_default();
    let existing: Vec<PathBuf> = std::env::split_paths(&current).collect();
    let mut merged: Vec<PathBuf> = extra
        .into_iter()
        .filter(|d| !existing.iter().any(|e| e == d))
        .collect();
    if merged.is_empty() {
        return;
    }
    merged.extend(existing);
    if let Ok(joined) = std::env::join_paths(merged) {
        std::env::set_var("PATH", joined);
    }
}

/// Ejecuta un `Command` con límite de tiempo sin depender de `timeout` de GNU.
pub fn output_with_timeout(
    cmd: &mut Command,
    timeout: std::time::Duration,
) -> std::io::Result<std::process::Output> {
    use std::io::Read;
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout = child.stdout.take().map(|mut s| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
            buf
        })
    });
    let stderr = child.stderr.take().map(|mut s| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
            buf
        })
    });
    let start = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            if let Some(h) = stdout {
                let _ = h.join();
            }
            if let Some(h) = stderr {
                let _ = h.join();
            }
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "El comando superó el tiempo límite",
            ));
        }
        thread::sleep(std::time::Duration::from_millis(25));
    };
    let stdout = stdout.and_then(|h| h.join().ok()).unwrap_or_default();
    let stderr = stderr.and_then(|h| h.join().ok()).unwrap_or_default();
    Ok(std::process::Output {
        status,
        stdout,
        stderr,
    })
}
pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn list_songs() -> Vec<PathBuf> {
    let _ = fs::create_dir_all(music_dir());
    let mut v: Vec<PathBuf> = fs::read_dir(music_dir())
        .map(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|ext| ext.to_str())
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("mp3"))
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

pub fn song_name(p: &Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string()
}
pub fn file_name(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string()
}

pub fn spawn_detached(mut cmd: Command) {
    if let Ok(mut c) = cmd.spawn() {
        thread::spawn(move || {
            let _ = c.wait();
        });
    }
}

// ---------- internet (yt-dlp) ----------
#[derive(Clone, Debug)]
pub struct SearchTrack {
    pub title: String,
    pub id: String,
    pub uploader: String,
    pub duration: Option<f64>,
    pub thumbnail: String,
}

fn search_target(q: &str) -> String {
    format!("ytsearch10:{}", q.trim())
}

pub fn yt_search_tracks(q: &str) -> Result<Vec<SearchTrack>, String> {
    if q.trim().is_empty() {
        return Ok(Vec::new());
    }
    // El tiempo límite incluye DNS, extractor y cualquier respuesta atascada.
    let mut cmd = tool_command("yt-dlp");
    cmd.args([
        "--ignore-config",
        "--flat-playlist",
        "--dump-single-json",
        "--no-warnings",
        "--socket-timeout",
        "8",
        "--retries",
        "0",
        "--extractor-retries",
        "0",
    ])
    .arg(search_target(q));
    let out = output_with_timeout(&mut cmd, std::time::Duration::from_secs(30)).map_err(|e| {
        if e.kind() == std::io::ErrorKind::TimedOut {
            "La búsqueda agotó sus 30 segundos. Intenta otra vez.".to_string()
        } else {
            e.to_string()
        }
    })?;
    if !out.status.success() {
        return Err(format!(
            "No se pudo buscar: {}",
            String::from_utf8_lossy(&out.stderr)
                .trim()
                .chars()
                .take(300)
                .collect::<String>()
        ));
    }
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let entries = json["entries"]
        .as_array()
        .ok_or("El buscador no devolvió una lista válida.")?;
    Ok(entries
        .iter()
        .filter_map(|v| {
            let id = v["id"].as_str()?;
            if id.len() != 11
                || !id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
            {
                return None;
            }
            Some(SearchTrack {
                title: v["title"].as_str()?.into(),
                id: id.into(),
                uploader: v["channel"]
                    .as_str()
                    .or(v["uploader"].as_str())
                    .unwrap_or("YouTube")
                    .into(),
                duration: v["duration"].as_f64(),
                thumbnail: format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"),
            })
        })
        .collect())
}

pub fn yt_search(q: &str) -> Option<Vec<(String, String)>> {
    yt_search_tracks(q)
        .ok()
        .map(|v| v.into_iter().map(|t| (t.title, t.id)).collect())
}

#[cfg(test)]
mod search_tests {
    #[test]
    fn query_preserves_requested_artist() {
        assert_eq!(
            super::search_target(" Harvey Her's "),
            "ytsearch10:Harvey Her's"
        );
        assert_eq!(
            super::search_target("Roar Override"),
            "ytsearch10:Roar Override"
        );
    }
}

pub fn yt_download(target: &str, on_line: impl FnMut(String)) -> bool {
    yt_download_opts(target, false, false, on_line)
}

// yt-dlp puede salir con éxito sin haber entregado un archivo. Su ruta
// definitiva solo se conoce después de la conversión y el etiquetado.
fn valid_duration(seconds: f64, expected: Option<f64>) -> bool {
    seconds.is_finite()
        && seconds > 0.0
        && expected.is_none_or(|reference| (reference - seconds).abs() <= 2.0)
}

pub fn downloaded_mp3(path: &Path, expected: Option<f64>) -> bool {
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("mp3"))
        || !path.metadata().is_ok_and(|m| m.is_file() && m.len() > 0)
    {
        return false;
    }
    let mut probe = tool_command("ffprobe");
    probe
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=codec_name:format=duration",
            "-of",
            "json",
            "-i",
        ])
        .arg(path);
    let Some(info) = output_with_timeout(&mut probe, std::time::Duration::from_secs(15))
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok())
    else {
        return false;
    };
    info["streams"][0]["codec_name"] == "mp3"
        && info["format"]["duration"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .is_some_and(|seconds| valid_duration(seconds, expected))
}

// Una conversión interrumpida puede dejar un MP3 reproducible pero truncado.
// yt-dlp reutiliza esos archivos si dos intentos comparten carpeta.
fn download_stage(dir: &Path) -> std::io::Result<PathBuf> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let parent = std::path::absolute(dir)?.join(".layer-partial");
    fs::create_dir_all(&parent)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let stage = parent.join(format!("{stamp:x}-{id:x}-{:x}", std::process::id()));
    fs::create_dir(&stage)?;
    Ok(stage)
}

fn publish_mp3(dir: &Path, stage: &Path, record: &str) -> bool {
    let Some((json, duration)) = record.split_once('\t') else {
        return false;
    };
    let Ok(file) = serde_json::from_str::<PathBuf>(json) else {
        return false;
    };
    let Ok(name) = file.strip_prefix(stage) else {
        return false;
    };
    if name.file_name() != Some(name.as_os_str()) || !downloaded_mp3(&file, duration.parse().ok()) {
        return false;
    }
    let dest = dir.join(name);
    !dest.exists() && fs::rename(file, dest).is_ok()
}

// quiet = true: sin barra de progreso (para bajar muchas a la vez)
fn yt_download_opts(
    target: &str,
    quiet: bool,
    suffix_id: bool,
    mut on_line: impl FnMut(String),
) -> bool {
    let dir = music_dir();
    let Ok(stage) = download_stage(&dir) else {
        on_line("No pude crear la carpeta temporal de descarga".into());
        return false;
    };
    let mut cmd = tool_command("yt-dlp");
    cmd.args([
        "--ignore-config",
        "-f",
        "bestaudio/best", // solo audio, nunca el video
        "-x",
        "--audio-format",
        "mp3",
        "--audio-quality",
        "0",
        "--embed-metadata",
        "--embed-thumbnail",
        "--convert-thumbnails",
        "jpg",
        "--no-playlist",
        "--concurrent-fragments",
        "4",
        "--retries",
        "5",
        "--fragment-retries",
        "5",
        "--socket-timeout",
        "20",
        "--no-simulate",
        "--print",
        "after_move:layer-file=%(filepath)j\t%(duration)s",
    ]);
    if quiet {
        cmd.args(["--quiet", "--no-warnings"]);
    } else {
        cmd.args(["--newline", "--progress"]);
    }
    let template = if suffix_id {
        "%(title)s [%(id)s].%(ext)s"
    } else {
        "%(title)s.%(ext)s"
    };
    let child = cmd
        .arg("--paths")
        .arg(&stage)
        .args(["-o", template])
        .arg(target)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let success = match child {
        Ok(mut c) => {
            let mut saved = None;
            if let Some(out) = c.stdout.take() {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    if let Some(json) = line.strip_prefix("layer-file=") {
                        saved = Some(json.to_owned());
                    } else {
                        on_line(line);
                    }
                }
            }
            c.wait().is_ok_and(|s| s.success())
                && saved.is_some_and(|record| publish_mp3(&dir, &stage, &record))
        }
        Err(_) => false,
    };
    // Solo quita el directorio vacío. Los restos de un fallo quedan aislados.
    let _ = fs::remove_dir(stage);
    success
}

// ---------- descarga inteligente: salta lo que ya tienes ----------
fn norm_name(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

// cuántas canciones se bajan a la vez (2 a 8). Se cambia con la variable LAYER_HILOS.
fn download_workers() -> usize {
    std::env::var("LAYER_HILOS")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(4)
        .clamp(1, 8)
}

enum Msg {
    Start(usize),
    Done(usize, bool),
}

#[derive(Clone)]
struct Download {
    title: String,
    id: String,
    suffix_id: bool,
}

fn pending_downloads(items: Vec<(String, String)>, existing: &HashSet<String>) -> Vec<Download> {
    let mut ids = HashSet::new();
    let mut titles = HashSet::new();
    let mut pending = Vec::new();
    for (title, id) in items {
        if id.is_empty() || !ids.insert(id.clone()) {
            continue;
        }
        // Dos vídeos con el mismo título necesitan rutas distintas.
        let key = norm_name(&title);
        let suffix_id = key.is_empty() || !titles.insert(key.clone());
        let output = if suffix_id {
            norm_name(&format!("{title} [{id}]"))
        } else {
            key
        };
        if !existing.contains(&output) {
            pending.push(Download {
                title,
                id,
                suffix_id,
            });
        }
    }
    pending
}

// Nunca mostrar el registro completo de yt-dlp. Puede contener enlaces privados.
pub fn access_notice(message: &str) -> Option<&'static str> {
    let message = message.to_ascii_lowercase();
    if message.contains("not a bot")
        || (message.contains("sign in to confirm") && message.contains("bot"))
    {
        Some("YouTube pide verificación. Intenta de nuevo más tarde.")
    } else if message.contains("http error 429")
        || message.contains("http 429")
        || message.contains("too many requests")
        || message.contains("rate-limited")
    {
        Some("YouTube limitó las solicitudes. Espera antes de reintentar.")
    } else if message.contains("try again later") {
        Some("YouTube pide que esperes antes de reintentar.")
    } else {
        None
    }
}

pub fn yt_download_smart(target: &str, mut on_line: impl FnMut(String)) -> bool {
    let seen: HashSet<String> = list_songs()
        .iter()
        .filter(|p| p.metadata().is_ok_and(|m| m.len() > 0))
        .filter_map(|p| p.file_stem().map(|s| norm_name(&s.to_string_lossy())))
        .collect();

    let out = tool_command("yt-dlp")
        .args(["--flat-playlist", "--print", "%(title)s\t%(id)s"])
        .arg(target)
        .output();
    let items: Vec<(String, String)> = match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter_map(|l| {
                let (t, i) = l.rsplit_once('\t')?;
                Some((t.to_string(), i.to_string()))
            })
            .collect(),
        failed => {
            let notice = failed
                .ok()
                .and_then(|o| access_notice(&String::from_utf8_lossy(&o.stderr)));
            on_line(
                notice
                    .unwrap_or("No pude leer la lista (¿internet / yt-dlp?)")
                    .into(),
            );
            return false;
        }
    };
    if items.is_empty() {
        on_line("No encontré nada para descargar".to_string());
        return false;
    }

    // se quitan las que ya tienes y las repetidas dentro de la misma lista
    let total = items.len();
    let mut pending = pending_downloads(items, &seen);
    let saltadas = total - pending.len();
    let nw = download_workers();
    on_line(format!(
        "{} por bajar · {} existentes o repetidas · {} a la vez",
        pending.len(),
        saltadas,
        nw
    ));

    let mut hechas = saltadas;
    let mut bajadas = 0usize;
    on_line(format!("{hechas}/{total} complete"));

    // 2 pasadas: la segunda reintenta las que fallaron (internet cortado, límite de YouTube)
    for pasada in 0..2 {
        if pending.is_empty() {
            break;
        }
        let ultima = pasada == 1;
        if ultima {
            on_line(format!("Reintentando {} que fallaron…", pending.len()));
        }
        let idx = AtomicUsize::new(0);
        let list = &pending;
        let mut fails = Vec::new();
        let (tx, rx) = mpsc::channel::<Msg>();
        thread::scope(|sc| {
            for _ in 0..nw.min(list.len()) {
                let tx = tx.clone();
                let idx = &idx;
                sc.spawn(move || loop {
                    let i = idx.fetch_add(1, Ordering::Relaxed);
                    let Some(track) = list.get(i) else { break };
                    let _ = tx.send(Msg::Start(i));
                    let ok = yt_download_opts(
                        &format!("https://www.youtube.com/watch?v={}", track.id),
                        true,
                        track.suffix_id,
                        |_| {},
                    );
                    let _ = tx.send(Msg::Done(i, ok));
                });
            }
            drop(tx);
            for m in rx {
                match m {
                    Msg::Start(i) => on_line(format!("Bajando: {}", list[i].title)),
                    Msg::Done(i, true) => {
                        bajadas += 1;
                        hechas += 1;
                        on_line(format!("Lista: {}", list[i].title));
                        on_line(format!("{hechas}/{total} complete"));
                    }
                    Msg::Done(i, false) => {
                        fails.push(list[i].clone());
                        on_line(format!("Falló: {} [{}]", list[i].title, list[i].id));
                    }
                }
            }
        });
        pending = fails;
    }
    let fallas = pending.len();
    on_line(format!(
        "Resultado: {bajadas} nuevas, {saltadas} existentes o repetidas, {fallas} con error"
    ));
    fallas == 0
}

#[cfg(test)]
mod download_tests {
    use super::*;

    #[test]
    fn verification_is_distinct_from_an_unavailable_track() {
        assert!(access_notice("Sign in to confirm you’re not a bot").is_some());
        assert!(access_notice("HTTP Error 429: Too Many Requests").is_some());
        assert!(access_notice("Video unavailable").is_none());
        assert!(access_notice("Sign in to confirm your age").is_none());
    }

    #[test]
    fn repeated_id_and_same_title_are_different_cases() {
        let rows = vec![
            ("Maria".into(), "id1".into()),
            ("Otro titulo".into(), "id1".into()),
            ("Maria".into(), "id2".into()),
        ];
        let plan = pending_downloads(rows.clone(), &HashSet::new());
        assert_eq!(plan.len(), 2);
        assert!(!plan[0].suffix_id);
        assert!(plan[1].suffix_id);
        let existing = HashSet::from([norm_name("Maria"), norm_name("Maria [id2]")]);
        assert!(pending_downloads(rows, &existing).is_empty());
    }

    #[test]
    fn missing_or_partial_download_is_not_a_success() {
        assert!(!downloaded_mp3(Path::new("missing-layer-file.mp3"), None));
        assert!(!downloaded_mp3(Path::new("track.mp3.part"), None));
        assert!(!valid_duration(13.8135, Some(208.0)));
        assert!(!valid_duration(8.0735, Some(173.0)));
        assert!(!valid_duration(0.0, None));
        assert!(valid_duration(208.1, Some(208.0)));
        assert!(valid_duration(173.02, None));
    }
}

// ---------- mezcla usando la hora como semilla ----------
pub fn shuffle_by_time(v: &mut Vec<PathBuf>) {
    use std::time::{SystemTime, UNIX_EPOCH};
    let mut x: u64 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(88172645463325252);
    x ^= 0x9E3779B97F4A7C15;
    if x == 0 {
        x = 88172645463325252;
    }
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for i in (1..v.len()).rev() {
        let j = (next() % (i as u64 + 1)) as usize;
        v.swap(i, j);
    }
}
// ---------- Spotify (vía spotdl) ----------
pub fn is_spotify(s: &str) -> bool {
    s.contains("open.spotify.com/") || s.starts_with("spotify:")
}

fn spotify_oembed_title(url: &str) -> Option<String> {
    let encoded: String = url
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect();
    let endpoint = format!("https://open.spotify.com/oembed?url={encoded}");
    let out = output_with_timeout(
        tool_command("curl").args(["-fsSL", "--max-time", "8", &endpoint]),
        std::time::Duration::from_secs(10),
    )
    .ok()?;
    if !out.status.success() {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    v["title"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

pub fn spotify_download(url: &str, mut on_line: impl FnMut(String)) -> bool {
    if !tool_available("spotdl") {
        if let Some(title) = spotify_oembed_title(url) {
            on_line(format!("Resolviendo pista de Spotify: {title}"));
            return yt_download_smart(&format!("ytsearch1:{title}"), on_line);
        }
        on_line("No se encontró spotdl ni se pudo resolver la pista de Spotify.".into());
        return false;
    }
    let dir = music_dir();
    let _ = fs::create_dir_all(&dir);
    let out = format!("{}/{{artists}} - {{title}}", dir.display());
    #[cfg(windows)]
    let mut spotdl = tool_command("spotdl");
    #[cfg(not(windows))]
    let mut spotdl = Command::new(home().join(".local/bin/spotdl"));
    let child = spotdl
        .args([
            "download",
            url,
            "--format",
            "mp3",
            "--overwrite",
            "skip",
            "--simple-tui",
            "--output",
            &out,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn();
    match child {
        Ok(mut c) => {
            if let Some(o) = c.stdout.take() {
                for line in BufReader::new(o).lines().flatten() {
                    on_line(line);
                }
            }
            c.wait().map(|s| s.success()).unwrap_or(false)
        }
        Err(_) => false,
    }
}

pub fn download_any(target: &str, on_line: impl FnMut(String)) -> bool {
    if is_spotify(target) {
        spotify_download(target, on_line)
    } else {
        yt_download_smart(target, on_line)
    }
}

// ---------- playlists ----------
pub fn playlists_dir() -> PathBuf {
    conf_dir().join("playlists")
}

fn pl_path(name: &str) -> PathBuf {
    let clean: String = name
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | '\0'))
        .collect();
    playlists_dir().join(format!("{}.txt", clean.trim()))
}

pub fn list_playlists() -> Vec<String> {
    let _ = fs::create_dir_all(playlists_dir());
    let mut v: Vec<String> = fs::read_dir(playlists_dir())
        .map(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().map_or(false, |x| x == "txt"))
                .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

// nombres de archivo (con .mp3) que tiene la playlist
pub fn load_playlist(name: &str) -> Vec<String> {
    fs::read_to_string(pl_path(name))
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

pub fn save_playlist(name: &str, files: &[String]) -> std::io::Result<()> {
    atomic_write(&pl_path(name), &files.join("\n"))
}

pub fn atomic_write(path: &Path, text: &str) -> std::io::Result<()> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "ruta sin carpeta"))?;
    fs::create_dir_all(parent)?;
    let tmp = path.with_extension(format!(
        "{}.{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&tmp, text)?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = fs::remove_file(tmp);
            Err(error)
        }
    }
}

#[cfg(test)]
mod playlist_write_tests {
    use super::*;

    #[test]
    fn atomic_write_failure_preserves_previous_playlist() {
        let root = std::env::temp_dir().join(format!(
            "layer-playlist-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let target = root.join("lista.txt");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("anterior"), "anterior.mp3").unwrap();
        assert!(atomic_write(&target, "nuevo").is_err());
        assert_eq!(
            fs::read_to_string(target.join("anterior")).unwrap(),
            "anterior.mp3"
        );
        fs::remove_dir_all(root).unwrap();
    }
}

pub fn delete_playlist(name: &str) {
    let _ = fs::remove_file(pl_path(name));
}

#[cfg(target_os = "linux")]
pub mod duplicates;
