use super::*;

pub(super) use super::themes::colors;

struct LyricsLayout {
    lines: Arc<Vec<(f32, String)>>,
    width: f32,
    size: f32,
    galleys: Vec<Arc<egui::Galley>>,
    tops: Vec<f32>,
}

struct TrackDetails {
    title: String,
    artist: String,
    album: String,
    duration: String,
}

fn player_columns(area: egui::Rect) -> Option<(egui::Rect, egui::Rect)> {
    if area.width() < 700.0 || area.height() < 240.0 {
        return None;
    }
    let width = area.width().min(1480.0);
    let body = egui::Rect::from_center_size(area.center(), egui::vec2(width, area.height()));
    let left_width = (width * 0.44).min(520.0);
    let left = egui::Rect::from_min_size(body.min, egui::vec2(left_width, body.height()));
    let right = egui::Rect::from_min_max(egui::pos2(left.right() + 32.0, body.top()), body.max);
    Some((left, right))
}

fn video_size(available: egui::Vec2) -> egui::Vec2 {
    let width = available
        .x
        .max(0.0)
        .min(960.0)
        .min(available.y.max(0.0) * 16.0 / 9.0);
    egui::vec2(width, width * 9.0 / 16.0)
}

pub(super) struct State {
    pub favorites: HashSet<String>,
    followed: HashSet<String>,
    library_filter: usize,
    recent_order: bool,
    album_list: bool,
    pub offline: bool,
    pub theme: themes::Manager,
    bytes: u64,
    recent: Vec<PathBuf>,
    scanned_at: Instant,
    pub entered: Instant,
    lyrics_layout: Option<LyricsLayout>,
}

impl State {
    pub fn load() -> Self {
        let saved: Value = fs::read_to_string(conf_dir().join("aur-preferencias.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null);
        let strings = |key: &str| {
            saved[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect()
        };
        Self {
            favorites: strings("favorites"),
            followed: strings("followed"),
            library_filter: 0,
            recent_order: true,
            album_list: false,
            offline: saved["offline"].as_bool().unwrap_or(false),
            theme: themes::Manager::new(themes::Mode::parse(
                saved["theme"].as_str().unwrap_or("system"),
            )),
            bytes: 0,
            recent: Vec::new(),
            scanned_at: Instant::now() - Duration::from_secs(30),
            entered: Instant::now(),
            lyrics_layout: None,
        }
    }

    pub(super) fn save(&self) {
        write_atomic(&conf_dir().join("aur-preferencias.json"),
            &serde_json::json!({"favorites": self.favorites, "followed": self.followed, "offline": self.offline, "theme": self.theme.mode.key()}).to_string());
    }
}

fn card<R>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    egui::Frame::none()
        .fill(colors().white)
        .stroke(egui::Stroke::new(1.0_f32, colors().border))
        .rounding(egui::Rounding::same(18.0))
        .inner_margin(egui::Margin::same(18.0))
        .show(ui, |ui| {
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), content)
                .inner
        })
}

fn heading(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(egui::RichText::new(title).size(32.0).color(colors().ink));
    if !subtitle.is_empty() {
        ui.label(
            egui::RichText::new(subtitle)
                .size(13.0)
                .color(colors().muted),
        );
    }
    ui.add_space(16.0);
}

fn chip(ui: &mut egui::Ui, text: &str, selected: bool) -> bool {
    ui.add(
        egui::Button::new(egui::RichText::new(text).color(if selected {
            colors().white
        } else {
            colors().body
        }))
        .fill(if selected {
            colors().ink
        } else {
            colors().white
        })
        .rounding(18.0)
        .stroke(egui::Stroke::new(
            1.0_f32,
            if selected {
                colors().ink
            } else {
                colors().border
            },
        )),
    )
    .clicked()
}

fn primary(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(
        egui::Button::new(egui::RichText::new(label).color(colors().white))
            .fill(colors().ink)
            .rounding(22.0)
            .min_size(egui::vec2(92.0, 40.0)),
    )
    .clicked()
}

pub(super) fn placeholder(painter: &egui::Painter, rect: egui::Rect, key: &str) {
    let pastels = [
        egui::Color32::from_rgb(232, 237, 230),
        egui::Color32::from_rgb(236, 231, 224),
        egui::Color32::from_rgb(230, 234, 240),
        egui::Color32::from_rgb(239, 232, 233),
        egui::Color32::from_rgb(233, 230, 239),
    ];
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hash);
    let id = hash.finish() as usize % pastels.len();
    painter.rect_filled(rect, 12.0, pastels[id]);
    let clipped = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    clipped.circle_filled(
        rect.center() + egui::vec2(rect.width() * 0.15, -rect.height() * 0.1),
        rect.width() * 0.25,
        pastels[id].lerp_to_gamma(colors().ink, 0.2),
    );
    clipped.rect_filled(
        egui::Rect::from_min_max(
            egui::pos2(rect.left(), rect.top() + rect.height() * 0.67),
            rect.max,
        ),
        12.0,
        pastels[id].lerp_to_gamma(colors().ink, 0.32),
    );
}

impl Player {
    fn aur_cover(&mut self, ui: &mut egui::Ui, rect: egui::Rect, path: Option<&Path>, key: &str) {
        if let Some(tex) = path.and_then(|p| self.cover(ui.ctx(), p)) {
            egui::Image::new(egui::load::SizedTexture::new(tex.id(), rect.size()))
                .rounding(12.0)
                .paint_at(ui, rect);
        } else {
            placeholder(ui.painter(), rect, key);
        }
    }

    pub(super) fn aur_like(&mut self, ui: &mut egui::Ui, path: &Path) {
        let file = file_name(path);
        let active = self.aur.favorites.contains(&file);
        let reply = ui.add(
            egui::Button::new(
                egui::RichText::new(if active { "♥" } else { "♡" })
                    .size(21.0)
                    .color(colors().ink),
            )
            .fill(if active { colors().pink } else { colors().bg })
            .stroke(egui::Stroke::NONE)
            .rounding(20.0),
        );
        if reply
            .on_hover_text(if active {
                "Quitar de Me gusta"
            } else {
                "Guardar en Me gusta"
            })
            .clicked()
        {
            if active {
                self.aur.favorites.remove(&file);
            } else {
                self.aur.favorites.insert(file);
            }
            self.aur.save();
        }
    }

