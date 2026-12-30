use super::*;

pub(super) use super::themes::colors;

#[path = "discovery.rs"]
mod discovery;
#[path = "home.rs"]
mod home_view;
#[path = "navigation.rs"]
mod navigation;
#[path = "stage.rs"]
mod stage;

pub(super) fn semibold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("strong".into()))
}

fn single_line(
    painter: &egui::Painter,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
    width: f32,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    painter.layout_job(job)
}

pub(super) fn display_title<'a>(name: &'a str, artist: &str) -> &'a str {
    match name.split_once(" - ") {
        Some((prefix, title))
            if !artist.is_empty()
                && artist_key(prefix) == artist_key(artist)
                && !title.trim().is_empty() =>
        {
            title
        }
        _ => name,
    }
}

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum LyricsStyle {
    Normal,
    Ghost,
    Cover,
}

fn player_columns(area: egui::Rect) -> Option<(egui::Rect, egui::Rect)> {
    if area.width() < 950.0 || area.height() < 342.0 {
        return None;
    }
    let width = area.width().min(1320.0);
    let body = egui::Rect::from_center_size(area.center(), egui::vec2(width, area.height()));
    let left_width = (width * 0.44).min(560.0);
    let left = egui::Rect::from_min_size(body.min, egui::vec2(left_width, body.height()));
    let right = egui::Rect::from_min_max(egui::pos2(left.right() + 48.0, body.top()), body.max);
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
    pub library_filter: usize,
    recent_order: bool,
    album_list: bool,
    pub offline: bool,
    pub searched_online: bool,
    pub auto_update: bool,
    pub tutorial_seen: bool,
    pub theme: themes::Manager,
    pub video_tracks: HashSet<String>,
    pub audio_only: HashSet<String>,
    pub video_starts: HashMap<String, u32>,
    pub video_replay_tracks: HashSet<String>,
    pub video_urls: HashMap<String, String>,
    pub video_mode: usize,
    pub video_full_screen: bool,
    turntable_enabled: bool,
    pub(super) video_slider_draft: Option<(String, u32)>,
    bytes: u64,
    recent: Vec<PathBuf>,
    scanned_at: Instant,
    pub entered: Instant,
    /// Lo que se mostró en el último cuadro y desde cuándo, para animar los cambios.
    shown: Option<(View, usize)>,
    view_at: Instant,
    rows_at: Instant,
    /// La vista anterior no era el reproductor: entra la pantalla completa.
    from_outside: bool,
    row_order: usize,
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
        let mut theme = themes::Manager::new(themes::Mode::parse(
            saved["theme"].as_str().unwrap_or("system"),
        ));
        theme.motion = saved["animations"].as_bool().unwrap_or(true);
        theme.accent = saved["accent"].as_u64().unwrap_or(0).min(5) as usize;
        Self {
            favorites: strings("favorites"),
            followed: strings("followed"),
            library_filter: 0,
            recent_order: true,
            album_list: false,
            offline: saved["offline"].as_bool().unwrap_or(false),
            searched_online: saved["searched_online"].as_bool().unwrap_or(false),
            auto_update: saved["auto_update"].as_bool().unwrap_or(false),
            tutorial_seen: saved["tutorial_seen"].as_bool().unwrap_or(false),
            theme,
            video_tracks: strings("video_tracks"),
            audio_only: strings("audio_only"),
            video_replay_tracks: strings("video_replay_tracks"),
            video_starts: serde_json::from_value(saved["video_starts"].clone()).unwrap_or_default(),
            video_urls: serde_json::from_value(saved["video_urls"].clone()).unwrap_or_default(),
            video_mode: saved["video_mode"].as_u64().unwrap_or(0).min(2) as usize,
            video_full_screen: saved["video_full_screen"].as_bool().unwrap_or(true),
            turntable_enabled: saved["turntable_enabled"].as_bool().unwrap_or(false),
            video_slider_draft: None,
            bytes: 0,
            recent: Vec::new(),
            scanned_at: Instant::now() - Duration::from_secs(30),
            entered: Instant::now(),
            shown: None,
            view_at: Instant::now(),
            rows_at: Instant::now(),
            from_outside: false,
            row_order: 0,
            lyrics_layout: None,
        }
    }

    pub(super) fn next_row(&mut self) -> usize {
        self.row_order += 1;
        self.row_order - 1
    }

    pub(super) fn rows_elapsed(&self) -> f32 {
        self.rows_at.elapsed().as_secs_f32()
    }

    pub(super) fn save(&self) {
        let saved = serde_json::json!({
            "favorites": self.favorites,
            "followed": self.followed,
            "offline": self.offline,
            "searched_online": self.searched_online,
            "auto_update": self.auto_update,
            "tutorial_seen": self.tutorial_seen,
            "theme": self.theme.mode.key(),
            "accent": self.theme.accent,
            "animations": self.theme.motion,
            "video_tracks": self.video_tracks,
            "audio_only": self.audio_only,
            "video_replay_tracks": self.video_replay_tracks,
            "video_starts": self.video_starts,
            "video_urls": self.video_urls,
            "video_mode": self.video_mode,
            "video_full_screen": self.video_full_screen,
            "turntable_enabled": self.turntable_enabled,
        });
        write_atomic(
            &conf_dir().join("aur-preferencias.json"),
            &saved.to_string(),
        );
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

pub(super) fn section_banner(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    tint: egui::Color32,
    action: impl FnOnce(&mut egui::Ui),
) {
    use egui::{vec2, Align2, Rect, Sense, Stroke};
    let width = ui.available_width();
    let small = ui.available_height() < 550.;
    let (rect, _) =
        ui.allocate_exact_size(vec2(width, if small { 68. } else { 92. }), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 16., colors().white.lerp_to_gamma(tint, 0.13));
    let middle = rect.right_center() - vec2(108., -14.);
    for r in 0..9 {
        p.circle_stroke(
            middle,
            54. + r as f32 * 12.,
            Stroke::new(1_f32, tint.gamma_multiply(0.16)),
        );
    }
    let start = rect.left_center() + vec2(20., 0.);
    let label = single_line(
        &p,
        title,
        semibold(if small { 23. } else { 29. }),
        colors().ink,
        (width - 202.).max(72.),
    );
    let title_rect = Rect::from_min_size(start - vec2(0., label.size().y / 2. + 10.), label.size());
    if label.elided {
        ui.interact(title_rect, ui.id().with("section-name"), Sense::hover())
            .on_hover_text(title);
    }
    p.galley(title_rect.min, label, colors().ink);
    p.text(
        start + vec2(0., if small { 15. } else { 19. }),
        Align2::LEFT_CENTER,
        subtitle,
        semibold(12.),
        colors().body,
    );
    let slot = Rect::from_center_size(rect.right_center() - vec2(97., 0.), vec2(160., 44.));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(slot)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    action(&mut child);
}

fn heading(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(
        egui::RichText::new(title)
            .font(semibold(30.0))
            .color(colors().ink),
    );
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
    let p = colors();
    ui.add(
        egui::Button::new(egui::RichText::new(text).color(if selected {
            p.on_accent
        } else {
            p.body
        }))
        .fill(if selected { p.yellow } else { p.white })
        .rounding(18.0)
        .stroke(if selected {
            egui::Stroke::NONE
        } else {
            egui::Stroke::new(1.0_f32, p.border)
        }),
    )
    .clicked()
}

pub(super) fn primary(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(
        egui::Button::new(
            egui::RichText::new(label)
                .font(semibold(14.0))
                .color(colors().on_accent),
        )
        .fill(colors().yellow)
        .stroke(egui::Stroke::NONE)
        .rounding(22.0)
        .min_size(egui::vec2(92.0, 40.0)),
    )
    .clicked()
}

/// Portada de reserva: un color propio de cada canción y el símbolo de Layer.
pub(super) fn placeholder(painter: &egui::Painter, rect: egui::Rect, key: &str) {
    const HUES: [f32; 7] = [0.02, 0.09, 0.35, 0.48, 0.58, 0.72, 0.88];
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hash);
    let id = hash.finish() as usize;
    let tone = |s, v| egui::Color32::from(egui::ecolor::Hsva::new(HUES[id % HUES.len()], s, v, 1.));
    let p = colors();
    // "Layer" es la portada general, sin una canción concreta.
    let (back, cell, empty) = if key == "Layer" {
        (p.soft, p.yellow, p.border.lerp_to_gamma(p.ink, 0.07))
    } else if p.dark {
        (tone(0.55, 0.055), tone(0.50, 0.42), tone(0.50, 0.095))
    } else {
        (tone(0.13, 0.94), tone(0.46, 0.66), tone(0.17, 0.87))
    };
    let side = rect.width().min(rect.height());
    painter.rect_filled(rect, (side * 0.16).min(14.), back);
    // Entre 4 y 8 cuadritos, para que dos canciones seguidas no se vean iguales.
    let level = 4 + (id / HUES.len()) % 5;
    super::logo::paint(
        painter,
        rect.center(),
        side * 0.5,
        level as f32,
        cell,
        empty,
    );
}

