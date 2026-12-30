//! Navegación principal y búsqueda de la biblioteca local.
use super::*;
use egui::{pos2, vec2, Color32, Pos2, Rect, Sense, Stroke, Ui};

#[derive(Clone, Copy)]
enum Symbol {
    Home,
    Library,
    Download,
    Artist,
    Album,
    Playlist,
    Search,
    Add,
    Clear,
    Help,
}

fn symbol(p: &egui::Painter, c: Pos2, kind: Symbol, color: Color32) {
    let stroke = Stroke::new(1.8_f32, color);
    let point = |(x, y)| c + vec2(x, y);
    let line = |points: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            points.iter().copied().map(point).collect(),
            stroke,
        ));
    };
    match kind {
        Symbol::Home => line(&[
            (-8., -2.),
            (0., -9.),
            (8., -2.),
            (8., 8.),
            (3., 8.),
            (3., 1.),
            (-3., 1.),
            (-3., 8.),
            (-8., 8.),
            (-8., -2.),
        ]),
        Symbol::Library => {
            for x in [-8., -3.] {
                line(&[(x, -8.), (x, 8.)]);
            }
            line(&[(2., -7.), (8., 8.)]);
        }
        Symbol::Download => {
            line(&[(0., -9.), (0., 3.)]);
            line(&[(-5., -2.), (0., 3.), (5., -2.)]);
            line(&[(-8., 4.), (-8., 8.), (8., 8.), (8., 4.)]);
        }
        Symbol::Artist => {
            p.circle_stroke(c - vec2(0., 4.), 4.0, stroke);
            line(&[
                (-8., 8.),
                (-8., 6.),
                (-6., 3.),
                (-3., 2.),
                (3., 2.),
                (6., 3.),
                (8., 6.),
                (8., 8.),
            ]);
        }
        Symbol::Album => {
            p.circle_stroke(c, 8.5, stroke);
            p.circle_stroke(c, 2.4, stroke);
        }
        Symbol::Playlist => {
            for y in [-6., 0., 6.] {
                line(&[(-8., y), (if y > 0. { 0. } else { 7. }, y)]);
            }
            p.circle_filled(c + vec2(6., 6.), 2.5, color);
        }
        Symbol::Search => {
            p.circle_stroke(c - vec2(1.5, 1.5), 6.0, stroke);
            line(&[(3., 3.), (8., 8.)]);
        }
        Symbol::Add => {
            line(&[(-7., 0.), (7., 0.)]);
            line(&[(0., -7.), (0., 7.)]);
        }
        Symbol::Clear => {
            line(&[(-5., -5.), (5., 5.)]);
            line(&[(-5., 5.), (5., -5.)]);
        }
        Symbol::Help => {
            p.circle_stroke(c, 9., stroke);
            p.text(c, egui::Align2::CENTER_CENTER, "?", semibold(12.5), color);
        }
    }
}

/// Buscador con forma de cápsula, igual en todas las pantallas.
pub(super) fn search_box(ui: &mut Ui, text: &mut String, hint: &str, width: f32) {
    let width = width.min(ui.available_width());
    let (rect, _) = ui.allocate_exact_size(vec2(width, 38.), Sense::hover());
    let p = colors();
    ui.painter().rect_filled(rect, 19., p.white);
    symbol(
        ui.painter(),
        rect.left_center() + vec2(20., 0.),
        Symbol::Search,
        p.muted,
    );
    let field = Rect::from_min_max(rect.min + vec2(38., 0.), rect.max - vec2(14., 0.));
    let response = ui.put(
        field,
        egui::TextEdit::singleline(text)
            .frame(false)
            .vertical_align(egui::Align::Center)
            .hint_text(egui::RichText::new(hint).color(p.muted)),
    );
    let stroke = if response.has_focus() {
        Stroke::new(1.6_f32, p.accent_bar())
    } else {
        Stroke::new(1.0_f32, p.border)
    };
    ui.painter().rect_stroke(rect, 19., stroke);
    ui.advance_cursor_after_rect(rect);
}