    pub(super) fn aur_shell(
        &mut self,
        ctx: &egui::Context,
        current: Option<PathBuf>,
        now: String,
        playing: bool,
    ) {
        if self.aur.scanned_at.elapsed() > Duration::from_secs(15)
            || self.aur.recent.len() != self.songs.len()
        {
            let mut dated = Vec::with_capacity(self.songs.len());
            self.aur.bytes = 0;
            for path in &self.songs {
                let info = fs::metadata(path).ok();
                self.aur.bytes += info.as_ref().map_or(0, |info| info.len());
                dated.push((info.and_then(|info| info.modified().ok()), path.clone()));
            }
            dated.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
            self.aur.recent = dated.into_iter().map(|(_, path)| path).collect();
            self.aur.scanned_at = Instant::now();
        }
        let expanded = matches!(self.view, View::Letras | View::Reproductor);
        if !expanded {
            egui::SidePanel::left("aur-nav")
                .exact_width(182.0)
                .resizable(false)
                .frame(
                    egui::Frame::none()
                        .fill(colors().bg)
                        .inner_margin(egui::Margin::symmetric(18.0, 24.0)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("aur").size(36.0));
                        ui.label(egui::RichText::new("·").color(colors().yellow).size(30.0));
                    });
                    ui.add_space(30.0);
                    for (label, view) in [
                        ("Inicio", View::Musica),
                        ("Biblioteca", View::Biblioteca),
                        ("Descargas", View::Descargas),
                        ("Artistas", View::Artistas),
                        ("Álbumes", View::Albumes),
                    ] {
                        let active = self.view == view
                            || matches!(
                                (&self.view, &view),
                                (View::Artista(_), View::Artistas)
                                    | (View::Album(_, _), View::Albumes)
                            );
                        if ui
                            .add_sized(
                                [ui.available_width(), 42.0],
                                egui::Button::new(label)
                                    .selected(active)
                                    .fill(if active { colors().soft } else { colors().bg })
                                    .stroke(egui::Stroke::NONE)
                                    .rounding(12.0),
                            )
                            .clicked()
                        {
                            self.view = view;
                        }
                    }
                    ui.add_space(24.0);
                    ui.label(
                        egui::RichText::new("TU COLECCIÓN")
                            .small()
                            .color(colors().muted),
                    );
                    if ui.button("♡  Me gusta").clicked() {
                        self.aur.library_filter = 5;
                        self.view = View::Biblioteca;
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("nav-playlists")
                        .max_height((ui.available_height() - 100.0).max(60.0))
                        .show(ui, |ui| {
                            for name in self.playlists.clone() {
                                if ui
                                    .selectable_label(
                                        self.view == View::Playlist(name.clone()),
                                        &name,
                                    )
                                    .clicked()
                                {
                                    self.view = View::Playlist(name);
                                }
                            }
                        });
                    if ui.button("+ Nueva playlist").clicked() {
                        self.new_name = Some(String::new());
                    }
                });
        }
        egui::TopBottomPanel::bottom("aur-player")
            .exact_height(if expanded { 156.0 } else { 104.0 })
            .frame(
                egui::Frame::none()
                    .fill(colors().white)
                    .stroke(egui::Stroke::new(1.0_f32, colors().border))
                    .inner_margin(egui::Margin::symmetric(20.0, 12.0)),
            )
            .show(ctx, |ui| {
                self.aur_transport(ui, current.as_deref(), &now, playing, expanded)
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(colors().bg)
                    .inner_margin(egui::Margin::same(if expanded { 24.0 } else { 28.0 })),
            )
            .show(ctx, |ui| {
                if !expanded {
                    ui.horizontal(|ui| {
                        let available = (ui.available_width() - 150.0).clamp(160.0, 620.0);
                        let response = ui.add_sized(
                            [available, 36.0],
                            egui::TextEdit::singleline(&mut self.filter)
                                .hint_text("¿Qué quieres escuchar?"),
                        );
                        if response.changed() && !self.filter.trim().is_empty() {
                            self.view = View::Musica;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.aur.theme.selector(ui) {
                                self.aur.save();
                            }
                        });
                    });
                    ui.add_space(24.0);
                }
                match self.view.clone() {
                    View::Musica => self.aur_home(ui, current.clone(), playing),
                    View::Biblioteca => self.aur_library(ui, current.clone()),
                    View::Descargas => self.aur_downloads(ui, current.clone()),
                    View::Artistas => self.aur_artists(ui),
                    View::Artista(name) => self.aur_artist(ui, &name, current.clone()),
                    View::Albumes => self.aur_albums(ui),
                    View::Album(artist, album) => {
                        self.aur_album(ui, &artist, &album, current.clone())
                    }
                    View::Letras => self.aur_expanded(ui, current.clone(), &now, playing, true),
                    View::Reproductor => {
                        self.aur_expanded(ui, current.clone(), &now, playing, false)
                    }
                    View::Playlist(name) => self.ui_playlist(ui, name, current.clone()),
                }
            });
        if self.new_name.is_some() {
            let mut create = false;
            let mut cancel = false;
            egui::Window::new("Nueva playlist")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.text_edit_singleline(self.new_name.as_mut().unwrap());
                    ui.horizontal(|ui| {
                        create = primary(ui, "Crear");
                        cancel = ui.button("Cancelar").clicked();
                    });
                });
            if create {
                let name = self
                    .new_name
                    .as_deref()
                    .unwrap_or_default()
                    .trim()
                    .replace(['/', '\\'], "-");
                if !name.is_empty() {
                    if !self.playlists.contains(&name) {
                        save_playlist(&name, &[]);
                    }
                    self.refresh_playlists();
                    self.view = View::Playlist(name);
                    self.new_name = None;
                }
            }
            if cancel {
                self.new_name = None;
            }
        }
    }

    fn aur_transport(
        &mut self,
        ui: &mut egui::Ui,
        current: Option<&Path>,
        now: &str,
        playing: bool,
        expanded: bool,
    ) {
        let area = ui.available_rect_before_wrap();
        let w = area.width();
        let start = area.min;
        let controls = egui::Rect::from_min_size(
            start + egui::vec2(w * 0.35, 0.0),
            egui::vec2(w * 0.42, 80.0),
        );
        if !expanded {
            let side = if w > 700.0 { 50.0 } else { 40.0 };
            let cover =
                egui::Rect::from_min_size(start + egui::vec2(0.0, 10.0), egui::vec2(side, side));
            self.aur_cover(ui, cover, current, "Ahora");
            if ui
                .interact(cover, ui.id().with("now-cover"), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Abrir reproductor")
                .clicked()
            {
                self.open_player();
            }
        }
        if !expanded && w > 700.0 {
            let title = current.map(song_name).unwrap_or_else(|| split_now(now).1);
            let artist = current.map(|p| self.subtitle_for(p)).unwrap_or_default();
            let label = egui::Rect::from_min_size(
                start + egui::vec2(64.0, 10.0),
                egui::vec2((w * 0.30 - 65.0).max(80.0), 58.0),
            );
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(label));
            child.add(
                egui::Label::new(
                    egui::RichText::new(if title.is_empty() {
                        "Nada sonando"
                    } else {
                        &title
                    })
                    .size(14.0),
                )
                .truncate(),
            );
            child.add(
                egui::Label::new(egui::RichText::new(artist).size(11.0).color(colors().muted))
                    .truncate(),
            );
        }
        let controls = if expanded {
            egui::Rect::from_min_size(start, egui::vec2(w, 128.0))
        } else if w < 700.0 {
            egui::Rect::from_min_size(start + egui::vec2(56.0, 0.0), egui::vec2(w - 56.0, 78.0))
        } else {
            controls
        };
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(controls));
        child.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
            ui.horizontal(|ui| {
                let spacer = ((controls.width() - 248.0) / 2.0).max(0.0);
                ui.add_space(spacer);
                if round_button(ui, Icon::Shuffle, 32.0, false, self.shuffle, "Aleatorio").clicked()
                {
                    self.shuffle = !self.shuffle;
                    mpv_commands(vec![
                        vec![
                            Value::from("set_property"),
                            Value::from("options/shuffle"),
                            Value::from(self.shuffle),
                        ],
                        vec![Value::from(if self.shuffle {
                            "playlist-shuffle"
                        } else {
                            "playlist-unshuffle"
                        })],
                    ]);
                }
                if round_button(ui, Icon::Prev, 32.0, false, false, "Anterior").clicked() {
                    mpv_cmd(vec![Value::from("playlist-prev"), Value::from("weak")]);
                }
                if round_button(
                    ui,
                    if playing { Icon::Pause } else { Icon::Play },
                    44.0,
                    true,
                    false,
                    "Reproducir / pausa",
                )
                .clicked()
                {
                    mpv_cmd(vec![Value::from("cycle"), Value::from("pause")]);
                }
                if round_button(ui, Icon::Next, 32.0, false, false, "Siguiente").clicked() {
                    mpv_cmd(vec![Value::from("playlist-next"), Value::from("weak")]);
                }
                if round_button(ui, Icon::Repeat, 32.0, false, self.repeat, "Repetir").clicked() {
                    self.repeat = !self.repeat;
                    mpv_cmd(vec![
                        Value::from("set_property"),
                        Value::from("loop-playlist"),
                        Value::from(if self.repeat { "inf" } else { "no" }),
                    ]);
                }
            });
            self.progress_row(ui, controls.width().min(720.0), playing);
            if expanded {
                ui.horizontal(|ui| {
                    ui.add_space(((controls.width() - 234.0) / 2.0).max(0.0));
                    if ui
                        .selectable_label(matches!(self.view, View::Reproductor), "Reproductor")
                        .clicked()
                    {
                        self.open_player();
                    }
                    if ui
                        .selectable_label(matches!(self.view, View::Letras), "Letra")
                        .clicked()
                    {
                        self.open_lyrics();
                    }
                });
            }
        });
        if !expanded && w > 700.0 {
            let right = egui::Rect::from_min_size(
                start + egui::vec2(w * 0.79, 0.0),
                egui::vec2(w * 0.21, 78.0),
            );
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(right));
            child.spacing_mut().item_spacing.y = 3.0;
            child.spacing_mut().button_padding = egui::vec2(8.0, 5.0);
            child.horizontal(|ui| {
                if ui.button("Ver letra").clicked() {
                    self.open_lyrics();
                }
                if let Some(path) = current {
                    self.aur_like(ui, path);
                }
            });
            child.spacing_mut().slider_width = right.width().min(130.0);
            child.visuals_mut().widgets.inactive.bg_fill = colors().border;
            child.visuals_mut().widgets.hovered.bg_fill = colors().muted;
            if child
                .add(egui::Slider::new(&mut self.volume, 0.0..=1.0).show_value(false))
                .on_hover_text("Volumen")
                .changed()
            {
                self.vol_changed_at = Instant::now();
                mpv_cmd(vec![
                    Value::from("set_property"),
                    Value::from("volume"),
                    Value::from(self.volume * 100.0),
                ]);
            }
        }
        ui.allocate_space(egui::vec2(w, if expanded { 128.0 } else { 78.0 }));
    }

    fn aur_rows(
        &mut self,
        ui: &mut egui::Ui,
        songs: Vec<PathBuf>,
        current: Option<&Path>,
        removable: bool,
    ) {
        let mut actions = Vec::new();
        egui::ScrollArea::vertical()
            .id_salt("aur-tracks")
            .auto_shrink([false; 2])
            .show_rows(ui, ROW_H, songs.len(), |ui, range| {
                for i in range {
                    let p = &songs[i];
                    let sub = self.subtitle_for(p);
                    actions.push((
                        i,
                        self.song_row(ui, p, &sub, current == Some(p.as_path()), removable),
                    ));
                }
            });
        for (i, out) in actions {
            if self.apply_row(&songs[i], out) {
                self.play_list(songs.clone(), i);
            }
        }
    }

    fn aur_home(&mut self, ui: &mut egui::Ui, current: Option<PathBuf>, playing: bool) {
        if !self.filter.trim().is_empty() {
            heading(ui, "Tu búsqueda", "");
            let key = self.filter.to_lowercase();
            let tracks = self
                .songs
                .iter()
                .filter(|p| {
                    song_name(p).to_lowercase().contains(&key)
                        || self.subtitle_for(p).to_lowercase().contains(&key)
                })
                .cloned()
                .collect();
            self.aur_rows(ui, tracks, current.as_deref(), false);
            return;
        }
        heading(ui, "Un momento para escuchar.", "");
        egui::ScrollArea::vertical()
            .id_salt("aur-home")
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("SONANDO AHORA")
                        .small()
                        .color(colors().muted),
                );
                card(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let size = if ui.available_width() > 650.0 {
                            152.0
                        } else {
                            98.0
                        };
                        let (rect, response) =
                            ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
                        self.aur_cover(ui, rect, current.as_deref(), "AUR");
                        if response.clicked() {
                            self.open_player();
                        }
                        ui.vertical(|ui| {
                            ui.add_space(12.0);
                            let title = current
                                .as_deref()
                                .map(song_name)
                                .unwrap_or_else(|| "Tu música te espera".into());
                            ui.add(
                                egui::Label::new(egui::RichText::new(title).size(26.0)).truncate(),
                            );
                            ui.label(
                                egui::RichText::new(
                                    current
                                        .as_deref()
                                        .map(|p| self.subtitle_for(p))
                                        .unwrap_or_else(|| {
                                            "Elige una canción de tu biblioteca".into()
                                        }),
                                )
                                .color(colors().body),
                            );
                            if ui.button("Abrir reproductor").clicked() {
                                self.open_player();
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if round_button(
                                ui,
                                if playing { Icon::Pause } else { Icon::Play },
                                48.0,
                                true,
                                false,
                                "Play / pausa",
                            )
                            .clicked()
                            {
                                if current.is_some() {
                                    mpv_cmd(vec![Value::from("cycle"), Value::from("pause")]);
                                } else if !self.songs.is_empty() {
                                    self.play_list(self.songs.clone(), 0);
                                }
                            }
                        });
                    });
                });
                ui.add_space(24.0);
                ui.label(egui::RichText::new("Para ti").size(23.0));
                ui.add_space(8.0);
                let mut picks: Vec<_> = self.playlists.iter().take(3).cloned().collect();
                if picks.is_empty() {
                    picks = vec!["Tu biblioteca".into(), "Me gusta".into()];
                }
                ui.horizontal_wrapped(|ui| {
                    for name in picks {
                        card(ui, |ui| {
                            ui.set_width(166.0);
                            let tracks = if name == "Tu biblioteca" {
                                self.songs.clone()
                            } else if name == "Me gusta" {
                                self.songs
                                    .iter()
                                    .filter(|p| self.aur.favorites.contains(&file_name(p)))
                                    .cloned()
                                    .collect()
                            } else {
                                self.playlist_songs(&name)
                            };
                            let (rect, response) = ui.allocate_exact_size(
                                egui::vec2(166.0, 104.0),
                                egui::Sense::click(),
                            );
                            self.aur_cover(ui, rect, tracks.first().map(PathBuf::as_path), &name);
                            ui.label(&name);
                            ui.label(
                                egui::RichText::new(format!("{} canciones", tracks.len()))
                                    .small()
                                    .color(colors().muted),
                            );
                            if response.clicked() {
                                if name == "Tu biblioteca" {
                                    self.view = View::Biblioteca;
                                } else if name == "Me gusta" {
                                    self.aur.library_filter = 5;
                                    self.view = View::Biblioteca;
                                } else {
                                    self.view = View::Playlist(name);
                                }
                            }
                        });
                    }
                });
                ui.add_space(24.0);
                ui.label(egui::RichText::new("Añadido recientemente").size(23.0));
                for path in self.aur.recent.clone().into_iter().take(5) {
                    let sub = self.subtitle_for(&path);
                    let out = self.song_row(
                        ui,
                        &path,
                        &sub,
                        current.as_deref() == Some(path.as_path()),
                        false,
                    );
                    if self.apply_row(&path, out) {
                        if let Some(i) = self.songs.iter().position(|p| p == &path) {
                            self.play_list(self.songs.clone(), i);
                        }
                    }
                }
            });
    }

    fn aur_library(&mut self, ui: &mut egui::Ui, current: Option<PathBuf>) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Tu Biblioteca").size(32.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if primary(ui, "+ Nueva playlist") {
                    self.new_name = Some(String::new());
                }
            });
        });
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.gfilter)
                    .hint_text("Buscar en tu biblioteca")
                    .desired_width((ui.available_width() - 240.0).max(120.0)),
            );
            if chip(ui, "Recientes", self.aur.recent_order) {
                self.aur.recent_order = true;
            }
            if chip(ui, "A-Z", !self.aur.recent_order) {
                self.aur.recent_order = false;
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (i, label) in [
                "Todo",
                "Playlists",
                "Artistas",
                "Álbumes",
                "Descargas",
                "Me gusta",
            ]
            .iter()
            .enumerate()
            {
                if chip(ui, label, self.aur.library_filter == i) {
                    self.aur.library_filter = i;
                }
            }
        });
        ui.add_space(12.0);
        egui::CollapsingHeader::new("Herramientas de biblioteca").show(ui, |ui| {
            if ui.button("Buscar repetidos").clicked() {
                self.duplicate_groups = find_dup_groups(&self.songs);
                self.pending_delete = None;
                self.dup_one = None;
                self.msg = Some((
                    true,
                    format!("{} grupos repetidos", self.duplicate_groups.len()),
                ));
            }
            self.show_msg(ui);
            self.ui_duplicates(ui);
        });
        match self.aur.library_filter {
            2 => {
                self.aur_artists(ui);
                return;
            }
            3 => {
                self.aur_albums(ui);
                return;
            }
            4 => {
                self.aur_downloads(ui, current);
                return;
            }
            _ => {}
        }
        let filter = self.gfilter.to_lowercase();
        if self.aur.library_filter < 2 {
            let names: Vec<_> = self
                .playlists
                .iter()
                .filter(|n| n.to_lowercase().contains(&filter))
                .cloned()
                .collect();
            if names.is_empty() && self.aur.library_filter == 1 {
                ui.label("Crea tu primera playlist para guardar una selección.");
            }
            egui::ScrollArea::horizontal()
                .id_salt("aur-playlist-grid")
                .max_height(210.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for name in names {
                            card(ui, |ui| {
                                ui.set_width(148.0);
                                let songs = self.playlist_songs(&name);
                                let (rect, response) = ui.allocate_exact_size(
                                    egui::vec2(148.0, 110.0),
                                    egui::Sense::click(),
                                );
                                self.aur_cover(
                                    ui,
                                    rect,
                                    songs.first().map(PathBuf::as_path),
                                    &name,
                                );
                                ui.add(
                                    egui::Label::new(egui::RichText::new(&name).size(15.0))
                                        .truncate(),
                                );
                                ui.label(
                                    egui::RichText::new(format!("{} canciones", songs.len()))
                                        .small()
                                        .color(colors().muted),
                                );
                                if response.clicked() {
                                    self.view = View::Playlist(name);
                                }
                            });
                        }
                    });
                });
        }
        if self.aur.library_filter != 1 {
            ui.add_space(12.0);
            let favorite = self.aur.library_filter == 5;
            ui.label(
                egui::RichText::new(if favorite { "Me gusta" } else { "Tu música" }).size(22.0),
            );
            let mut songs: Vec<_> = self
                .songs
                .iter()
                .filter(|p| {
                    (!favorite || self.aur.favorites.contains(&file_name(p)))
                        && (song_name(p).to_lowercase().contains(&filter)
                            || self.subtitle_for(p).to_lowercase().contains(&filter))
                })
                .cloned()
                .collect();
            if self.aur.recent_order {
                let paths: HashSet<_> = songs.into_iter().collect();
                songs = self
                    .aur
                    .recent
                    .iter()
                    .filter(|p| paths.contains(*p))
                    .cloned()
                    .collect();
            }
            self.aur_rows(ui, songs, current.as_deref(), true);
        }
    }

    fn aur_downloads(&mut self, ui: &mut egui::Ui, current: Option<PathBuf>) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Descargas").size(32.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.checkbox(&mut self.aur.offline, "Modo offline").changed() {
                    self.aur.save();
                }
            });
        });
        ui.add_space(16.0);
        card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(egui::RichText::new("Almacenamiento local").color(colors().body));
            ui.label(egui::RichText::new(human_size(self.aur.bytes)).size(28.0));
            ui.label(
                egui::RichText::new(format!(
                    "{} canciones · {} playlists · MP3",
                    self.songs.len(),
                    self.playlists.len()
                ))
                .small()
                .color(colors().muted),
            );
        });
        ui.add_space(12.0);
        if !self.aur.offline {
            egui::CollapsingHeader::new("Agregar música")
                .id_salt("aur-download-form")
                .show(ui, |ui| self.downloader.ui_download(ui));
        } else {
            ui.label(
                egui::RichText::new("Modo offline · Tu música descargada sigue disponible.")
                    .color(colors().body),
            );
        }
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Tu música descargada").size(22.0));
            if ui.button("Abrir carpeta").clicked() {
                let mut c = Command::new("xdg-open");
                c.arg(music_dir());
                spawn_detached(c);
            }
        });
        ui.add(egui::TextEdit::singleline(&mut self.gfilter).hint_text("Buscar una descarga"));
        self.show_msg(ui);
        let f = self.gfilter.to_lowercase();
        let songs: Vec<_> = self
            .songs
            .iter()
            .filter(|p| song_name(p).to_lowercase().contains(&f))
            .cloned()
            .collect();
        self.aur_rows(ui, songs, current.as_deref(), true);
    }

    fn aur_artists(&mut self, ui: &mut egui::Ui) {
        heading(ui, "Artistas", "Las voces de tu biblioteca.");
        ui.add(egui::TextEdit::singleline(&mut self.afilter).hint_text("Buscar artista"));
        let filter = self.afilter.to_lowercase();
        let index = self.artist_index();
        let list: Vec<_> = index
            .iter()
            .filter(|(name, _)| name.to_lowercase().contains(&filter))
            .map(|(name, albums)| {
                (
                    name.clone(),
                    albums.values().map(Vec::len).sum::<usize>(),
                    albums.len(),
                )
            })
            .collect();
        let (cols, w) = grid_layout(ui.available_width() - 16.0, 190.0, 18.0);
        let rows = list.len().div_ceil(cols);
        egui::ScrollArea::vertical()
            .id_salt("aur-artists")
            .show_rows(ui, 254.0, rows, |ui, range| {
                for row in range {
                    ui.horizontal(|ui| {
                        for col in 0..cols {
                            let i = row * cols + col;
                            if i >= list.len() {
                                break;
                            }
                            let (name, songs, albums) = &list[i];
                            card(ui, |ui| {
                                ui.set_width(w - 38.0);
                                let size = 104.0;
                                let (rect, response) = ui.allocate_exact_size(
                                    egui::vec2(w - 38.0, 112.0),
                                    egui::Sense::click(),
                                );
                                let c = rect.center();
                                let radius = size / 2.0;
                                let bg = hue_color(name, 0.06, 0.94);
                                ui.painter().circle_filled(c, radius, bg);
                                let initial = name
                                    .chars()
                                    .next()
                                    .map(|c| c.to_uppercase().to_string())
                                    .unwrap_or_default();
                                ui.painter().text(
                                    c,
                                    egui::Align2::CENTER_CENTER,
                                    initial,
                                    egui::FontId::proportional(40.0),
                                    colors().body,
                                );
                                if response.clicked() {
                                    self.view = View::Artista(name.clone());
                                }
                                ui.add(
                                    egui::Label::new(egui::RichText::new(name).size(17.0))
                                        .truncate(),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{songs} canciones · {albums} álbumes"
                                    ))
                                    .small()
                                    .color(colors().muted),
                                );
                                self.aur_follow(ui, name);
                            });
                        }
                    });
                }
            });
    }

    fn aur_follow(&mut self, ui: &mut egui::Ui, name: &str) {
        let follows = self.aur.followed.contains(name);
        if ui
            .button(if follows { "✓ Siguiendo" } else { "Seguir" })
            .clicked()
        {
            if follows {
                self.aur.followed.remove(name);
            } else {
                self.aur.followed.insert(name.into());
            }
            self.aur.save();
        }
    }

    fn aur_artist(&mut self, ui: &mut egui::Ui, name: &str, current: Option<PathBuf>) {
        if ui.button("‹ Artistas").clicked() {
            self.view = View::Artistas;
        }
        let index = self.artist_index();
        let Some(albums) = index.get(name) else {
            return;
        };
        let songs: Vec<_> = albums.values().flatten().cloned().collect();
        ui.add_space(14.0);
        card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(104.0, 104.0), egui::Sense::hover());
                self.paint_avatar(ui, rect.center(), 48.0, name);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(name).size(36.0));
                    ui.label(
                        egui::RichText::new(format!(
                            "{} canciones · {} álbumes",
                            songs.len(),
                            albums.len()
                        ))
                        .color(colors().body),
                    );
                    ui.horizontal(|ui| {
                        self.aur_follow(ui, name);
                        if primary(ui, "Reproducir") {
                            self.play_list(songs.clone(), 0);
                        }
                    });
                });
            });
        });
        ui.add_space(20.0);
        ui.label(egui::RichText::new("En tu biblioteca").size(22.0));
        self.aur_rows(ui, songs, current.as_deref(), false);
    }

    fn aur_albums(&mut self, ui: &mut egui::Ui) {
        heading(ui, "Álbumes", "Historias que se escuchan completas.");
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.afilter).hint_text("Buscar álbum o artista"),
            );
            if chip(ui, "Grid", !self.aur.album_list) {
                self.aur.album_list = false;
            }
            if chip(ui, "Lista", self.aur.album_list) {
                self.aur.album_list = true;
            }
        });
        let filter = self.afilter.to_lowercase();
        let entries: Vec<_> = self
            .album_entries()
            .into_iter()
            .filter(|e| {
                e.album.to_lowercase().contains(&filter)
                    || e.artist.to_lowercase().contains(&filter)
            })
            .collect();
        let (cols, w) = grid_layout(ui.available_width() - 16.0, 190.0, 18.0);
        let list_view = self.aur.album_list;
        let cols = if list_view { 1 } else { cols };
        let w = if list_view {
            ui.available_width() - 16.0
        } else {
            w
        };
        let h = if list_view { 112.0 } else { w + 90.0 };
        egui::ScrollArea::vertical()
            .id_salt("aur-albums")
            .show_rows(ui, h, entries.len().div_ceil(cols), |ui, range| {
                for row in range {
                    ui.horizontal(|ui| {
                        for col in 0..cols {
                            let i = row * cols + col;
                            if i >= entries.len() {
                                break;
                            }
                            let entry = &entries[i];
                            let info =
                                self.album_info(ui.ctx(), &entry.artist, &entry.album, entry.id);
                            card(ui, |ui| {
                                ui.set_width(w - 38.0);
                                let mut render = |ui: &mut egui::Ui| {
                                    let side = if list_view { 68.0 } else { w - 38.0 };
                                    let (rect, response) = ui.allocate_exact_size(
                                        egui::vec2(side, side),
                                        egui::Sense::click(),
                                    );
                                    self.paint_album_cover(
                                        ui,
                                        rect,
                                        &entry.artist,
                                        &entry.album,
                                        entry.songs.first(),
                                        12.0,
                                        egui::Color32::WHITE,
                                    );
                                    if response.clicked() {
                                        self.view =
                                            View::Album(entry.artist.clone(), entry.album.clone());
                                    }
                                };
                                if list_view {
                                    ui.horizontal(|ui| {
                                        render(ui);
                                        ui.vertical(|ui| {
                                            ui.label(&entry.album);
                                            ui.label(
                                                egui::RichText::new(&entry.artist)
                                                    .color(colors().muted),
                                            );
                                        });
                                    });
                                } else {
                                    render(ui);
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&entry.album).size(17.0),
                                        )
                                        .truncate(),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&entry.artist)
                                                .small()
                                                .color(colors().body),
                                        )
                                        .truncate(),
                                    );
                                    ui.label(
                                        egui::RichText::new(Self::album_info_line(
                                            info.as_ref(),
                                            entry.songs.len(),
                                        ))
                                        .small()
                                        .color(colors().muted),
                                    );
                                }
                            });
                        }
                    });
                }
            });
    }

    fn aur_album(
        &mut self,
        ui: &mut egui::Ui,
        artist: &str,
        album: &str,
        current: Option<PathBuf>,
    ) {
        if ui.button("‹ Álbumes").clicked() {
            self.view = View::Albumes;
        }
        let entry = self
            .album_entries()
            .into_iter()
            .find(|e| e.artist == artist && e.album == album);
        let (songs, id) = entry
            .map(|entry| (entry.songs, entry.id))
            .unwrap_or_default();
        let info = self.album_info(ui.ctx(), artist, album, id);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let side = if ui.available_width() > 700.0 {
                180.0
            } else {
                120.0
            };
            let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
            self.paint_album_cover(
                ui,
                rect,
                artist,
                album,
                songs.first(),
                16.0,
                egui::Color32::WHITE,
            );
            ui.vertical(|ui| {
                ui.label(egui::RichText::new("ÁLBUM").small().color(colors().muted));
                ui.add(egui::Label::new(egui::RichText::new(album).size(32.0)).truncate());
                if ui.link(artist).clicked() {
                    self.view = View::Artista(artist.into());
                }
                ui.label(
                    egui::RichText::new(Self::album_info_line(info.as_ref(), songs.len()))
                        .color(colors().body),
                );
                ui.horizontal(|ui| {
                    if primary(ui, "Reproducir") {
                        self.play_list(songs.clone(), 0);
                    }
                    if ui.button("Guardar playlist").clicked() {
                        let name = format!("{artist} - {album}");
                        if !self.playlists.contains(&name) {
                            save_playlist(
                                &name,
                                &songs.iter().map(|p| file_name(p)).collect::<Vec<_>>(),
                            );
                            self.refresh_playlists();
                        }
                        self.view = View::Playlist(name);
                    }
                });
            });
        });
        ui.add_space(20.0);
        self.aur_rows(ui, songs, current.as_deref(), false);
    }

    fn aur_expanded(
        &mut self,
        ui: &mut egui::Ui,
        current: Option<PathBuf>,
        now: &str,
        playing: bool,
        lyrics: bool,
    ) {
        let area = ui.available_rect_before_wrap();
        self.aur_ambient_cover(ui, current.as_deref());
        let elapsed = self.aur.entered.elapsed().as_secs_f32();
        let t = (elapsed / 0.24).clamp(0.0, 1.0);
        let offset = if lyrics {
            (1.0 - t).powi(3) * area.height()
        } else {
            0.0
        };
        let mut child =
            ui.new_child(egui::UiBuilder::new().max_rect(area.translate(egui::vec2(0.0, offset))));
        child.set_clip_rect(area);
        self.aur_expanded_content(&mut child, current, now, playing, lyrics);
        if offset > 0.0 {
            ui.ctx().request_repaint();
        }
        ui.allocate_space(area.size());
    }

    fn aur_track_details(&self, current: Option<&Path>, now: &str) -> TrackDetails {
        let (live_artist, live_title) = split_now(now);
        let artist = if live_artist.is_empty() {
            current.map(|p| self.subtitle_for(p)).unwrap_or_default()
        } else {
            live_artist
        };
        let title = if live_title.is_empty() {
            current
                .map(song_name)
                .unwrap_or_else(|| "Nada sonando".into())
        } else {
            live_title
        };
        let title = title
            .strip_prefix(&format!("{artist} - "))
            .unwrap_or(&title)
            .to_string();
        let live_album = self.now_album.lock().unwrap().clone();
        let album = if !live_album.trim().is_empty() {
            live_album
        } else {
            current
                .and_then(|p| self.metadata.lock().unwrap().get(p).map(|m| m.1.clone()))
                .filter(|a| !a.is_empty() && a != "Sencillos")
                .unwrap_or_else(|| "Sin álbum identificado".into())
        };
        let length = *self.length.lock().unwrap();
        TrackDetails {
            title,
            artist: if artist.is_empty() {
                "Artista sin identificar".into()
            } else {
                artist
            },
            album,
            duration: if length > 0.0 {
                fmt_clock(length)
            } else {
                "—".into()
            },
        }
    }

    fn aur_ambient_cover(&mut self, ui: &mut egui::Ui, current: Option<&Path>) {
        let area = ui.max_rect().expand(24.0);
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, colors().bg);
        let instrumental = self
            .lyrics_status
            .lock()
            .map(|s| super::needs_instrumental_video_status(&s))
            .unwrap_or(false);
        // Instrumentales: portada nítida y clara. Con letra: fondo ambiental actual.
        let texture = if instrumental {
            current.and_then(|path| self.cover(ui.ctx(), path))
        } else {
            current.and_then(|path| self.background_cover(ui.ctx(), path, ""))
        };
        if let Some(texture) = texture {
            painter.image(
                texture.id(),
                area,
                cover_uv_for_texture(texture.size_vec2(), area.size(), 0.5),
                if instrumental {
                    egui::Color32::WHITE
                } else {
                    egui::Color32::from_white_alpha(185)
                },
            );
            if instrumental {
                painter.rect_filled(area, 0.0, egui::Color32::from_black_alpha(145));
            }
        }
    }

    fn aur_expanded_content(
        &mut self,
        ui: &mut egui::Ui,
        current: Option<PathBuf>,
        now: &str,
        playing: bool,
        lyrics: bool,
    ) {
        let details = self.aur_track_details(current.as_deref(), now);
        let no_lyrics = self
            .lyrics_status
            .lock()
            .map(|s| super::needs_instrumental_video_status(&s))
            .unwrap_or(false);
        ui.horizontal(|ui| {
            if ui.button("⌄ Volver").clicked() {
                self.view = View::Musica;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if lyrics {
                    format!("LETRA · {}", self.lyrics_status.lock().unwrap())
                } else {
                    "REPRODUCTOR".into()
                };
                ui.label(egui::RichText::new(label).small().color(if no_lyrics {
                    egui::Color32::LIGHT_GRAY
                } else {
                    colors().body
                }));
            });
        });
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(50.0, 50.0), egui::Sense::click());
            self.aur_cover(ui, rect, current.as_deref(), "AUR");
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Reproductor")
                .clicked()
            {
                self.open_player();
            }
            ui.vertical(|ui| {
                ui.add(egui::Label::new(egui::RichText::new(&details.title).size(20.0)).truncate());
                ui.label(egui::RichText::new(&details.artist).color(if no_lyrics {
                    egui::Color32::LIGHT_GRAY
                } else {
                    colors().muted
                }));
            });
            if let Some(path) = current.as_deref() {
                self.aur_like(ui, path);
            }
        });
        ui.add_space(24.0);
        if lyrics {
            let status = self
                .lyrics_status
                .lock()
                .map(|s| s.clone())
                .unwrap_or_default();
            if super::needs_instrumental_video_status(&status) {
                self.aur_instrumental_video(ui, &details, &status);
            } else {
                self.aur_lyrics(ui, playing, false);
            }
        } else {
            self.aur_player_with_lyrics(ui, current.as_deref(), &details, playing);
        }
    }

    fn aur_instrumental_video(&mut self, ui: &mut egui::Ui, details: &TrackDetails, status: &str) {
        let area = ui.available_rect_before_wrap();
        let panel = egui::Frame::none()
            .fill(egui::Color32::from_rgba_unmultiplied(12, 10, 13, 220))
            .rounding(18.0)
            .inner_margin(20.0);
        panel.show(ui, |ui| {
            ui.set_width((area.width() - 40.0).max(0.0));
            ui.label(
                egui::RichText::new("SIN LETRA")
                    .small()
                    .color(colors().yellow),
            );
            ui.label(egui::RichText::new(status).color(egui::Color32::LIGHT_GRAY));
            ui.horizontal(|ui| {
                if !self.video.running()
                    && self.video_download.is_none()
                    && ui.button("Reintentar video").clicked()
                {
                    self.video_key.clear();
                }
                if status.starts_with("No disponible")
                    && ui.button("Volver a buscar letra").clicked()
                {
                    self.lyrics_force_next = true;
                    self.lyrics_key.clear();
                }
            });
            ui.add_space(12.0);
            let available = ui.available_size();
            let video_size = video_size(egui::vec2(available.x, (available.y - 125.0).max(0.0)));
            ui.vertical_centered(|ui| {
                let (video_rect, _) = ui.allocate_exact_size(video_size, egui::Sense::hover());
                self.video.paint(ui, video_rect);
                if !self.video.running() {
                    ui.painter().text(
                        video_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        &self.video_status,
                        egui::FontId::proportional(16.0),
                        egui::Color32::WHITE,
                    );
                }
            });
            ui.add_space(16.0);
            ui.label(
                egui::RichText::new(&details.title)
                    .size(24.0)
                    .strong()
                    .color(egui::Color32::WHITE),
            );
            ui.label(
                egui::RichText::new(&details.artist)
                    .size(16.0)
                    .color(egui::Color32::LIGHT_GRAY),
            );
            ui.label(
                egui::RichText::new(format!("Álbum · {}", details.album))
                    .size(13.0)
                    .color(egui::Color32::LIGHT_GRAY),
            );
        });
        ui.allocate_space(area.size());
    }

    fn aur_disc_details(
        &mut self,
        ui: &mut egui::Ui,
        current: Option<&Path>,
        details: &TrackDetails,
        playing: bool,
    ) {
        let area = ui.available_rect_before_wrap();
        let width = area
            .width()
            .min(((area.height() - 128.0).max(96.0) / 0.74).min(520.0));
        let height = width * 0.74 + 128.0;
        let group = egui::Rect::from_center_size(area.center(), egui::vec2(area.width(), height));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(group)
                .id_salt("aur-disc-details"),
        );
        child.set_clip_rect(area.intersect(ui.clip_rect()));
        child.spacing_mut().item_spacing.y = 6.0;
        child.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
            self.draw_turntable(ui, current, playing, width, false);
            ui.add_space(10.0);
            ui.add(
                egui::Label::new(egui::RichText::new(&details.title).size(23.0).strong())
                    .truncate(),
            )
            .on_hover_text(&details.title);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(&details.artist)
                        .size(16.0)
                        .color(colors().body),
                )
                .truncate(),
            )
            .on_hover_text(&details.artist);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!("Álbum · {}", details.album))
                        .size(13.0)
                        .color(colors().body),
                )
                .truncate(),
            )
            .on_hover_text(&details.album);
            ui.label(
                egui::RichText::new(format!("Duración · {}", details.duration))
                    .size(12.0)
                    .color(colors().muted),
            );
        });
    }

    fn aur_player_with_lyrics(
        &mut self,
        ui: &mut egui::Ui,
        current: Option<&Path>,
        details: &TrackDetails,
        playing: bool,
    ) {
        let area = ui.available_rect_before_wrap();
        if let Some((left, right)) = player_columns(area) {
            let mut disc = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(left)
                    .id_salt("aur-player-disc"),
            );
            self.aur_disc_details(&mut disc, current, details, playing);
            let mut text = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(right)
                    .id_salt("aur-player-lyrics"),
            );
            text.set_clip_rect(right.intersect(ui.clip_rect()));
            text.label(
                egui::RichText::new(format!("LETRA · {}", self.lyrics_status.lock().unwrap()))
                    .small()
                    .color(colors().body),
            );
            text.add_space(12.0);
            self.aur_lyrics(&mut text, playing, true);
            ui.allocate_space(area.size());
        } else {
            // Con poca altura o anchura se conserva todo mediante scroll.
            egui::ScrollArea::vertical()
                .id_salt("aur-player-stacked")
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    let width = ui.available_width();
                    let height = width.min(320.0) * 0.74 + 128.0;
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
                    let mut disc = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rect)
                            .id_salt("aur-player-disc-stacked"),
                    );
                    self.aur_disc_details(&mut disc, current, details, playing);
                    ui.add_space(24.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "LETRA · {}",
                            self.lyrics_status.lock().unwrap()
                        ))
                        .small()
                        .color(colors().body),
                    );
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(width, 340.0), egui::Sense::hover());
                    let mut text = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rect)
                            .id_salt("aur-player-lyrics-stacked"),
                    );
                    text.set_clip_rect(rect.intersect(ui.clip_rect()));
                    self.aur_lyrics(&mut text, playing, true);
                });
        }
    }

    fn aur_lyrics(&mut self, ui: &mut egui::Ui, playing: bool, compact: bool) {
        let timed = self.synced_lyrics.lock().unwrap().clone();
        if timed.is_empty() {
            let value = self.lyrics.lock().unwrap().clone();
            if !value.starts_with("Buscando") && ui.button("Volver a buscar").clicked() {
                self.lyrics_force_next = true;
                self.lyrics_key.clear();
            }
            egui::ScrollArea::vertical()
                .id_salt(("aur-plain-lyrics", compact))
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(value)
                            .size(if compact { 23.0 } else { 30.0 })
                            .color(colors().body),
                    );
                });
            return;
        }
        let area = ui.available_rect_before_wrap();
        let width = area.width().min(if compact { 860.0 } else { 1020.0 });
        let inset = if compact { 16.0 } else { 30.0 };
        let x = area.center().x - width / 2.0 + inset;
        let position = self.estimated_pos(playing);
        let active_line = timed.iter().rposition(|(at, _)| *at <= position);
        let current_line = active_line.unwrap_or(0);
        let smooth = ui.ctx().animate_value_with_time(
            egui::Id::new(("aur-sync", compact, &self.lyrics_key)),
            current_line as f32,
            0.35,
        );
        let size = if compact {
            (width / 14.0).clamp(24.0, 38.0)
        } else {
            (width / 17.0).clamp(28.0, 60.0)
        };
        let painter = ui.painter_at(area);
        if self.aur.lyrics_layout.as_ref().is_none_or(|l| {
            !Arc::ptr_eq(&l.lines, &timed) || (l.width - width).abs() > 0.5 || l.size != size
        }) {
            let mut tops = Vec::new();
            let mut galleys = Vec::new();
            let mut offset = 0.0;
            for (_, text) in timed.iter() {
                let galley = painter.layout(
                    if text.is_empty() {
                        " ".into()
                    } else {
                        text.clone()
                    },
                    egui::FontId::new(size, egui::FontFamily::Name("strong".into())),
                    egui::Color32::WHITE,
                    (width - inset * 2.0).max(40.0),
                );
                tops.push(offset);
                offset += galley.size().y + if compact { 22.0 } else { 30.0 };
                galleys.push(galley);
            }
            self.aur.lyrics_layout = Some(LyricsLayout {
                lines: timed.clone(),
                width,
                size,
                tops,
                galleys,
            });
        }
        let layout = self.aur.lyrics_layout.as_ref().unwrap();
        let tops = &layout.tops;
        let galleys = &layout.galleys;
        let lo = (smooth.floor().max(0.0) as usize).min(tops.len() - 1);
        let hi = (lo + 1).min(tops.len() - 1);
        let center = |i: usize| tops[i] + galleys[i].size().y / 2.0;
        let anchor = center(lo) + (center(hi) - center(lo)) * smooth.fract();
        for (i, galley) in galleys.iter().enumerate() {
            let y = area.center().y + tops[i] - anchor;
            if y + galley.size().y < area.top() || y > area.bottom() {
                continue;
            }
            painter.galley_with_override_text_color(
                egui::pos2(x, y),
                galley.clone(),
                if active_line == Some(i) {
                    colors().ink
                } else {
                    colors()
                        .ink
                        .lerp_to_gamma(colors().bg, if colors().dark { 0.50 } else { 0.65 })
                },
            );
            if active_line == Some(i) {
                painter.rect_filled(
                    egui::Rect::from_min_size(
                        egui::pos2(x - 13.0, y + 6.0),
                        egui::vec2(3.0, (galley.size().y - 12.0).max(2.0)),
                    ),
                    1.5,
                    colors().yellow,
                );
            }
        }
        ui.allocate_space(area.size());
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    #[test]
    fn video_preserves_aspect_ratio_with_limited_height() {
        for (width, height) in [(960.0, 200.0), (480.0, 500.0), (1920.0, 1080.0)] {
            let size = video_size(egui::vec2(width, height));
            assert!(size.x <= width && size.y <= height && size.x <= 960.0);
            assert!((size.x / size.y - 16.0 / 9.0).abs() < 0.0001);
        }
    }
    #[test]
    fn player_panels_fit_without_overlapping_at_desktop_sizes() {
        for (width, height) in [
            (700.0, 240.0),
            (712.0, 270.0),
            (885.0, 650.0),
            (1810.0, 650.0),
            (3600.0, 1200.0),
        ] {
            let area =
                egui::Rect::from_min_size(egui::pos2(24.0, 160.0), egui::vec2(width, height));
            let (disc, lyrics) = player_columns(area).unwrap();
            assert!(area.contains_rect(disc) && area.contains_rect(lyrics));
            assert!(lyrics.left() - disc.right() >= 32.0);
            assert!(lyrics.width() >= 350.0);
        }
    }
    #[test]
    fn small_windows_use_scroll_instead_of_overlapping() {
        for (width, height) in [(650.0, 500.0), (885.0, 230.0), (480.0, 270.0)] {
            assert!(player_columns(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, height)
            ))
            .is_none());
        }
    }
}
