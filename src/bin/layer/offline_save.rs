//! El botón Guardar es el único punto que escribe el audio de una sesión en línea.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SavedMedia {
    Audio,
    AudioAndVideo,
    VideoFailed,
}

type Saved = Result<(PathBuf, String, SavedMedia), String>;
#[derive(Default)]
pub(super) struct Saves {
    active: Option<mpsc::Receiver<Saved>>,
    pub label: String,
}

fn audio_path(track: &SearchTrack) -> PathBuf {
    let name: String = track
        .title
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if "/\\%".contains(c) { ' ' } else { c })
        .take(50)
        .collect();
    music_dir().join(format!(
        "{} [{}].mp3",
        name.trim().trim_start_matches('.'),
        track.id
    ))
}

fn video_path(url: &str) -> PathBuf {
    let key = format!("original-{}", path_key(Path::new(url)));
    #[cfg(test)]
    return home().join("cache-layer/videos").join(format!("{key}.mp4"));
    #[cfg(not(test))]
    Player::video_path(&key)
}

fn download(url: &str, output: &Path, video: bool) -> bool {
    let mut cmd = tool_command("yt-dlp");
    cmd.args([
        "--ignore-config",
        "--no-cache-dir",
        "--no-playlist",
        "--no-overwrites",
        "--quiet",
        "--socket-timeout",
        "10",
        "--retries",
        "2",
        "--fragment-retries",
        "2",
    ]);
    if video {
        cmd.args(["-f", "bv[height<=1080][ext=mp4]/b[height<=1080][ext=mp4]"]);
    } else {
        cmd.args([
            "-f",
            "bestaudio/best",
            "-x",
            "--audio-format",
            "mp3",
            "--audio-quality",
            "0",
            "--embed-metadata",
            "--embed-thumbnail",
            "--convert-thumbnails",
            "jpg",
        ]);
    }
    cmd.arg("-o")
        .arg(output)
        .arg(url)
        .status()
        .is_ok_and(|s| s.success())
}

fn ensure_audio(
    file: &Path,
    duration: Option<f64>,
    fetch: impl FnOnce(&Path) -> bool,
) -> Result<(), String> {
    if file.exists() {
        return layer::downloaded_mp3(file, duration)
            .then_some(())
            .ok_or_else(|| format!("El MP3 existente no es válido. Revisa {}.", file.display()));
    }
    if !fetch(&file.with_extension("%(ext)s")) || !layer::downloaded_mp3(file, duration) {
        return Err(
            "No se pudo guardar un MP3 válido. Comprueba la conexión y vuelve a intentar.".into(),
        );
    }
    Ok(())
}

fn save(track: SearchTrack, with_video: bool) -> Saved {
    let url = online::watch_url(&track).ok_or("Enlace inválido.")?;
    let file = audio_path(&track);
    fs::create_dir_all(music_dir()).map_err(|_| "No se pudo abrir la biblioteca.")?;
    ensure_audio(&file, track.duration, |output| {
        download(&url, output, false)
    })?;
    if with_video {
        let dest = video_path(&url);
        if !dest.is_file() {
            let temp =
                dest.with_extension(format!("{}.{}.saving.mp4", std::process::id(), now_secs()));
            if fs::create_dir_all(dest.parent().unwrap()).is_err()
                || !download(&url, &temp, true)
                || !valid_video(&temp)
                || (!dest.is_file() && fs::rename(&temp, &dest).is_err())
            {
                return Ok((file, url, SavedMedia::VideoFailed));
            }
        }
    }
    Ok((
        file,
        url,
        if with_video {
            SavedMedia::AudioAndVideo
        } else {
            SavedMedia::Audio
        },
    ))
}

pub(super) fn valid_video(path: &Path) -> bool {
    let mut cmd = tool_command("ffprobe");
    cmd.args([
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_entries",
        "stream=codec_type",
        "-of",
        "csv=p=0",
    ])
    .arg(path);
    output_with_timeout(&mut cmd, Duration::from_secs(10)).is_ok_and(|o| {
        o.status.success()
            && String::from_utf8_lossy(&o.stdout)
                .lines()
                .any(|s| s.trim() == "video")
    })
}

impl Saves {
    pub fn busy(&self) -> bool {
        self.active.is_some()
    }

    pub fn start(&mut self, track: SearchTrack, video: bool, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.active = Some(rx);
        self.label = format!(
            "Guardando {} · {}",
            if video { "audio y video" } else { "audio" },
            track.title
        );
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(save(track, video));
            ctx.request_repaint();
        });
    }

    pub fn poll(&mut self) -> Option<Saved> {
        let value = match self.active.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => Err("La descarga se interrumpió.".into()),
        };
        self.label.clear();
        self.active = None;
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_audio_is_never_a_success_even_after_a_successful_download() {
        let file = std::env::temp_dir().join(format!(
            "Música de O'Brien [prueba]-{}-{}.mp3",
            std::process::id(),
            now_secs()
        ));
        assert!(!file.exists());
        assert!(ensure_audio(&file, None, |_| true).is_err());
        assert!(ensure_audio(&file, None, |_| {
            fs::File::create_new(&file).unwrap();
            true
        })
        .is_err());
        assert!(ensure_audio(&file, None, |_| panic!("no sobrescribir")).is_err());
        assert_eq!(fs::metadata(&file).unwrap().len(), 0);
        fs::remove_file(file).unwrap();
    }

    #[test]
    #[ignore = "Usa red y un perfil de prueba aislado para guardar audio y video"]
    fn live_offline_audio_and_video() {
        assert!(home().starts_with(Path::new(env!("CARGO_MANIFEST_DIR")).join("cache-layer")));
        assert!(music_dir().starts_with(home()));
        let track = SearchTrack {
            title: "Carefree".into(),
            id: "sMcWOaJFuw0".into(),
            uploader: "Kevin MacLeod".into(),
            duration: None,
            thumbnail: String::new(),
        };
        let (audio, url, _) = save(track.clone(), false).unwrap();
        let written = fs::metadata(&audio).unwrap().modified().unwrap();
        assert!(fs::metadata(&audio).unwrap().len() > 1024);
        let (same, _, video) = save(track, true).unwrap();
        assert_eq!(video, SavedMedia::AudioAndVideo);
        assert!(valid_video(&video_path(&url)));
        assert_eq!(same, audio);
        assert_eq!(written, fs::metadata(&same).unwrap().modified().unwrap());
        println!("Audio guardado una vez · video validado con ffprobe");
    }

    #[test]
    fn file_name_stays_inside_library_with_special_characters() {
        let mut track = SearchTrack {
            title: "../mi%/canción".into(),
            id: "sMcWOaJFuw0".into(),
            uploader: String::new(),
            duration: None,
            thumbnail: String::new(),
        };
        let path = audio_path(&track);
        assert_eq!(path.parent(), Some(music_dir().as_path()));
        assert!(!file_name(&path).contains('%'));
        track.id = "twdNHG3NKQU".into();
        assert_ne!(audio_path(&track), path);
    }
}