fn paint_cover(
    ui: &egui::Ui,
    rect: egui::Rect,
    tex: egui::TextureHandle,
    frame: &mut Vec<egui::TextureHandle>,
) {
    egui::Image::new(egui::load::SizedTexture::new(tex.id(), rect.size()))
        .uv(cover_uv_for_texture(tex.size_vec2(), rect.size(), 0.5))
        .rounding((rect.width() * 0.16).min(14.0))
        .paint_at(ui, rect);
    // Un clic puede cambiar de pista después de dibujar la portada. wgpu
    // aún necesita la textura al enviar este cuadro. Se conserva solo la
    // referencia hasta el siguiente update, sin copiar la imagen.
    frame.push(tex);
}

impl Player {
    pub(super) fn aur_cover(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        path: Option<&Path>,
        key: &str,
    ) {
        let texture = match path {
            Some(p) => self.cover(ui.ctx(), p),
            None => self.online.stream.as_ref().and_then(|s| s.cover.clone()),
        };
        if let Some(tex) = texture {
            paint_cover(ui, rect, tex, &mut self.frame_covers);
        } else {
            placeholder(ui.painter(), rect, key);
        }
    }

    /// Portada que aparece creciendo cuando cambia la canción (`key`).
    pub(super) fn aur_live_cover(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        path: Option<&Path>,
        key: &str,
        place: &str,
    ) {
        let t = motion::since(ui.ctx(), egui::Id::new(("live-cover", place)), key, 0.38);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        child.multiply_opacity(0.15 + 0.85 * t);
        let rect = motion::scale(rect, 0.86 + 0.14 * t);
        self.aur_cover(&mut child, rect, path, "Layer");
    }

