//! Inicio. El fondo de color usa una sola textura pequeña por tema.
use super::*;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};

struct Banner {
    area: Rect,
    cover: Rect,
    left: f32,
    text_width: f32,
}

impl Banner {
    fn layout(area: Rect) -> Self {
        let width = area.width();
        let side = (width * 0.26).min(area.height() - 52.);
        let inset = (width * 0.105).min(160.);
        let cover = Rect::from_center_size(
            area.right_center() - vec2(inset + side / 2., 0.),
            vec2(side, side),
        );
        let left = area.left() + (width * 0.046).clamp(20., 62.);
        Self {
            area,
            cover,
            left,
            text_width: cover.left() - left - 24.,
        }
    }

    fn backdrop(&self, ui: &Ui, hue: Color32) {
        let area = self.area;
        let key = egui::Id::new("layer-banner-gradient");
        let saved = ui
            .ctx()
            .data(|d| d.get_temp::<(Color32, egui::TextureHandle)>(key));
        let gradient = match saved {
            Some((color, tex)) if color == hue => tex,
            _ => {
                let mut image = egui::ColorImage::new([64, 24], Color32::BLACK);
                for (i, pixel) in image.pixels.iter_mut().enumerate() {
                    let x = (i % 64) as f32 / 63.;
                    let y = (i / 64) as f32 / 23.;
                    let glow =
                        (1. - ((x - 0.87).powi(2) * 2.1 + (y - 0.25).powi(2) * 0.26)).max(0.);
                    let light = 0.09 + 0.64 * glow.powi(2);
                    *pixel = Color32::from_rgb(13, 15, 25)
                        .lerp_to_gamma(hue, light.min(0.24 + 1.8 * (x - 0.57).max(0.)));
                }
                let tex =
                    ui.ctx()
                        .load_texture("layer-gradient", image, egui::TextureOptions::LINEAR);
                ui.ctx()
                    .data_mut(|d| d.insert_temp(key, (hue, tex.clone())));
                tex
            }
        };
        egui::Image::new((gradient.id(), area.size()))
            .rounding(22.)
            .paint_at(ui, area);
        let p = ui.painter_at(area);
        // Surcos detrás de la carátula. El margen izquierdo se reserva al texto.
        let line_color = hue.lerp_to_gamma(Color32::WHITE, 0.4);
        let center = self.cover.center();
        let distance = (center.x - self.left - 329.).min(area.width() * 0.38);
        let radius = self.cover.width() * 0.77;
        if distance > radius {
            for i in 0..22 {
                let t = i as f32 / 22.;
                let r = radius + (distance - radius) * t;
                let line = line_color.gamma_multiply(0.20 * (1. - t));
                p.circle_stroke(center, r, Stroke::new(1.1_f32, line));
            }
        }
        for i in (1..=2).rev() {
            let k = i as f32;
            let sheet = self
                .cover
                .shrink(self.cover.width() * 0.04 * k)
                .translate(vec2(self.cover.width() * 0.15 * k, 0.));
            p.rect_filled(
                sheet,
                14.,
                hue.lerp_to_gamma(Color32::WHITE, 0.2)
                    .gamma_multiply(0.52 / k),
            );
        }
        p.rect_filled(
            self.cover.translate(vec2(0., 5.)).expand(2.),
            16.,
            Color32::from_black_alpha(32),
        );
    }
}

fn heading_link(ui: &mut Ui, title: &str) -> bool {
    ui.add_space(14.);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).font(semibold(23.)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(
                egui::Button::new(
                    egui::RichText::new("Ver todo  ›")
                        .font(semibold(13.))
                        .color(colors().body),
                )
                .frame(false),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        })
        .inner
    })
    .inner
}

