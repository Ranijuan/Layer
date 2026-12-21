// Código compartido entre ALARMA TETO y TETO PLAYER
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
// Carpeta de música. Si existe TETO_MUSIC_DIR se usa esa; si no, ~/Music/ALARMA-TETO.
pub fn music_dir() -> PathBuf {
    music_dir_from(std::env::var("TETO_MUSIC_DIR").ok())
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
        None => home().join("Music/ALARMA-TETO"),
    }
}

#[cfg(test)]
mod music_dir_tests {
    use super::*;

    #[test]
    fn music_dir_default_and_custom() {
        assert_eq!(music_dir_from(None), home().join("Music/ALARMA-TETO"));
        assert_eq!(
            music_dir_from(Some("".into())),
            home().join("Music/ALARMA-TETO")
        );
        assert_eq!(
            music_dir_from(Some("  ".into())),
            home().join("Music/ALARMA-TETO")
        );
        assert_eq!(
            music_dir_from(Some("/tmp/teto-test/Music".into())),
            PathBuf::from("/tmp/teto-test/Music")
        );
        assert_eq!(
            music_dir_from(Some(" ~/Music/example ".into())),
            home().join("Music/example")
        );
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
        home().join(".config/alarma-teto")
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

// ---------- alarmas ----------
#[derive(Clone, PartialEq)]
pub struct Alarm {
    pub hour: u32,
    pub min: u32,
    pub enabled: bool,
    pub days: u8,     // bits: lunes=0 ... domingo=6
    pub song: String, // nombre de archivo; vacío = todas (aleatorio)
    pub label: String,
}

impl Alarm {
    pub fn new() -> Self {
        Self {
            hour: 6,
            min: 30,
            enabled: true,
            days: 127,
            song: String::new(),
            label: "Alarma".into(),
        }
    }
}

pub fn load_alarms() -> Vec<Alarm> {
    let s = fs::read_to_string(conf_dir().join("alarms.conf")).unwrap_or_default();
    s.lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.split('\t').collect();
            if p.len() < 6 {
                return None;
            }
            Some(Alarm {
                hour: p[0].parse().ok()?,
                min: p[1].parse().ok()?,
                enabled: p[2] == "1",
                days: p[3].parse().unwrap_or(127),
                song: p[4].to_string(),
                label: p[5].to_string(),
            })
        })
        .collect()
}

pub fn save_alarms(v: &[Alarm]) {
    let _ = fs::create_dir_all(conf_dir());
    let s: String = v
        .iter()
        .map(|a| {
            format!(
                "{}\t{}\t{}\t{}\t{}\t{}\n",
                a.hour,
                a.min,
                if a.enabled { 1 } else { 0 },
                a.days,
                a.song.replace('\t', " "),
                a.label.replace(['\t', '\n'], " ")
            )
        })
        .collect();
    let _ = fs::write(conf_dir().join("alarms.conf"), s);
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
            super::search_target("Kasane Teto Override"),
            "ytsearch10:Kasane Teto Override"
        );
    }
}

pub fn yt_download(target: &str, on_line: impl FnMut(String)) -> bool {
    yt_download_opts(target, false, on_line)
}

// quiet = true: sin barra de progreso (para bajar muchas a la vez)
fn yt_download_opts(target: &str, quiet: bool, mut on_line: impl FnMut(String)) -> bool {
    let dir = music_dir();
    let _ = fs::create_dir_all(&dir);
    let mut cmd = tool_command("yt-dlp");
    cmd.args([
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
    ]);
    if quiet {
        cmd.args(["--quiet", "--no-warnings"]);
    } else {
        cmd.arg("--newline");
    }
    let child = cmd
        .arg("-o")
        .arg(dir.join("%(title)s.%(ext)s"))
        .arg(target)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    match child {
        Ok(mut c) => {
            if let Some(out) = c.stdout.take() {
                for line in BufReader::new(out).lines().flatten() {
                    on_line(line);
                }
            }
            c.wait().map(|s| s.success()).unwrap_or(false)
        }
        Err(_) => false,
    }
}

// ---------- descarga inteligente: salta lo que ya tienes ----------
fn norm_name(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

// cuántas canciones se bajan a la vez (2 a 8). Se cambia con la variable TETO_HILOS.
fn download_workers() -> usize {
    std::env::var("TETO_HILOS")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(4)
        .clamp(1, 8)
}

enum Msg {
    Start(usize),
    Done(usize, bool),
}

pub fn yt_download_smart(target: &str, mut on_line: impl FnMut(String)) -> bool {
    let mut seen: HashSet<String> = list_songs()
        .iter()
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
        _ => {
            on_line("No pude leer la lista (¿internet / yt-dlp?)".to_string());
            return false;
        }
    };
    if items.is_empty() {
        on_line("No encontré nada para descargar".to_string());
        return false;
    }

    // se quitan las que ya tienes y las repetidas dentro de la misma lista
    let total = items.len();
    let mut pending: Vec<(String, String)> = Vec::new();
    for (title, id) in items {
        let key = norm_name(&title);
        if !key.is_empty() && !seen.insert(key) {
            continue;
        }
        pending.push((title, id));
    }
    let saltadas = total - pending.len();
    let nw = download_workers();
    on_line(format!(
        "{} por bajar · {} ya las tenías · {} a la vez",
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
        let mut fails: Vec<(String, String)> = Vec::new();
        let (tx, rx) = mpsc::channel::<Msg>();
        thread::scope(|sc| {
            for _ in 0..nw.min(list.len()) {
                let tx = tx.clone();
                let idx = &idx;
                sc.spawn(move || loop {
                    let i = idx.fetch_add(1, Ordering::Relaxed);
                    let Some((_, id)) = list.get(i) else { break };
                    let _ = tx.send(Msg::Start(i));
                    let ok = yt_download_opts(
                        &format!("https://www.youtube.com/watch?v={id}"),
                        true,
                        |_| {},
                    );
                    let _ = tx.send(Msg::Done(i, ok));
                });
            }
            drop(tx);
            for m in rx {
                match m {
                    Msg::Start(i) => on_line(format!("Bajando: {}", list[i].0)),
                    Msg::Done(i, true) => {
                        bajadas += 1;
                        hechas += 1;
                        on_line(format!("Lista: {}", list[i].0));
                        on_line(format!("{hechas}/{total} complete"));
                    }
                    Msg::Done(i, false) => {
                        fails.push(list[i].clone());
                        on_line(format!("Falló: {}", list[i].0));
                        if ultima {
                            hechas += 1;
                            on_line(format!("{hechas}/{total} complete"));
                        }
                    }
                }
            }
        });
        pending = fails;
    }
    let fallas = pending.len();
    on_line(format!(
        "Listo: {bajadas} nuevas, {saltadas} ya las tenías, {fallas} con error"
    ));
    fallas == 0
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

pub fn spotify_download(url: &str, mut on_line: impl FnMut(String)) -> bool {
    let dir = music_dir();
    let _ = fs::create_dir_all(&dir);
    let out = format!("{}/{{artists}} - {{title}}", dir.display());
    let spotdl = format!(
        "{}/.local/bin/spotdl",
        std::env::var("HOME").unwrap_or_default()
    );
    let child = Command::new(&spotdl)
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

pub fn save_playlist(name: &str, files: &[String]) {
    let _ = fs::create_dir_all(playlists_dir());
    let _ = fs::write(pl_path(name), files.join("\n"));
}

pub fn delete_playlist(name: &str) {
    let _ = fs::remove_file(pl_path(name));
}
