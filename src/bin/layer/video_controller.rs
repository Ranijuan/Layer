//! Coordina el origen, la caché y la descarga de video sin bloquear la interfaz.
use super::*;

pub(super) fn video_enabled(mode: usize, no_lyrics: bool, selected: bool) -> bool {
    mode != 0 && (no_lyrics || selected)
}

impl Player {
    pub(super) fn video_path(key: &str) -> PathBuf {
        // En Windows el .exe se compila en otro equipo: no sirve la ruta del código.
        let dir = if cfg!(windows) {
            layer::cache_dir().join("videos")
        } else {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("cache-layer/videos")
        };
        dir.join(format!("{key}.mp4"))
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
        let Some(track) = track else {
            self.stop_video();
            return;
        };
        let track_key = path_key(track);
        if (!needs_instrumental_video_status(status) || self.aur.audio_only.contains(&track_key))
            && !self.aur.video_tracks.contains(&track_key)
        {
            if !self.video_key.is_empty() {
                self.stop_video();
            }
            return;
        }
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
        let supplied = self
            .aur
            .video_urls
            .get(&track_key)
            .and_then(|url| video_source::youtube_url(url));
        thread::spawn(move || {
            let result = if supplied.is_some() {
                Ok(supplied)
            } else {
                video_source::find(&track, &cache)
            };
            let _ = tx.send(VideoEvent::Source(key, result));
            ctx.request_repaint();
        });
    }

    // The video may already be playing automatically when the user enables a
    // background. In that case its source event happened before selection.
    pub(super) fn request_replay_for_selected_track(&mut self, ctx: &egui::Context, track: &Path) {
        let track_key = path_key(track);
        if self.video_target.is_none()
            || self.aur.video_starts.contains_key(&track_key)
            || !self.video_key.starts_with(&format!("{track_key}-"))
        {
            return;
        }
        let key = self.video_key.clone();
        let track = track.to_path_buf();
        let source_cache =
            Self::video_path(&format!("track-{track_key}")).with_extension("source.json");
        let supplied = self
            .aur
            .video_urls
            .get(&track_key)
            .and_then(|s| video_source::youtube_url(s));
        let offline = self.aur.offline;
        let tx = self.video_events_tx.clone();
        let repaint = ctx.clone();
        thread::spawn(move || {
            let source =
                supplied.or_else(|| video_source::find(&track, &source_cache).ok().flatten());
            let start = source.and_then(|url| {
                let cache = Self::video_path(&format!("original-{}", path_key(Path::new(&url))))
                    .with_extension("heatmap.json");
                if offline && !cache.is_file() {
                    None
                } else {
                    video_replay::load(&url, &cache)
                }
            });
            let _ = tx.send(VideoEvent::Replay(key, start));
            repaint.request_repaint();
        });
    }

    pub(super) fn poll_video_download(&mut self, ctx: &egui::Context) {
        if self.video.ended() {
            let clip = self.video_clip_start();
            if self.video.failed_early() {
                self.video.stop();
                self.video_status = "No se pudo reproducir el video o el fragmento elegido.".into();
            } else if let (Some(start), Some(path)) = (clip, self.video_target.clone()) {
                if self.video.start(ctx, &path, Some(start)).is_err() {
                    self.video_status = "No se pudo repetir el fragmento.".into();
                }
            } else {
                self.video.stop();
                self.video_status = "No se pudo reproducir el video guardado.".into();
            }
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
                        let valid = offline_save::valid_video(&temp_path);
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
                        let track_key = key.split('-').next().unwrap_or("").to_string();
                        let replay_cache = path.with_extension("heatmap.json");
                        if self.aur.video_tracks.contains(&track_key)
                            && !self.aur.video_starts.contains_key(&track_key)
                            && (!self.aur.offline || replay_cache.is_file())
                        {
                            let replay_url = url.clone();
                            let replay_key = key.clone();
                            let tx = self.video_events_tx.clone();
                            let repaint = ctx.clone();
                            thread::spawn(move || {
                                let result = video_replay::load(&replay_url, &replay_cache);
                                let _ = tx.send(VideoEvent::Replay(replay_key, result));
                                repaint.request_repaint();
                            });
                        }
                        self.video_target = Some(path.clone());
                        if path.is_file() {
                            self.video_status = "Video original guardado".into();
                            if self.should_render_video() {
                                if let Err(e) =
                                    self.video.start(ctx, &path, self.video_clip_start())
                                {
                                    self.video_status = format!("No se pudo abrir el video: {e}");
                                }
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
                            match tool_command("yt-dlp")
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
                                    "bv*[height<=1080][ext=mp4]/b[height<=1080][ext=mp4]/b",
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
                        if self.should_render_video() {
                            if let Err(e) = self.video.start(ctx, &path, self.video_clip_start()) {
                                self.video_status = format!("No se pudo abrir el video: {e}");
                            }
                        }
                    }
                    Err(e) => self.video_status = e,
                },
                VideoEvent::Replay(key, Some(start)) if key == self.video_key => {
                    let track_key = key.split('-').next().unwrap_or("").to_string();
                    if self.aur.video_tracks.contains(&track_key)
                        && !self.aur.video_starts.contains_key(&track_key)
                        && !self
                            .aur
                            .video_slider_draft
                            .as_ref()
                            .is_some_and(|(key, _)| key == &track_key)
                    {
                        self.aur.video_starts.insert(track_key.clone(), start);
                        self.aur.video_replay_tracks.insert(track_key);
                        self.aur.save();
                        if self.aur.video_mode == 2 && self.video.running() {
                            if let Some(path) = self.video_target.clone() {
                                let _ = self.video.start(ctx, &path, Some(start));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn video_clip_start(&self) -> Option<u32> {
        let key = self.video_key.split('-').next()?;
        if self.aur.video_mode == 2 && self.should_render_video() {
            Some(*self.aur.video_starts.get(key).unwrap_or(&0))
        } else {
            None
        }
    }

    pub(super) fn restart_video_if_running(&mut self, ctx: &egui::Context) {
        if !self.should_render_video() {
            self.video.stop();
        } else if let Some(path) = self.video_target.clone() {
            if path.is_file() {
                if let Err(error) = self.video.start(ctx, &path, self.video_clip_start()) {
                    self.video_status = format!("No se pudo abrir el video: {error}");
                }
            }
        }
    }

    fn should_render_video(&self) -> bool {
        let no_lyrics = self
            .lyrics_status
            .lock()
            .map(|s| needs_instrumental_video_status(&s))
            .unwrap_or(false);
        let key = self.video_key.split('-').next().unwrap_or("");
        video_enabled(
            self.aur.video_mode,
            no_lyrics,
            self.aur.video_tracks.contains(key),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::video_enabled;

    #[test]
    fn cover_never_plays_video_and_other_modes_respect_track_selection() {
        for no_lyrics in [true, false] {
            for selected in [true, false] {
                assert!(!video_enabled(0, no_lyrics, selected));
                assert_eq!(video_enabled(1, no_lyrics, selected), no_lyrics || selected);
                assert_eq!(video_enabled(2, no_lyrics, selected), no_lyrics || selected);
            }
        }
    }
}