fn banner_title(painter: &egui::Painter, title: &str, banner: &Banner) -> Arc<egui::Galley> {
    let height = banner.area.height();
    let size = (banner.area.width() * 0.05)
        .clamp(28., 46.)
        .min(height * 0.20);
    let width = banner.text_width;
    let one = single_line(painter, title, semibold(size), Color32::WHITE, width);
    if !one.elided {
        return one;
    }
    // Medir los glifos reales para los nombres largos, también en japonés.
    let two_lines = |size| {
        let mut job =
            egui::text::LayoutJob::simple_singleline(title.into(), semibold(size), Color32::WHITE);
        job.wrap = egui::text::TextWrapping::wrap_at_width(width);
        job.wrap.max_rows = 2;
        painter.layout_job(job)
    };
    let normal = two_lines((height * 0.126).min(size));
    if normal.elided {
        // Conservar el tamaño original si ni siquiera a 18 px cabe completo.
        let small = two_lines(18.);
        if !small.elided {
            return small;
        }
    }
    normal
}

fn banner_artist(painter: &egui::Painter, artist: &str, banner: &Banner) -> Arc<egui::Galley> {
    let line = |size| {
        single_line(
            painter,
            artist,
            FontId::proportional(size),
            Color32::from_white_alpha(235),
            banner.text_width,
        )
    };
    let normal = line(if banner.area.width() > 780. { 19. } else { 16. });
    if normal.elided {
        let small = line(14.);
        if !small.elided {
            return small;
        }
    }
    normal
}

fn banner_height(width: f32) -> f32 {
    (width * 0.20).clamp(178., 228.)
}

fn tile_layout(width: f32) -> (usize, f32) {
    let count = (((width + 16.) / 170.).floor() as usize).clamp(3, 8);
    (
        count,
        ((width + 16.) / count as f32 - 16.).min(210.).floor(),
    )
}

impl Player {
    pub(crate) fn toggle_playback(&mut self, _current: Option<&Path>) {
        if self.mixer.loading && self.online.stream.is_some() {
            self.pause_queue("Conexión cancelada.");
        } else if self.mixer.active {
            self.audio_cmd(vec!["cycle".into(), "pause".into()]);
        } else if self.online.stream.is_some() && self.mixer.online_hold.is_some() {
            self.mixer.open = true;
        } else if self.mixer.current().is_some() {
            self.start_current(self.saved_pos, false);
        } else if !self.mixer.queue.tracks.is_empty() {
            self.advance(1, false);
        } else {
            self.play_first(self.songs.clone());
        }
    }