    /// Anota cuándo cambió la pantalla, sin importar qué botón la cambió.
    fn note_view(&mut self) {
        self.aur.row_order = 0;
        let expanded = |view: &View| matches!(view, View::Letras | View::Reproductor);
        let now = (self.view.clone(), self.aur.library_filter);
        if self.aur.shown.as_ref() == Some(&now) {
            return;
        }
        let before = self.aur.shown.replace(now);
        self.aur.rows_at = Instant::now();
        if before.as_ref().map(|b| &b.0) != Some(&self.view) {
            self.aur.view_at = Instant::now();
            self.aur.from_outside = !before.is_some_and(|b| expanded(&b.0));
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
        let t = motion::since(ui.ctx(), egui::Id::new(("like", path)), active, 0.45);
        if active {
            motion::burst(ui, reply.rect.center(), t, colors().pink);
        }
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
        self.note_view();
        let expanded = matches!(self.view, View::Letras | View::Reproductor);
        let online = self.view == View::EnLinea;
        let panel = if online {
            egui::TopBottomPanel::top("online-player")
        } else {
            egui::TopBottomPanel::bottom("aur-player")
        };
        let surface = if online {
            colors()
                .white
                .lerp_to_gamma(accent(), if colors().dark { 0.09 } else { 0.16 })
        } else {
            colors().white
        };
        panel
            .exact_height(104.0)
            .frame(
                egui::Frame::none()
                    .fill(surface)
                    .stroke(egui::Stroke::new(1.0_f32, colors().border))
                    .inner_margin(egui::Margin::symmetric(20.0, 12.0)),
            )
            .show(ctx, |ui| {
                self.online.search.poll_images(ui);
                self.aur_transport(ui, current.as_deref(), &now, playing, expanded)
            });
        if !expanded {
            self.navigation(ctx);
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(colors().bg)
                    .inner_margin(egui::Margin::same(if expanded { 24.0 } else { 28.0 })),
            )
            .show(ctx, |ui| {
                if !expanded {
                    self.top_bar(ui);
                }
                if !expanded || self.aur.from_outside {
                    let elapsed = self.aur.view_at.elapsed().as_secs_f32();
                    let t = motion::enter(ctx, elapsed, 0., 0.24);
                    // Nunca arranca del todo vacía, para que no parpadee.
                    ui.multiply_opacity(0.2 + 0.8 * t);
                    if !expanded && t < 1. {
                        ui.add_space(14. * (1. - t));
                    }
                }
                match self.view.clone() {
                    View::Musica => self.aur_home(ui, current.as_deref(), &now, playing),
                    View::EnLinea => self.online_results(ui),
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
                        if let Err(error) = save_playlist(&name, &[]) {
                            self.msg = Some((false, format!("No se pudo crear la lista: {error}")));
                            return;
                        }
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
        let controls = egui::Rect::from_center_size(
            area.center(),
            egui::vec2((w * 0.40).clamp(268., 720.), 76.),
        );
        {
            let cover = egui::Rect::from_center_size(
                area.left_center() + egui::vec2(29., 0.),
                egui::vec2(58., 58.),
            );
            let mut details = self.aur_track_details(current, now);
            if self.view == View::EnLinea && self.online.stream.is_none() && current.is_none() {
                details.title = "Elige una canción".into();
            }
            self.aur_live_cover(ui, cover, current, &details.title, "bar");
            let bar_title = egui::Id::new("bar-title");
            let t = motion::since(ui.ctx(), bar_title, &details.title, 0.32);
            let label = egui::Rect::from_min_max(
                egui::pos2(cover.right() + 14., area.center().y - 21.),
                egui::pos2(controls.left() - 14., area.center().y + 21.),
            );
            if ui
                .interact(
                    cover.union(label),
                    ui.id().with("now-cover"),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Abrir reproductor")
                .clicked()
            {
                self.open_player();
            }
            let entering = label.translate(egui::vec2(14. * (1. - t), 0.));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(entering));
            child.multiply_opacity(t);
            child.spacing_mut().item_spacing.y = 4.;
            child.add(
                egui::Label::new(egui::RichText::new(details.title).font(semibold(15.))).truncate(),
            );
            if current.is_some() || self.online.stream.is_some() {
                child.add(
                    egui::Label::new(
                        egui::RichText::new(if let Some(s) = &self.online.stream {
                            format!(
                                "{} · {}",
                                if s.ready && playing {
                                    "Sonando"
                                } else if self.mixer.loading && s.slow() {
                                    "Conexión lenta"
                                } else if self.mixer.loading {
                                    "Conectando…"
                                } else {
                                    "En pausa"
                                },
                                details.artist
                            )
                        } else {
                            details.artist
                        })
                        .size(13.)
                        .color(colors().muted),
                    )
                    .truncate(),
                );
            }
        }
        super::tour::mark(ui.ctx(), "controls", controls);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(controls));
        child.spacing_mut().item_spacing.y = 8.;
        child.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
            // La fila mide lo que el botón más alto, así todos quedan centrados.
            let row = egui::vec2(controls.width(), 44.);
            let middle = egui::Layout::left_to_right(egui::Align::Center);
            ui.allocate_ui_with_layout(row, middle, |ui| {
                ui.add_space(((controls.width() - 220.) / 2.).max(0.));
                if round_button(ui, Icon::Shuffle, 32., false, self.shuffle, "Aleatorio").clicked()
                {
                    self.shuffle_queue();
                }
                if round_button(ui, Icon::Prev, 32., false, false, "Anterior").clicked() {
                    self.advance(-1, false);
                }
                let connecting = self.mixer.loading && self.online.stream.is_some();
                if round_button(
                    ui,
                    if playing || connecting {
                        Icon::Pause
                    } else {
                        Icon::Play
                    },
                    44.0,
                    true,
                    false,
                    if connecting {
                        "Cancelar conexión"
                    } else {
                        "Reproducir / pausa"
                    },
                )
                .clicked()
                {
                    self.toggle_playback(current);
                }
                if round_button(ui, Icon::Next, 32., false, false, "Siguiente").clicked() {
                    self.advance(1, false);
                }
                if round_button(ui, Icon::Repeat, 32., false, self.repeat, "Repetir cola").clicked()
                {
                    self.repeat = !self.repeat;
                }
            });
            self.progress_row(ui, controls.width().min(720.0), playing);
        });
        {
            let side_width = (area.right() - controls.right() - 8.).clamp(185., 282.);
            let right = egui::Rect::from_min_size(
                egui::pos2(area.right() - side_width, start.y + 5.),
                egui::vec2(side_width, 70.),
            );
            super::tour::mark(ui.ctx(), "extras", right);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(right));
            child.spacing_mut().item_spacing.y = 3.0;
            child.spacing_mut().button_padding = egui::vec2(8.0, 5.0);
            child.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.;
                ui.spacing_mut().button_padding = egui::vec2(7., 6.);
                let upcoming = self
                    .mixer
                    .queue
                    .tracks
                    .len()
                    .saturating_sub(self.mixer.queue.next_index());
                if ui
                    .button(format!("Cola · {upcoming}"))
                    .on_hover_text("Ver y editar la cola")
                    .clicked()
                {
                    self.mixer.open = true;
                }
                let update_label = match &self.updater.state {
                    updater::UpdateState::Available(r) => format!("Actualizar v{}", r.version),
                    updater::UpdateState::ReadyToRestart(v) => format!("Reiniciar v{v}"),
                    _ => format!("v{}", updater::installed_version()),
                };
                let version_hint = if cfg!(target_os = "linux") {
                    "Versión, actualizaciones y salir de Layer (Ctrl+Q)"
                } else {
                    "Versión y actualizaciones de Layer"
                };
                if ui
                    .button(update_label)
                    .on_hover_text(version_hint)
                    .clicked()
                {
                    self.updater.open = true;
                }
                if expanded {
                    ui.label(egui::RichText::new("Volumen").small().color(colors().body));
                } else if ui.button("Ver letra").clicked() {
                    self.open_lyrics();
                }
                if let Some(path) = current {
                    self.aur_like(ui, path);
                }
            });
            child.spacing_mut().slider_width = right.width() - 52.;
            child.visuals_mut().widgets.inactive.bg_fill = colors().border;
            child.visuals_mut().widgets.hovered.bg_fill = colors().muted;
            child.horizontal(|child| {
                if child
                    .add(
                        egui::Slider::new(&mut self.volume, 0.0..=1.0)
                            .show_value(false)
                            .trailing_fill(true),
                    )
                    .on_hover_text("Volumen")
                    .changed()
                {
                    self.apply_volume(self.volume);
                }
                child.label(
                    egui::RichText::new(format!("{:.0}%", self.volume * 100.))
                        .size(12.)
                        .color(colors().body),
                );
            });
        }
        ui.allocate_space(egui::vec2(w, 78.0));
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

    fn aur_library(&mut self, ui: &mut egui::Ui, current: Option<PathBuf>) {
        let favorite = self.aur.library_filter == 5;
        let mut play_favorites = false;
        let subtitle = if favorite {
            format!("{} favoritas", self.aur.favorites.len())
        } else {
            format!(
                "{} canciones  ·  {} playlists",
                self.songs.len(),
                self.playlists.len()
            )
        };
        section_banner(
            ui,
            if favorite {
                "Me gusta"
            } else {
                "Tu biblioteca"
            },
            &subtitle,
            if favorite { colors().pink } else { accent() },
            |ui| {
                if !favorite && self.aur.library_filter == 1 {
                    if primary(ui, "+ Nueva playlist") {
                        self.new_name = Some(String::new());
                    }
                } else {
                    play_favorites = primary(
                        ui,
                        if self.shuffle {
                            "Mezclar"
                        } else {
                            "Reproducir"
                        },
                    );
                }
            },
        );
        let top = ui.cursor().min;
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 232.).max(120.);
            navigation::search_box(ui, &mut self.gfilter, "Buscar en tu biblioteca", width);
            if chip(ui, "Recientes", self.aur.recent_order) {
                self.aur.recent_order = true;
            }
            if chip(ui, "A-Z", !self.aur.recent_order) {
                self.aur.recent_order = false;
            }
        });
        if !favorite {
            // Artistas, Álbumes, Descargas y Me gusta ya están en el menú lateral.
            ui.horizontal_wrapped(|ui| {
                for (i, label) in ["Canciones", "Playlists"].iter().enumerate() {
                    if chip(ui, label, self.aur.library_filter == i) {
                        self.aur.library_filter = i;
                    }
                }
                ui.separator();
                if chip(ui, "Aleatorio", self.shuffle) {
                    self.shuffle_queue();
                }
                if chip(ui, "Importar lista", false) {
                    self.mixer.imports.open = true;
                }
                if self.aur.library_filter != 1 && chip(ui, "+ Nueva playlist", false) {
                    self.new_name = Some(String::new());
                }
            });
            self.show_msg(ui);
        }
        super::tour::mark(
            ui.ctx(),
            "library",
            egui::Rect::from_min_max(top, egui::pos2(ui.max_rect().right(), ui.cursor().top())),
        );
        let filter = self.gfilter.to_lowercase();
        if self.aur.library_filter == 1
            || (self.aur.library_filter == 0 && ui.available_height() > 326.)
        {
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
            if !favorite && ui.available_height() > 225. {
                ui.label(egui::RichText::new("Tu música").font(semibold(21.)));
            }
            if self.songs.is_empty() {
                self.empty_library(ui);
                return;
            }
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
            if play_favorites && !songs.is_empty() {
                self.play_first(songs.clone());
            }
            self.aur_rows(ui, songs, current.as_deref(), true);
        }
    }

    fn aur_downloads(&mut self, ui: &mut egui::Ui, current: Option<PathBuf>) {
        let summary = format!(
            "{} canciones  ·  {} en el dispositivo",
            self.songs.len(),
            human_size(self.aur.bytes)
        );
        section_banner(ui, "Descargas", &summary, accent(), |ui| {
            if ui.checkbox(&mut self.aur.offline, "Modo offline").changed() {
                self.aur.save();
            }
        });
        let top = ui.cursor().min;
        // Va antes del formulario: abierto, puede ocupar el resto de la ventana.
        ui.horizontal(|ui| {
            if chip(ui, "Abrir carpeta", false) {
                let opener = if cfg!(windows) {
                    "explorer"
                } else {
                    "xdg-open"
                };
                let mut c = Command::new(opener);
                let _ = fs::create_dir_all(music_dir());
                c.arg(music_dir());
                spawn_detached(c);
            }
            ui.label(
                egui::RichText::new("¿Ya tienes MP3? Cópialos en esta carpeta.")
                    .color(colors().body),
            );
        });
        if !self.aur.offline {
            self.downloader.music_form(ui, self.songs.is_empty());
            // Si el formulario ocupa la ventana, al plegarlo vuelve la lista local.
            if ui.available_height() < 155.0 {
                super::tour::mark(
                    ui.ctx(),
                    "downloads",
                    egui::Rect::from_min_max(top, ui.max_rect().max),
                );
                return;
            }
        } else {
            ui.label(
                egui::RichText::new("Modo offline · Tu música descargada sigue disponible.")
                    .color(colors().body),
            );
        }
        ui.label(egui::RichText::new("Tu música descargada").font(semibold(21.)));
        super::tour::mark(
            ui.ctx(),
            "downloads",
            egui::Rect::from_min_max(top, egui::pos2(ui.max_rect().right(), ui.cursor().top())),
        );
        navigation::search_box(ui, &mut self.gfilter, "Buscar una descarga", 340.);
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

    fn empty_library(&mut self, ui: &mut egui::Ui) {
        ui.add_space(28.);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("Todavía no hay música aquí").font(semibold(21.)));
            ui.label(
                egui::RichText::new("Descarga una canción o copia tus MP3 a la carpeta de música.")
                    .color(colors().body),
            );
            ui.add_space(10.);
            if primary(ui, "Agregar música") {
                self.view = View::Descargas;
            }
        });
    }

    fn aur_artists(&mut self, ui: &mut egui::Ui) {
        let index = self.artist_index();
        section_banner(
            ui,
            "Artistas",
            &format!(
                "{} artistas  ·  {} seguidos",
                index.len(),
                self.aur.followed.len()
            ),
            accent(),
            |_| {},
        );
        if self.songs.is_empty() {
            self.empty_library(ui);
            return;
        }
        navigation::search_box(ui, &mut self.afilter, "Buscar artista", 340.);
        ui.add_space(8.);
        let filter = self.afilter.to_lowercase();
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
                                ui.spacing_mut().item_spacing.y = 8.;
                                let (rect, response) = ui.allocate_exact_size(
                                    egui::vec2(w - 38.0, 112.0),
                                    egui::Sense::click(),
                                );
                                if response.hovered() {
                                    ui.painter().circle_filled(
                                        rect.center(),
                                        size / 2. + 4.,
                                        accent(),
                                    );
                                }
                                self.paint_avatar(ui, rect.center(), size / 2.0, name);
                                if response.clicked() {
                                    self.view = View::Artista(name.clone());
                                }
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(name).font(semibold(17.0)),
                                    )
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
                    ui.add(
                        egui::Label::new(egui::RichText::new(name).font(semibold(30.))).truncate(),
                    )
                    .on_hover_text(name);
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
        let albums = self.album_entries();
        section_banner(
            ui,
            "Álbumes",
            &format!("{} álbumes en tu biblioteca", albums.len()),
            accent(),
            |_| {},
        );
        ui.horizontal(|ui| {
            navigation::search_box(ui, &mut self.afilter, "Buscar álbum o artista", 340.);
            if chip(ui, "Cuadrícula", !self.aur.album_list) {
                self.aur.album_list = false;
            }
            if chip(ui, "Lista", self.aur.album_list) {
                self.aur.album_list = true;
            }
        });
        let filter = self.afilter.to_lowercase();
        let entries: Vec<_> = albums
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
        let h = if list_view { 112.0 } else { w + 96.0 };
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
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(&entry.album)
                                                        .font(semibold(17.)),
                                                )
                                                .truncate(),
                                            )
                                            .on_hover_text(&entry.album);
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
                                            egui::RichText::new(&entry.album).font(semibold(17.0)),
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
                        if self.playlists.contains(&name) {
                            self.view = View::Playlist(name);
                        } else if let Err(error) = save_playlist(
                            &name,
                            &songs.iter().map(|p| file_name(p)).collect::<Vec<_>>(),
                        ) {
                            self.msg =
                                Some((false, format!("No se pudo guardar la lista: {error}")));
                        } else {
                            self.refresh_playlists();
                            self.view = View::Playlist(name);
                        }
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
        let t = motion::enter(ui.ctx(), elapsed, 0., 0.26);
        let offset = (1.0 - t) * if self.aur.from_outside { 34.0 } else { 12.0 };
        let mut child =
            ui.new_child(egui::UiBuilder::new().max_rect(area.translate(egui::vec2(0.0, offset))));
        child.set_clip_rect(area);
        child.multiply_opacity(0.25 + 0.75 * t);
        self.aur_expanded_content(&mut child, current, now, playing, lyrics);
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
        let album = if self.online.stream.is_some() {
            "YouTube · En línea".into()
        } else if !live_album.trim().is_empty() {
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

    fn video_background_active(&self, current: Option<&Path>, status: &str) -> bool {
        let Some(path) = current else { return false };
        let key = path_key(path);
        self.video_key.starts_with(&format!("{key}-"))
            && self.video.has_frame()
            && video_controller::video_enabled(
                self.aur.video_mode,
                super::needs_instrumental_video_status(status),
                self.aur.video_tracks.contains(&key),
            )
    }

    fn aur_ambient_cover(&mut self, ui: &mut egui::Ui, current: Option<&Path>) {
        let area = ui.max_rect().expand(24.0);
        let status = self
            .lyrics_status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        let animated = self.video_background_active(current, &status);
        if animated && self.aur.video_full_screen {
            self.video.paint_background(ui, area);
            ui.painter()
                .rect_filled(area, 0.0, egui::Color32::from_black_alpha(70));
            return;
        }
        let painter = ui.painter_at(area);
        painter.rect_filled(
            area,
            0.0,
            if self.aur.video_mode == 0 {
                egui::Color32::from_rgb(18, 18, 20)
            } else {
                colors().bg
            },
        );
        if self.aur.video_mode == 0 && current.is_some() && !self.aur.turntable_enabled {
            if let Some(texture) = current.and_then(|path| self.cover(ui.ctx(), path)) {
                painter.image(
                    texture.id(),
                    area,
                    cover_uv_for_texture(texture.size_vec2(), area.size(), 0.5),
                    egui::Color32::WHITE,
                );
                painter.rect_filled(
                    area,
                    0.0,
                    egui::Color32::from_black_alpha(if matches!(self.view, View::Letras) {
                        150
                    } else {
                        65
                    }),
                );
                self.frame_covers.push(texture);
                return;
            }
        }
        let tint = current
            .and_then(|p| self.covers.get(p))
            .and_then(|cover| cover.tint)
            .unwrap_or_else(accent);
        stage::wash(&painter, area, tint, colors().bg);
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
        let status = self
            .lyrics_status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        let video_visible = self.video_background_active(current.as_deref(), &status);
        let full_cover = self.aur.video_mode == 0
            && !self.aur.turntable_enabled
            && current
                .as_ref()
                .is_some_and(|p| self.covers.contains_key(p));
        let has_lyrics =
            status.starts_with("Sincronizada") || status.starts_with("Sin sincronización");
        let header = ui.available_rect_before_wrap();
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding = egui::vec2(12., 9.);
            if ui.button("‹  Volver").clicked() {
                self.view = self.before_player.clone();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(track) = self.online.stream.as_ref().map(|s| s.track.clone()) {
                    self.save_menu(ui, &track);
                }
                if let Some(path) = current.as_deref() {
                    let key = path_key(path);
                    ui.menu_button("Fondo y video", |ui| {
                        let mut selected = self.aur.video_tracks.contains(&key);
                        if ui
                            .checkbox(&mut selected, "Guardar video de esta canción")
                            .changed()
                        {
                            if selected {
                                self.aur.audio_only.remove(&key);
                                self.aur.video_tracks.insert(key.clone());
                                self.request_replay_for_selected_track(ui.ctx(), path);
                            } else {
                                self.aur.video_tracks.remove(&key);
                            }
                            if self.video_key.is_empty() {
                                self.video_status.clear();
                            }
                            self.aur.save();
                        }
                        ui.label("Fondo en reproductor y letras:");
                        let old_size = self.aur.video_full_screen;
                        ui.horizontal(|ui| {
                            ui.radio_value(
                                &mut self.aur.video_full_screen,
                                true,
                                "Pantalla completa",
                            );
                            ui.radio_value(&mut self.aur.video_full_screen, false, "Ventanita");
                        });
                        if old_size != self.aur.video_full_screen {
                            self.aur.save();
                        }
                        ui.separator();
                        ui.label("Contenido del video:");
                        let before = self.aur.video_mode;
                        if ui
                            .radio_value(&mut self.aur.video_mode, 0, "Portada completa")
                            .clicked()
                        {
                            self.aur.turntable_enabled = false;
                            self.aur.save();
                        }
                        ui.radio_value(&mut self.aur.video_mode, 1, "Video completo");
                        ui.radio_value(&mut self.aur.video_mode, 2, "Fragmento de 15 segundos");
                        if before != self.aur.video_mode {
                            self.restart_video_if_running(ui.ctx());
                            self.aur.turntable_enabled = false;
                            self.aur.save();
                        }
                        if self.aur.video_mode == 2 {
                            let max = (*self.length.lock().unwrap()).max(1.0) as u32;
                            let mut start = self
                                .aur
                                .video_slider_draft
                                .as_ref()
                                .filter(|(draft_key, _)| draft_key == &key)
                                .map(|(_, value)| *value)
                                .unwrap_or(*self.aur.video_starts.get(&key).unwrap_or(&0));
                            let response = ui.add(
                                egui::Slider::new(&mut start, 0..=max.saturating_sub(1))
                                    .text("Inicio (s)"),
                            );
                            if response.changed() && response.dragged() {
                                self.aur.video_slider_draft = Some((key.clone(), start));
                            }
                            if max > 1
                                && (response.drag_stopped()
                                    || (response.changed()
                                        && !response.dragged()
                                        && (response.clicked() || response.has_focus())))
                            {
                                self.aur.video_starts.insert(key.clone(), start);
                                self.aur.video_slider_draft = None;
                                self.aur.video_replay_tracks.remove(&key);
                                self.restart_video_if_running(ui.ctx());
                                self.aur.save();
                            }
                            ui.small(if self.aur.video_replay_tracks.contains(&key) {
                                "Inicio calculado con los datos de repeticiones de YouTube."
                            } else {
                                "Elige el inicio; sin datos de repeticiones comienza en 0 s."
                            });
                        }
                        ui.separator();
                        ui.small("Si falta el enlace original, pega uno de YouTube:");
                        let url = self.aur.video_urls.entry(key.clone()).or_default();
                        ui.add(
                            egui::TextEdit::singleline(url)
                                .desired_width(260.0)
                                .hint_text("https://…"),
                        );
                        if ui.button("Guardar enlace y reintentar").clicked() {
                            if self
                                .aur
                                .video_urls
                                .get(&key)
                                .and_then(|s| video_source::youtube_url(s))
                                .is_some()
                            {
                                self.aur.video_tracks.insert(key.clone());
                                if self.aur.video_replay_tracks.remove(&key) {
                                    self.aur.video_starts.remove(&key);
                                }
                                self.video_key.clear();
                                self.aur.save();
                            } else {
                                self.video_status = "Introduce un enlace válido de YouTube.".into();
                            }
                        }
                        if !self.video_status.is_empty() {
                            ui.small(&self.video_status);
                        }
                    });
                }
                if current.is_some()
                    && ui
                        .selectable_label(
                            self.aur.turntable_enabled && self.aur.video_mode == 0,
                            "◉ Vinilo",
                        )
                        .on_hover_text("Mostrar u ocultar el tocadiscos")
                        .clicked()
                {
                    self.aur.turntable_enabled =
                        !(self.aur.turntable_enabled && self.aur.video_mode == 0);
                    self.aur.video_mode = 0;
                    self.restart_video_if_running(ui.ctx());
                    self.aur.save();
                }
            });
        });
        self.stage_tabs(ui, header, lyrics);
        ui.add_space(8.);
        if video_visible {
            if self.aur.video_full_screen {
                if has_lyrics && lyrics {
                    self.aur_lyrics(ui, playing, false, LyricsStyle::Ghost);
                }
            } else {
                self.aur_compact_video(ui, playing, has_lyrics && lyrics);
            }
        } else if full_cover {
            if lyrics && has_lyrics {
                self.aur_lyrics(ui, playing, false, LyricsStyle::Cover);
            }
        } else {
            self.music_stage(ui, current.as_deref(), &details, playing, lyrics, &status);
        }
    }

    fn aur_compact_video(&mut self, ui: &mut egui::Ui, playing: bool, has_lyrics: bool) {
        let area = ui.available_rect_before_wrap();
        let size = video_size(area.size());
        let rect = egui::Rect::from_center_size(area.center(), size);
        self.video.paint(ui, rect);
        if has_lyrics {
            ui.painter()
                .rect_filled(rect, 0.0, egui::Color32::from_black_alpha(65));
            let mut text = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect.shrink(18.0))
                    .id_salt("video-compact-lyrics"),
            );
            text.set_clip_rect(rect.intersect(ui.clip_rect()));
            self.aur_lyrics(&mut text, playing, true, LyricsStyle::Ghost);
        }
        ui.allocate_space(area.size());
    }

    fn aur_lyrics(&mut self, ui: &mut egui::Ui, playing: bool, compact: bool, style: LyricsStyle) {
        let ghost = style == LyricsStyle::Ghost;
        let on_cover = style == LyricsStyle::Cover;
        if self.online.stream.is_some()
            && (!self.mixer.manual.is_empty() || !self.synced_lyrics.lock().unwrap().is_empty())
        {
            self.offset_controls(ui);
        }
        let timed = self.synced_lyrics.lock().unwrap().clone();
        if timed.is_empty() {
            let value = self.lyrics.lock().unwrap().clone();
            if !ghost && !value.starts_with("Buscando") && ui.button("Volver a buscar").clicked() {
                self.lyrics_force_next = true;
                self.lyrics_key.clear();
            }
            egui::ScrollArea::vertical()
                .id_salt(("aur-plain-lyrics", compact))
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    if ghost || on_cover {
                        let galley = ui.painter().layout(
                            value,
                            egui::FontId::proportional(if compact { 23.0 } else { 30.0 }),
                            egui::Color32::WHITE,
                            ui.available_width(),
                        );
                        let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
                        ui.painter().galley_with_override_text_color(
                            rect.min + egui::vec2(2.0, 2.0),
                            galley.clone(),
                            egui::Color32::from_black_alpha(if on_cover { 210 } else { 110 }),
                        );
                        ui.painter().galley_with_override_text_color(
                            rect.min,
                            galley,
                            egui::Color32::from_white_alpha(if on_cover { 235 } else { 100 }),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new(value)
                                .size(if compact { 23.0 } else { 30.0 })
                                .color(colors().body),
                        );
                    }
                });
            return;
        }
        let area = ui.available_rect_before_wrap();
        let width = area.width().min(if compact { 730.0 } else { 970.0 });
        let inset = if compact { 16.0 } else { 30.0 };
        let x = area.center().x - width / 2.0 + inset;
        let offset = self.mixer.offset;
        let position = self.estimated_pos(playing) - offset;
        let active_line = timed.iter().rposition(|(at, _)| *at <= position);
        let current_line = active_line.unwrap_or(0);

        let size = if compact {
            (width / 18.0).clamp(22.0, 34.0)
        } else {
            (width / 19.0).clamp(26.0, 48.0).min(area.height() * 0.085)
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
        let center = |i: usize| tops[i] + galleys[i].size().y / 2.0;
        let id = ui.id().with(("lyric-scroll", &self.lyrics_key, compact));
        let anchor = stage::follow(ui, area, id, center(current_line), center(tops.len() - 1));
        let focus = area.top() + area.height() * 0.41;
        let mut jump = None;
        for (i, galley) in galleys.iter().enumerate() {
            let y = focus + tops[i] - anchor;
            if y + galley.size().y < area.top() || y > area.bottom() {
                continue;
            }
            let pos = egui::pos2(x, y);
            let line = egui::Rect::from_min_size(pos, galley.size()).intersect(area);
            let click = ui
                .interact(line, id.with(i), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if click.clicked() {
                if self.mixer.adjust {
                    self.store_offset(self.estimated_pos(playing) - timed[i].0);
                    ui.ctx().data_mut(|d| d.remove::<f32>(id));
                    self.mixer.adjust = false;
                    return;
                }
                jump = Some((timed[i].0 + offset).max(0.));
            }
            let distance = ((line.center().y - focus).abs() / area.height()).min(0.55);
            let emphasis = (1.0 - distance * 1.55).clamp(0.25, 1.0);
            let lit = motion::toggle(
                ui.ctx(),
                id.with(("lit", i)),
                active_line == Some(i) || click.hovered(),
                0.22,
            );
            if ghost || on_cover {
                painter.galley_with_override_text_color(
                    pos + egui::vec2(2.0, 2.0),
                    galley.clone(),
                    egui::Color32::from_black_alpha(if on_cover {
                        190
                    } else if active_line == Some(i) {
                        115
                    } else {
                        60
                    }),
                );
            }
            painter.galley_with_override_text_color(
                pos,
                galley.clone(),
                if ghost || on_cover {
                    let alpha = if ghost { 166. } else { 255. };
                    let dim = 0.58 * emphasis;
                    egui::Color32::from_white_alpha((alpha * (dim + (1. - dim) * lit)) as u8)
                } else {
                    let dim = 0.22 + 0.46 * emphasis;
                    colors()
                        .bg
                        .lerp_to_gamma(colors().ink, dim + (1. - dim) * lit)
                },
            );
            if !ghost && active_line == Some(i) {
                painter.rect_filled(
                    egui::Rect::from_min_size(
                        egui::pos2(x - 13.0, y + 6.0),
                        egui::vec2(3.0, (galley.size().y - 12.0).max(2.0)),
                    ),
                    1.5,
                    accent(),
                );
            }
        }
        stage::resume_button(ui, area, id);
        if let Some(target) = jump {
            ui.ctx().data_mut(|d| d.remove::<f32>(id));
            self.seek_hold = Some((target, Instant::now()));
            self.audio_cmd(vec![
                Value::from("seek"),
                Value::from(target),
                Value::from("absolute"),
            ]);
        }
        ui.allocate_space(area.size());
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    #[test]
    fn switching_tracks_keeps_the_cover_until_the_frame_is_submitted() {
        let ctx = egui::Context::default();
        let mut held = Vec::new();
        let mut cover = Some(ctx.load_texture(
            "test-cover",
            egui::ColorImage::new([8, 8], egui::Color32::RED),
            egui::TextureOptions::LINEAR,
        ));
        let id = cover.as_ref().unwrap().id();
        let drawn = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if let Some(tex) = cover.take() {
                    paint_cover(ui, ui.max_rect(), tex, &mut held);
                }
            });
        });
        assert!(!drawn.textures_delta.free.contains(&id));
        let next = ctx.run(Default::default(), |_| held.clear());
        assert!(next.textures_delta.free.contains(&id));
    }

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
            (950.0, 342.0),
            (1024.0, 450.0),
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
    fn small_windows_use_one_stage_instead_of_overlapping() {
        for (width, height) in [(712.0, 400.0), (885.0, 230.0), (1320.0, 315.0)] {
            assert!(player_columns(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, height)
            ))
            .is_none());
        }
    }
}