fn brand(ui: &mut Ui, compact: bool, songs: usize) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::click());
    let c = if compact {
        rect.center()
    } else {
        rect.left_center() + vec2(28., 0.)
    };
    let p = ui.painter();
    // Al llegar a una meta, el cuadrito nuevo aparece creciendo.
    let level = ui.ctx().animate_value_with_time(
        egui::Id::new("layer-logo-level"),
        logo::lit(songs) as f32,
        0.7,
    );
    let empty = colors().border.lerp_to_gamma(colors().ink, 0.07);
    logo::paint(p, c, 34., level, accent(), empty);
    super::super::tour::mark(
        ui.ctx(),
        "logo",
        if compact {
            rect
        } else {
            rect.with_max_x(c.x + 120.)
        },
    );
    if !compact {
        p.text(
            c + vec2(28., -1.),
            egui::Align2::LEFT_CENTER,
            "Layer",
            semibold(27.),
            colors().ink,
        );
        let arrow = rect.right_center() - vec2(12., 0.);
        p.add(egui::Shape::line(
            vec![
                arrow + vec2(2., -5.),
                arrow - vec2(3., 0.),
                arrow + vec2(2., 5.),
            ],
            Stroke::new(1.6_f32, colors().muted),
        ));
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!(
            "{}\n{}",
            logo::progress(songs),
            if compact {
                "Clic para abrir el menú"
            } else {
                "Clic para encoger el menú"
            }
        ))
        .clicked()
}

/// Fondo de la opción elegida, con su marca a la izquierda.
fn nav_highlight(rect: Rect) -> [egui::Shape; 2] {
    let p = colors();
    let surface = p
        .white
        .lerp_to_gamma(p.yellow, if p.dark { 0.23 } else { 0.30 });
    let mark = Rect::from_center_size(rect.left_center() + vec2(2., 0.), vec2(3., 19.));
    [
        egui::Shape::rect_filled(rect, 11., surface),
        egui::Shape::rect_filled(mark, 1.5, p.yellow),
    ]
}

/// Dónde quedó la opción elegida del menú fijo en este cuadro.
fn chosen_id() -> egui::Id {
    egui::Id::new("layer-nav-chosen")
}

/// `fixed`: el fondo elegido se desliza entre opciones y lo pinta el menú.
fn nav_item(ui: &mut Ui, label: &str, icon: Option<Symbol>, active: bool, fixed: bool) -> bool {
    let p = colors();
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.13);
    if active && fixed {
        ui.ctx().data_mut(|d| d.insert_temp(chosen_id(), rect));
    } else if active {
        painter.extend(nav_highlight(rect));
    }
    painter.rect_filled(rect, 11., p.ink.gamma_multiply(hover * 0.06));
    let compact = rect.width() < 90.;
    let center = if compact {
        rect.center()
    } else {
        rect.left_center() + vec2(23., 0.)
    };
    let fg = if active || response.hovered() {
        p.ink
    } else {
        p.body
    };
    if let Some(kind) = icon {
        symbol(painter, center, kind, fg);
    } else {
        painter.text(
            center,
            egui::Align2::CENTER_CENTER,
            "♥",
            egui::FontId::proportional(21.),
            if p.dark {
                Color32::from_rgb(255, 134, 164)
            } else {
                Color32::from_rgb(199, 44, 91)
            },
        );
    }
    if compact {
        return response.on_hover_text(label).clicked();
    }
    let font = if active {
        semibold(14.)
    } else {
        egui::FontId::proportional(14.)
    };
    let text = super::single_line(painter, label, font, fg, rect.width() - 52.);
    painter.galley(
        pos2(rect.left() + 44., center.y - text.size().y / 2.),
        text,
        fg,
    );
    response.clicked()
}

impl Player {
    pub(super) fn open_library_filter(&mut self, filter: usize) {
        self.gfilter.clear();
        self.aur.library_filter = filter;
        self.view = View::Biblioteca;
    }