    fn home_banner(&mut self, ui: &mut Ui, current: Option<&Path>, now: &str, playing: bool) {
        let width = ui.available_width();
        let height = banner_height(width);
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let b = Banner::layout(rect);
        let streaming = self.online.stream.is_some();
        let empty = self.songs.is_empty() && current.is_none() && !streaming;
        let art = current
            .or_else(|| {
                if streaming {
                    None
                } else {
                    self.aur.recent.first().map(PathBuf::as_path)
                }
            })
            .map(Path::to_owned);
        let tint = art
            .as_deref()
            .and_then(|path| self.covers.get(path))
            .and_then(|c| c.tint)
            .unwrap_or(Color32::from_rgb(130, 143, 182));
        b.backdrop(ui, tint);
        let details = self.aur_track_details(current, now);
        self.aur_live_cover(ui, b.cover, art.as_deref(), &details.title, "banner");
        let (status, title, artist) = if empty {
            (
                "LAYER",
                "Tu música empieza aquí".into(),
                if self.aur.offline {
                    "Agrega tus MP3 desde Descargas"
                } else {
                    "Busca una canción o un artista en YouTube"
                }
                .into(),
            )
        } else if let Some(s) = &self.online.stream {
            (
                if s.ready {
                    "EN LÍNEA"
                } else if self.mixer.loading && s.slow() {
                    "CONEXIÓN LENTA"
                } else if self.mixer.loading {
                    "CONECTANDO…"
                } else {
                    "COLA EN PAUSA"
                },
                details.title,
                details.artist,
            )
        } else if current.is_none() {
            (
                "TU BIBLIOTECA",
                "Tu música".into(),
                format!("{} canciones", self.songs.len()),
            )
        } else {
            (
                if playing { "SONANDO AHORA" } else { "EN PAUSA" },
                details.title,
                details.artist,
            )
        };
        let p = ui.painter_at(rect);
        let tint = tint.lerp_to_gamma(Color32::WHITE, 0.64);
        let top = rect.top() + height * 0.125;
        let phase = if playing {
            self.estimated_pos(true) * 4.
        } else {
            0.
        };
        for i in 0..5 {
            let x = i as f32;
            let h = 10. + 6. * (phase + x * 1.7).sin();
            p.rect_filled(
                Rect::from_center_size(pos2(b.left + 2. + x * 4.5, top), vec2(2.7, h)),
                1.4,
                tint,
            );
        }
        p.text(
            pos2(b.left + 32., top),
            Align2::LEFT_CENTER,
            status,
            semibold(12.),
            tint,
        );
        let label = banner_title(&p, &title, &b);
        let origin = pos2(b.left, rect.top() + height * 0.355 - label.size().y / 2.);
        ui.interact(
            Rect::from_min_size(origin, label.size()),
            ui.id().with("home-title"),
            Sense::hover(),
        )
        .on_hover_text(title);
        p.galley(origin, label, Color32::WHITE);
        let sub = banner_artist(&p, &artist, &b);
        let origin = pos2(b.left, rect.top() + height * 0.58 - sub.size().y / 2.);
        if sub.elided {
            ui.interact(
                Rect::from_min_size(origin, sub.size()),
                ui.id().with("home-artist"),
                Sense::hover(),
            )
            .on_hover_text(artist);
        }
        p.galley(origin, sub, Color32::WHITE);

        let button = Rect::from_min_size(
            pos2(b.left, rect.bottom() - height * 0.17 - 21.),
            vec2(142., 42.),
        );
        let connecting = streaming && self.mixer.loading;
        let action = if empty {
            if self.aur.offline {
                "Descargas"
            } else {
                "Buscar en línea"
            }
        } else if connecting {
            "Cancelar"
        } else if streaming && self.mixer.online_hold.is_some() && !self.mixer.active {
            "Ver cola"
        } else if playing {
            "Pausar"
        } else {
            "Reproducir"
        };
        let play = ui
            .interact(button, ui.id().with("home-play"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let fill = if play.hovered() {
            accent().lerp_to_gamma(colors().on_accent, 0.08)
        } else {
            accent()
        };
        p.rect_filled(button, 21., fill);
        let fg = colors().on_accent;
        if !empty {
            draw_icon(
                &p,
                if playing || connecting {
                    Icon::Pause
                } else {
                    Icon::Play
                },
                button.left_center() + vec2(26., 0.),
                7.,
                fg,
            );
        }
        p.text(
            button.center() + vec2(if empty { 0. } else { 11. }, 0.),
            Align2::CENTER_CENTER,
            action,
            semibold(14.),
            fg,
        );
        if play.clicked() {
            if empty {
                self.view = if self.aur.offline {
                    View::Descargas
                } else {
                    View::EnLinea
                };
                self.filter = self.online.query.clone();
            } else {
                self.toggle_playback(current);
            }
        }
        if current.is_some() || streaming {
            let open = ui
                .interact(b.cover, ui.id().with("home-cover"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Abrir reproductor");
            let expand = Rect::from_min_size(
                button.right_top() + vec2(12., 0.),
                vec2(if b.text_width >= 318. { 158. } else { 104. }, 42.),
            );
            let more = ui
                .interact(expand, ui.id().with("open-player"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            p.rect_filled(
                expand,
                21.,
                Color32::from_white_alpha(if more.hovered() { 33 } else { 8 }),
            );
            p.rect_stroke(
                expand,
                21.,
                Stroke::new(1.0_f32, Color32::from_white_alpha(86)),
            );
            p.text(
                expand.center(),
                Align2::CENTER_CENTER,
                if b.text_width >= 318. {
                    "Abrir reproductor"
                } else {
                    "Ver más"
                },
                semibold(14.),
                Color32::WHITE,
            );
            if open.clicked() || more.clicked() {
                self.open_player();
            }
        }
    }

    fn favorites_strip(&mut self, ui: &mut Ui, current: Option<&Path>, playing: bool) {
        let music = music_dir();
        let mut favorites: Vec<_> = self
            .aur
            .favorites
            .iter()
            .map(|name| music.join(name))
            .filter(|path| self.songs.binary_search(path).is_ok())
            .collect();
        if favorites.is_empty() {
            return;
        }
        favorites.sort();
        if heading_link(ui, "Me gusta") {
            self.open_library_filter(5);
        }
        let (count, side) = tile_layout(ui.available_width());
        let mut selected = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.;
            for (index, path) in favorites.iter().take(count).enumerate() {
                let (rect, response) =
                    ui.allocate_exact_size(vec2(side, side + 74.), Sense::click());
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                let active = current == Some(path.as_path());
                let art = Rect::from_min_size(rect.min, vec2(side, side));
                let t = motion::toggle(
                    ui.ctx(),
                    response.id.with("play"),
                    response.hovered() || active,
                    0.14,
                );
                self.aur_cover(ui, art.shrink(2. * t), Some(path), &song_name(path));
                let p = ui.painter_at(rect);
                if t > 0. {
                    let c = art.right_bottom() - vec2(28., 28.);
                    p.circle_filled(c, 19. * t, accent());
                    draw_icon(
                        &p,
                        if active && playing {
                            Icon::Pause
                        } else {
                            Icon::Play
                        },
                        c,
                        7. * t,
                        colors().on_accent,
                    );
                }
                let artist = self.subtitle_for(path);
                let name = song_name(path);
                let title = super::display_title(&name, &artist);
                let mut job = egui::text::LayoutJob::simple_singleline(
                    title.to_owned(),
                    semibold(15.),
                    colors().ink,
                );
                job.wrap = egui::text::TextWrapping::wrap_at_width(side);
                job.wrap.max_rows = 2;
                let label = p.layout_job(job);
                let offset = label.size().y + 14.;
                p.galley(art.left_bottom() + vec2(0., 9.), label, colors().ink);
                let credit =
                    single_line(&p, &artist, FontId::proportional(14.), colors().body, side);
                p.galley(art.left_bottom() + vec2(0., offset), credit, colors().body);
                if response.on_hover_text(name).clicked() {
                    if active {
                        self.toggle_playback(current);
                    } else {
                        selected = Some(index);
                    }
                }
            }
        });
        if let Some(index) = selected {
            self.play_list(favorites, index);
        }
    }

    /// Con la biblioteca vacía, tres atajos para empezar.
    fn first_steps(&mut self, ui: &mut Ui) {
        ui.add_space(18.);
        ui.label(egui::RichText::new("Empieza por aquí").font(semibold(21.)));
        ui.add_space(4.);
        let width = ((ui.available_width() - 32.) / 3.).max(120.);
        let mut chosen = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.;
            for (i, (title, text)) in [
                ("Escucha en línea", "Busca cualquier canción en YouTube."),
                ("Agrega tu música", "Descarga o copia tus MP3."),
                ("Mira el tutorial", "Conoce todo en un minuto."),
            ]
            .into_iter()
            .enumerate()
            {
                let (rect, response) = ui.allocate_exact_size(vec2(width, 112.), Sense::click());
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                let c = colors();
                let p = ui.painter_at(rect.expand(1.));
                let hover = ui
                    .ctx()
                    .animate_bool_with_time(response.id, response.hovered(), 0.13);
                p.rect(
                    rect,
                    16.,
                    c.white.lerp_to_gamma(accent(), hover * 0.12),
                    Stroke::new(1.0_f32, c.border.lerp_to_gamma(accent(), hover)),
                );
                let badge = rect.min + vec2(32., 32.);
                p.circle_filled(badge, 14., accent());
                p.text(
                    badge,
                    Align2::CENTER_CENTER,
                    i + 1,
                    semibold(13.),
                    c.on_accent,
                );
                for (y, value, font, color) in [
                    (66., title, semibold(15.), c.ink),
                    (89., text, FontId::proportional(13.), c.body),
                ] {
                    let line = single_line(&p, value, font, color, width - 36.);
                    let at = rect.min + vec2(18., y - line.size().y / 2.);
                    p.galley(at, line, color);
                }
                if response.clicked() {
                    chosen = Some(i);
                }
            }
        });
        match chosen {
            Some(0) if !self.aur.offline => self.view = View::EnLinea,
            Some(0 | 1) => self.view = View::Descargas,
            Some(_) => self.start_tour(),
            None => {}
        }
    }

    pub(super) fn aur_home(
        &mut self,
        ui: &mut Ui,
        current: Option<&Path>,
        now: &str,
        playing: bool,
    ) {
        if !self.filter.trim().is_empty() {
            let key = self.filter.trim().to_lowercase();
            let tracks: Vec<_> = self
                .songs
                .iter()
                .filter(|p| {
                    song_name(p).to_lowercase().contains(&key)
                        || self.subtitle_for(p).to_lowercase().contains(&key)
                })
                .cloned()
                .collect();
            heading(
                ui,
                "Tu búsqueda",
                if tracks.is_empty() {
                    "No encontramos canciones con ese nombre."
                } else {
                    ""
                },
            );
            if tracks.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    if !self.aur.offline && primary(ui, "Buscar en línea") {
                        self.online_search(ui.ctx());
                    }
                    if !self.aur.offline && ui.button("Buscar en Descargas").clicked() {
                        self.downloader.prepare_query(self.filter.trim());
                        self.filter.clear();
                        self.view = View::Descargas;
                    }
                });
            } else {
                self.aur_rows(ui, tracks, current, false);
            }
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("aur-home")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                // Dejar espacio junto al borde para la barra de desplazamiento.
                ui.set_width((ui.available_width() - 10.).max(1.));
                self.home_banner(ui, current, now, playing);
                self.favorites_strip(ui, current, playing);
                if self.aur.recent.is_empty() {
                    self.first_steps(ui);
                    return;
                }
                ui.separator();
                if heading_link(ui, "Añadido recientemente") {
                    self.aur.recent_order = true;
                    self.open_library_filter(0);
                }
                let recent: Vec<_> = self.aur.recent.iter().take(5).cloned().collect();
                for path in recent {
                    let sub = self.subtitle_for(&path);
                    let out =
                        self.song_row(ui, &path, &sub, current == Some(path.as_path()), false);
                    if self.apply_row(&path, out) {
                        if let Some(i) = self.songs.iter().position(|p| p == &path) {
                            self.play_list(self.songs.clone(), i);
                        }
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_titles_stay_between_status_and_artist() {
        let ctx = egui::Context::default();
        configure_fonts(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let p = ctx.debug_painter();
            for width in [460., 620., 800., 1460., 1650.] {
                let height = banner_height(width);
                let b = Banner::layout(Rect::from_min_size(pos2(0., 0.), vec2(width, height)));
                for title in [
                    "Honeypie",
                    "Is There Any Remover (feat. Nadiv Gicheru & Triangle Youth Movement)",
                    &"音楽".repeat(95),
                ] {
                    let label = banner_title(&p, title, &b);
                    assert!(label.rows.len() <= 2);
                    assert!(label.size().x <= b.text_width + 1.);
                    assert!(label.size().y <= height * 0.34);
                    if width >= 620. && title.is_ascii() {
                        assert!(!label.elided, "truncated at {width} px");
                    }
                }
                if width >= 620. {
                    let artist = banner_artist(
                        &p,
                        "Kiya Shahidi, Nadiv Gicheru, Triangle Youth Movement",
                        &b,
                    );
                    assert!(!artist.elided, "artist truncated at {width} px");
                }
            }
        });
    }

    #[test]
    fn banner_and_tiles_fit_at_small_and_wide_sizes() {
        for width in [460., 510., 642., 780., 1024., 1550., 2230.] {
            let rect = Rect::from_min_size(pos2(20., 45.), vec2(width, banner_height(width)));
            let b = Banner::layout(rect);
            let actions = if b.text_width >= 318. { 312. } else { 258. };
            assert!(b.left + actions + 12. < b.cover.left(), "{width}");
            assert!(rect.contains_rect(b.cover));
            let (n, side) = tile_layout(width);
            assert!(side >= 120.);
            assert!(n as f32 * (side + 16.) - 16. <= width);
        }
    }
}
