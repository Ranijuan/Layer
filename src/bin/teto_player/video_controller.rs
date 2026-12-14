//! Coordina el origen, la caché y la descarga de video sin bloquear la interfaz.
use super::*;

impl Player {
    pub(super) fn video_path(key: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("cacheteto/videos")
            .join(format!("{key}.mp4"))
    }

    pub(super) fn stop_video(&mut self) {
        if let Some(mut child) = self.video_download.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.video.stop();
        self.video_key.clear();
        self.video_target = None;
        self.video_status.clear();
    }

    pub(super) fn ensure_instrumental_video(
        &mut self,
        ctx: &egui::Context,
        track: Option<&Path>,
        status: &str,
    ) {
        if !needs_instrumental_video_status(status) {
            self.stop_video();
            return;
        }
        let Some(track) = track else {
            return;
        };
        let track_key = path_key(track);
        let key = format!(
            "{track_key}-{}",
            if self.aur.offline {
                "offline"
            } else {
                "online"
            }
        );
        if self.aur.offline && self.video_download.is_some() {
            self.stop_video();
        }
        if self.video_key == key {
            return;
        }
        self.stop_video();
        self.video_key = key.clone();
        self.video_status = "Comprobando el enlace original…".into();
        let track = track.to_path_buf();
        let cache = Self::video_path(&format!("track-{track_key}")).with_extension("source.json");
        let tx = self.video_events_tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = video_source::find(&track, &cache);
            let _ = tx.send(VideoEvent::Source(key, result));
            ctx.request_repaint();
        });
    }

    pub(super) fn poll_video_download(&mut self, ctx: &egui::Context) {
        if self.video.ended() {
            self.video.stop();
            self.video_status = "No se pudo reproducir el video guardado.".into();
        }
        let status = self
            .video_download
            .as_mut()
            .and_then(|child| child.try_wait().ok())
            .flatten();
        if let Some(status) = status {
            self.video_download = None;
            if status.success() {
                if let Some(final_path) = self.video_target.clone() {
                    let temp_path = final_path.with_extension("pending.mp4");
                    let key = self.video_key.clone();
                    let tx = self.video_events_tx.clone();
                    let ctx = ctx.clone();
                    self.video_status = "Comprobando el video descargado…".into();
                    thread::spawn(move || {
                        let valid = Command::new("timeout")
                            .args([
                                "--kill-after=1",
                                "10",
                                "ffprobe",
                                "-v",
                                "error",
                                "-select_streams",
                                "v:0",
                                "-show_entries",
                                "stream=codec_type",
                                "-of",
                                "csv=p=0",
                            ])
                            .arg(&temp_path)
                            .output()
                            .map(|o| {
                                o.status.success()
                                    && String::from_utf8_lossy(&o.stdout)
                                        .lines()
                                        .any(|s| s.trim() == "video")
                            })
                            .unwrap_or(false);
                        let result = if !valid {
                            Err("El enlace no devolvió un video válido.".into())
                        } else if final_path.exists() {
                            Ok(final_path)
                        } else {
                            fs::rename(&temp_path, &final_path)
                                .map(|()| final_path)
                                .map_err(|e| e.to_string())
                        };
                        let _ = tx.send(VideoEvent::Validated(key, result));
                        ctx.request_repaint();
                    });
                }
            } else {
                self.video_status =
                    "No se pudo descargar el video original. Puedes reintentar.".into();
            }
        }
        for event in self.video_events_rx.try_iter().collect::<Vec<_>>() {
            match event {
                VideoEvent::Source(key, result) if key == self.video_key => match result {
                    Ok(Some(url)) => {
                        let path =
                            Self::video_path(&format!("original-{}", path_key(Path::new(&url))));
                        self.video_target = Some(path.clone());
                        if path.is_file() {
                            self.video_status = "Video original guardado".into();
                            if let Err(e) = self.video.start(ctx, &path) {
                                self.video_status = format!("No se pudo abrir el video: {e}");
                            }
                        } else if self.aur.offline {
                            self.video_status =
                                "Sin conexión: este video aún no está guardado.".into();
                        } else if !video_tools_ready() {
                            self.video_status =
                                "Faltan herramientas para descargar el video.".into();
                        } else if fs::create_dir_all(path.parent().unwrap()).is_err() {
                            self.video_status = "No se pudo abrir la carpeta de videos.".into();
                        } else {
                            let temp_path = path.with_extension("pending.mp4");
                            match Command::new("yt-dlp")
                                .args([
                                    "--ignore-config",
                                    "--no-playlist",
                                    "--quiet",
                                    "--no-warnings",
                                    "--retries",
                                    "2",
                                    "--socket-timeout",
                                    "10",
                                    "-f",
                                    "bv*[height<=720][ext=mp4]/b[height<=720][ext=mp4]/b",
                                    "--merge-output-format",
                                    "mp4",
                                    "-o",
                                ])
                                .arg(temp_path)
                                .arg(url)
                                .spawn()
                            {
                                Ok(child) => {
                                    self.video_download = Some(child);
                                    self.video_status =
                                        "Descargando video del enlace original…".into();
                                }
                                Err(e) => {
                                    self.video_status =
                                        format!("No se pudo iniciar la descarga: {e}")
                                }
                            }
                        }
                    }
                    Ok(None) => {
                        self.video_status =
                            "Esta canción no tiene un enlace original de YouTube guardado.".into()
                    }
                    Err(e) => self.video_status = format!("No se pudo comprobar el enlace: {e}"),
                },
                VideoEvent::Validated(key, result) if key == self.video_key => match result {
                    Ok(path) => {
                        self.video_status = "Video original guardado".into();
                        if let Err(e) = self.video.start(ctx, &path) {
                            self.video_status = format!("No se pudo abrir el video: {e}");
                        }
                    }
                    Err(e) => self.video_status = e,
                },
                _ => {}
            }
        }
    }
}