    pub(super) fn navigation(&mut self, ctx: &egui::Context) {
        let wide = ctx.screen_rect().width() >= 1000.;
        // Mantener la elección separada para ventana dividida y pantalla grande.
        let key = egui::Id::new(("layer-nav-compact", wide));
        let compact = ctx.data(|d| d.get_temp::<bool>(key)).unwrap_or(!wide);
        let width = if compact {
            72.
        } else if wide {
            218.
        } else {
            178.
        };
        let width = motion::value(ctx, egui::Id::new("layer-nav-width"), width, 0.16).round();
        egui::SidePanel::left("aur-nav")
            .exact_width(width)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::none()
                    .fill(colors().white)
                    .inner_margin(egui::Margin::symmetric(
                        if wide && !compact { 16. } else { 10. },
                        16.,
                    )),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 5.;
                if brand(ui, compact, self.songs.len()) {
                    ctx.data_mut(|d| d.insert_temp(key, !compact));
                }
                ui.add_space(if ui.available_height() < 500. {
                    6.
                } else {
                    20.
                });
                // El tutorial queda siempre al pie, aunque haya muchas playlists.
                let help = egui::TopBottomPanel::bottom("nav-help")
                    .frame(egui::Frame::none())
                    .show_separator_line(false)
                    .show_inside(ui, |ui| {
                        nav_item(ui, "Tutorial", Some(Symbol::Help), false, false)
                    });
                if help.inner {
                    self.start_tour();
                }
                let liked = self.view == View::Biblioteca && self.aur.library_filter == 5;
                let highlight = [
                    ui.painter().add(egui::Shape::Noop),
                    ui.painter().add(egui::Shape::Noop),
                ];
                ctx.data_mut(|d| d.remove::<Rect>(chosen_id()));
                let top = ui.cursor().min;
                for (label, icon, view) in [
                    ("Inicio", Symbol::Home, View::Musica),
                    ("Biblioteca", Symbol::Library, View::Biblioteca),
                    ("Artistas", Symbol::Artist, View::Artistas),
                    ("Álbumes", Symbol::Album, View::Albumes),
                    ("Descargas", Symbol::Download, View::Descargas),
                ] {
                    let active = !liked
                        && (self.view == view
                            || matches!(
                                (&self.view, &view),
                                (View::Artista(_), View::Artistas)
                                    | (View::Album(_, _), View::Albumes)
                            ));
                    if nav_item(ui, label, Some(icon), active, true) {
                        if view == View::Biblioteca {
                            self.open_library_filter(0);
                        } else {
                            self.view = view;
                        }
                        self.filter.clear();
                    }
                }
                let zone = |ui: &Ui, top: Pos2| {
                    Rect::from_min_max(top, pos2(ui.max_rect().right(), ui.cursor().top()))
                };
                super::super::tour::mark(ui.ctx(), "menu", zone(ui, top));
                ui.add_space(12.);
                ui.separator();
                ui.add_space(12.);
                let top = ui.cursor().min;
                if nav_item(ui, "Me gusta", None, liked, true) {
                    self.filter.clear();
                    self.open_library_filter(5);
                }
                let glide = egui::Id::new("layer-nav-glide");
                if let Some(rect) = ctx.data(|d| d.get_temp::<Rect>(chosen_id())) {
                    // Solo se desliza de arriba abajo; al encoger el menú sigue su ancho.
                    let lane = Rect::from_x_y_ranges(0.0..=1., rect.y_range());
                    let lane = motion::glide(ctx, glide, lane, 0.22);
                    let place = Rect::from_x_y_ranges(rect.x_range(), lane.y_range());
                    for (slot, shape) in highlight.into_iter().zip(nav_highlight(place)) {
                        ui.painter().set(slot, shape);
                    }
                } else {
                    motion::forget(ctx, glide);
                }
                ui.add_space(8.);
                if !compact {
                    ui.horizontal(|ui| {
                        ui.add_space(12.);
                        ui.label(
                            egui::RichText::new("PLAYLISTS")
                                .font(semibold(12.))
                                .color(colors().body),
                        );
                    });
                }
                if nav_item(ui, "Nueva playlist", Some(Symbol::Add), false, false) {
                    self.new_name = Some(String::new());
                }
                super::super::tour::mark(ui.ctx(), "playlists", zone(ui, top));
                egui::ScrollArea::vertical()
                    .id_salt("nav-playlists")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for name in &self.playlists {
                            let active =
                                matches!(&self.view, View::Playlist(selected) if selected==name);
                            if nav_item(ui, name, Some(Symbol::Playlist), active, false) {
                                self.filter.clear();
                                self.view = View::Playlist(name.clone());
                            }
                        }
                    });
            });
    }

    pub(super) fn top_bar(&mut self, ui: &mut Ui) {
        let narrow = ui.available_width() < 812.;
        let online = self.view == View::EnLinea;
        let intro = online && !self.aur.searched_online;
        let palette = colors();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.;
            let (switch, _) = ui.allocate_exact_size(vec2(272., 48.), Sense::hover());
            super::super::tour::mark(ui.ctx(), "online", switch);
            ui.painter().rect_filled(switch, 24., palette.white);
            ui.painter()
                .rect_stroke(switch, 24., Stroke::new(1.0_f32, palette.border));
            for (remote, label, offset) in [(false, "Mi música", 4.), (true, "En línea", 138.)] {
                let rect = Rect::from_min_size(switch.min + vec2(offset, 4.), vec2(130., 40.));
                let active = online == remote;
                let disabled = remote && self.aur.offline;
                let response = ui.interact(rect, ui.id().with(("source", remote)), Sense::click());
                let fg = if active {
                    palette.on_accent
                } else if disabled {
                    palette.muted
                } else {
                    palette.ink
                };
                if active || response.hovered() && !disabled {
                    ui.painter().rect_filled(
                        rect,
                        20.,
                        if active { accent() } else { palette.soft },
                    );
                }
                if remote {
                    let c = rect.left_center() + vec2(27., 0.);
                    for (i, h) in [5., 12., 17., 10., 6.].into_iter().enumerate() {
                        ui.painter().rect_filled(
                            Rect::from_center_size(c + vec2(i as f32 * 4. - 8., 0.), vec2(2.4, h)),
                            1.2,
                            fg,
                        );
                    }
                } else {
                    symbol(
                        ui.painter(),
                        rect.left_center() + vec2(23., 0.),
                        Symbol::Library,
                        fg,
                    );
                }
                ui.painter().text(
                    rect.center() + vec2(11., 0.),
                    egui::Align2::CENTER_CENTER,
                    label,
                    semibold(16.),
                    fg,
                );
                if disabled {
                    response.on_hover_text("Desactiva el modo sin conexión en Descargas");
                } else if response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    if !remote {
                        self.view = View::Musica;
                        self.filter.clear();
                    } else if !online {
                        if self.filter.trim().is_empty() {
                            self.view = View::EnLinea;
                            self.filter = self.online.query.clone();
                        } else {
                            self.online_search(ui.ctx());
                        }
                    }
                }
            }
            if !narrow && !intro {
                self.search_bar(ui, online, (ui.available_width() - 176.).min(650.));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.aur.theme.selector(ui) {
                    self.aur.save();
                }
            });
        });
        if narrow && !intro {
            ui.horizontal(|ui| self.search_bar(ui, online, ui.available_width()));
        }
        ui.add_space(6.);
    }

    pub(super) fn search_bar(&mut self, ui: &mut Ui, online: bool, available: f32) {
        let width = if online { available - 108. } else { available };
        let width = width.max(126.);
        let (rect, _) = ui.allocate_exact_size(vec2(width, 42.), Sense::hover());
        super::super::tour::mark(ui.ctx(), "search", rect);
        let p = colors();
        ui.painter().rect_filled(rect, 21., p.white);
        symbol(
            ui.painter(),
            rect.left_center() + vec2(22., 0.),
            Symbol::Search,
            p.muted,
        );
        let field = Rect::from_min_max(rect.min + vec2(41., 0.), rect.max - vec2(40., 0.));
        let response = ui.put(
            field,
            egui::TextEdit::singleline(&mut self.filter)
                .id(egui::Id::new(("layer-search", online)))
                .frame(false)
                .font(egui::FontId::proportional(14.))
                .vertical_align(egui::Align::Center)
                .hint_text(
                    egui::RichText::new(if online {
                        "Buscar en YouTube"
                    } else {
                        "Buscar canciones o artistas"
                    })
                    .color(p.body),
                ),
        );
        if response.changed() && !online && !self.filter.trim().is_empty() {
            self.view = View::Musica;
        }
        let submit = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let stroke = if response.has_focus() {
            Stroke::new(1.6_f32, accent())
        } else {
            Stroke::new(1.0_f32, p.border)
        };
        ui.painter().rect_stroke(rect, 21., stroke);
        if !self.filter.is_empty() {
            let clear = Rect::from_center_size(rect.right_center() - vec2(21., 0.), vec2(30., 30.));
            symbol(ui.painter(), clear.center(), Symbol::Clear, p.body);
            if ui
                .interact(clear, ui.id().with("clear-search"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Limpiar búsqueda")
                .clicked()
            {
                self.filter.clear();
                response.request_focus();
            }
        }
        // El campo de texto interior termina antes del botón de limpiar.
        // Continuar la fila a partir del borde de la cápsula completa.
        ui.advance_cursor_after_rect(rect);
        if online {
            let valid = !self.filter.trim().is_empty();
            let clicked = ui.add_enabled_ui(valid, |ui| primary(ui, "Buscar")).inner;
            if valid && (clicked || submit) {
                self.online_search(ui.ctx());
            } else if !self.aur.searched_online && ui.memory(|m| m.focused().is_none()) {
                response.request_focus();
            }
        }
    }
}
