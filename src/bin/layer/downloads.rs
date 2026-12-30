//! Búsqueda y ventana de descargas.
use super::*;
#[path = "music_search.rs"]
mod music_search;

pub(super) fn thumbnail(url: &str) -> Option<egui::ColorImage> {
    let out = tool_command("curl")
        .args([
            "-q",
            "-fsSL",
            "--max-time",
            "5",
            "--max-filesize",
            "2097152",
            url,
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let img = image::load_from_memory(&out.stdout)
        .ok()?
        .thumbnail(480, 360)
        .to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    ))
}

// =====================================================
//  VENTANA DE DESCARGAS (layer --descargas)
// =====================================================
pub(super) struct Downloader {
    query: String,
    open_search: bool,
    status: Arc<Mutex<String>>,
    results: Arc<Mutex<Vec<SearchTrack>>>,
    search_gen: Arc<AtomicU64>,
    recent: Arc<Mutex<music_search::Recent>>,
    active_query: String,
    thumb_tx: mpsc::Sender<(u64, String, egui::ColorImage)>,
    thumb_rx: mpsc::Receiver<(u64, String, egui::ColorImage)>,
    thumbs: HashMap<String, (Arc<egui::ColorImage>, Option<egui::TextureHandle>)>,
    pub(super) appearance: Option<aur::State>,
    log: Arc<Mutex<Vec<String>>>,
    progress: Arc<Mutex<(u32, u32)>>,
}

impl Downloader {
    pub(super) fn new() -> Self {
        let (thumb_tx, thumb_rx) = mpsc::channel();
        Self {
            query: String::new(),
            open_search: false,
            status: Arc::new(Mutex::new(String::new())),
            results: Arc::new(Mutex::new(vec![])),
            search_gen: Arc::new(AtomicU64::new(0)),
            recent: Default::default(),
            active_query: String::new(),
            thumb_tx,
            thumb_rx,
            thumbs: HashMap::new(),
            appearance: None,
            log: Arc::new(Mutex::new(vec![])),
            progress: Arc::new(Mutex::new((0, 0))),
        }
    }

    /// Lleva la consulta local al formulario. Solo el usuario inicia la búsqueda.
    pub(super) fn prepare_query(&mut self, query: &str) {
        self.open_search = true;
        let query = query.trim();
        if self.query == query {
            return;
        }
        self.search_gen.fetch_add(1, Ordering::AcqRel);
        self.query = query.into();
        self.results.lock().unwrap().clear();
        self.active_query.clear();
        let mut status = self.status.lock().unwrap();
        if !status.starts_with("Descargando") {
            status.clear();
        }
    }

    fn is_link(&self) -> bool {
        let q = self.query.trim();
        q.starts_with("http://") || q.starts_with("https://") || q.starts_with("spotify:")
    }

    pub(super) fn search_results(&self) -> Vec<SearchTrack> {
        self.results.lock().unwrap().clone()
    }
    pub(super) fn message(&self) -> String {
        self.status.lock().unwrap().clone()
    }
    pub(super) fn thumb(&self, id: &str) -> Option<egui::TextureHandle> {
        self.thumbs.get(id)?.1.clone()
    }

    #[cfg(target_os = "linux")]
    pub(super) fn clear_textures(&mut self) {
        for (_, texture) in self.thumbs.values_mut() {
            *texture = None;
        }
    }

    pub(super) fn cancel_search(&mut self) {
        self.search_gen.fetch_add(1, Ordering::AcqRel);
        self.active_query.clear();
        *self.recent.lock().unwrap() = Default::default();
        self.results.lock().unwrap().clear();
        self.status.lock().unwrap().clear();
        self.thumbs.clear();
    }

    pub(super) fn start_search(&mut self, q: String, ctx: &egui::Context) {
        let key = music_search::key(&q);
        if key.is_empty() || (self.active_query == key && self.message() == "Buscando...") {
            return;
        }
        self.active_query = key.clone();
        let generation = self.search_gen.fetch_add(1, Ordering::AcqRel) + 1;
        let gen_ref = self.search_gen.clone();
        let status = self.status.clone();
        let results = self.results.clone();
        let recent = self.recent.clone();
        let cached = recent.lock().unwrap().get(&key);
        let tx = self.thumb_tx.clone();
        let ctx = ctx.clone();
        let known: HashSet<_> = self.thumbs.keys().cloned().collect();
        results.lock().unwrap().clear();
        *status.lock().unwrap() = "Buscando...".into();
        thread::spawn(move || {
            let fresh = cached.is_none();
            let found = match cached {
                Some(list) => Ok(list),
                None => music_search::find(&q),
            };
            let list = {
                let mut results = results.lock().unwrap();
                let mut status = status.lock().unwrap();
                if gen_ref.load(Ordering::Acquire) != generation {
                    return;
                }
                match found {
                    Ok(list) if !list.is_empty() => {
                        if fresh {
                            recent.lock().unwrap().insert(key, &list);
                        }
                        *results = list.clone();
                        *status = "Comprueba la portada y el canal antes de descargar.".into();
                        list
                    }
                    other => {
                        *status = other.err().unwrap_or_else(|| {
                            "No encontré resultados. Prueba título y artista.".into()
                        });
                        Vec::new()
                    }
                }
            };
            ctx.request_repaint();
            // Publicar la lista antes de las imágenes. Reutilizar las visibles y
            // limitar la carga simultánea para dejar ancho de banda al audio.
            let missing: Vec<_> = list
                .into_iter()
                .filter(|t| !known.contains(&t.id))
                .collect();
            let workers = missing.len().min(3);
            let jobs = Mutex::new(missing.into_iter());
            thread::scope(|scope| {
                for _ in 0..workers {
                    scope.spawn(|| {
                        while gen_ref.load(Ordering::Acquire) == generation {
                            let Some(track) = jobs.lock().unwrap().next() else {
                                break;
                            };
                            if let Some(image) = thumbnail(&track.thumbnail) {
                                if tx.send((generation, track.id, image)).is_err() {
                                    break;
                                }
                                ctx.request_repaint();
                            }
                        }
                    });
                }
            });
        });
    }

    fn start_download(&self, target: String) {
        let status = self.status.clone();
        let log = self.log.clone();
        let progress = self.progress.clone();
        *progress.lock().unwrap() = (0, 0);
        *status.lock().unwrap() = "Descargando...".into();
        log.lock().unwrap().clear();
        thread::spawn(move || {
            let mut summary = None;
            let ok = download_any(&target, |line| {
                if line.starts_with("Resultado: ") {
                    summary = Some(line.clone());
                }
                if let Some(p) = parse_progress(&line) {
                    *progress.lock().unwrap() = p;
                }
                let mut l = log.lock().unwrap();
                l.push(line);
                if l.len() > 30 {
                    l.remove(0);
                }
            });
            *status.lock().unwrap() = if let Some(result) = summary {
                result
            } else if ok {
                "Listo. Ya aparece en el player.".to_string()
            } else {
                "Error al descargar (revisa yt-dlp, spotdl y ffmpeg).".to_string()
            };
        });
    }

    pub(super) fn music_form(&mut self, ui: &mut egui::Ui, start_open: bool) {
        let open = std::mem::take(&mut self.open_search);
        egui::CollapsingHeader::new("Agregar música")
            .id_salt("aur-download-form")
            .default_open(start_open)
            .open(open.then_some(true))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("aur-download-content")
                    .auto_shrink([false, true])
                    .show(ui, |ui| self.ui_download(ui));
            });
    }

    pub(super) fn poll_images(&mut self, ui: &mut egui::Ui) {
        for (generation, id, image) in self.thumb_rx.try_iter() {
            if generation == self.search_gen.load(Ordering::Acquire) {
                if self.thumbs.len() >= 20 {
                    let current = self.results.lock().unwrap();
                    self.thumbs
                        .retain(|id, _| current.iter().any(|t| &t.id == id));
                }
                self.thumbs.insert(id, (Arc::new(image), None));
            }
        }
        for (id, (image, texture)) in &mut self.thumbs {
            texture.get_or_insert_with(|| {
                ui.ctx().load_texture(
                    format!("search-{id}"),
                    image.clone(),
                    egui::TextureOptions::LINEAR,
                )
            });
        }
    }
    fn ui_download(&mut self, ui: &mut egui::Ui) {
        self.poll_images(ui);
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new("NUEVA MÚSICA")
                .small()
                .color(aur::colors().body),
        );
        ui.heading(
            egui::RichText::new("Descubre y descarga")
                .size(26.0)
                .strong(),
        );
        ui.label(
            egui::RichText::new("Busca una canción o pega un enlace de YouTube o Spotify.")
                .color(aur::colors().body),
        );
        ui.add_space(10.0);
        let (d, t) = *self.progress.lock().unwrap();
        if t > 0 {
            let frac = d as f32 / t as f32;
            egui::Frame::group(ui.style())
                .fill(aur::colors().white)
                .rounding(egui::Rounding::same(14.0))
                .inner_margin(egui::Margin::same(12.0))
                .show(ui, |ui| {
                    ui.label("Canciones descargadas o ya disponibles");
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .text(format!("{d}/{t}  ·  {}%", (frac * 100.0) as u32)),
                    );
                });
        }
        let mut go = false;
        egui::Frame::group(ui.style())
            .fill(aur::colors().white)
            .rounding(egui::Rounding::same(14.0))
            .inner_margin(egui::Margin::symmetric(12.0, 9.0))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    // el botón va primero (a la derecha) para que nunca se salga de la ventana
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let action = if self.is_link() {
                            "Descargar"
                        } else {
                            "Buscar"
                        };
                        if accent_button(ui, action).clicked() {
                            go = true;
                        }
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut self.query)
                                .hint_text("Nombre de canción o enlace…")
                                .desired_width(ui.available_width())
                                .frame(false),
                        );
                        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            go = true;
                        }
                    });
                });
            });
        if go {
            let q = self.query.trim().to_string();
            if self.is_link() {
                self.start_download(q);
            } else {
                self.start_search(q, ui.ctx());
            }
        }
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(self.status.lock().unwrap().clone()).color(aur::colors().body),
        );

        let res = self.results.lock().unwrap().clone();
        let mut to_dl: Option<String> = None;
        if !res.is_empty() {
            ui.label(egui::RichText::new("Resultados · pulsa para descargar").strong());
            egui::ScrollArea::vertical()
                .id_salt("search-results")
                .max_height(390.0)
                .show(ui, |ui| {
                    for track in &res {
                        egui::Frame::group(ui.style())
                            .fill(aur::colors().white)
                            .rounding(egui::Rounding::same(10.0))
                            .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    if let Some(tex) = self.thumb(&track.id) {
                                        ui.add(
                                            egui::Image::new(egui::load::SizedTexture::new(
                                                tex.id(),
                                                egui::vec2(80.0, 60.0),
                                            ))
                                            .rounding(8.0),
                                        );
                                    } else {
                                        let (r, _) = ui.allocate_exact_size(
                                            egui::vec2(80.0, 60.0),
                                            egui::Sense::hover(),
                                        );
                                        aur::placeholder(ui.painter(), r, &track.id);
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if accent_button(ui, "Descargar").clicked() {
                                                to_dl = Some(track.id.clone());
                                            }
                                            ui.with_layout(
                                                egui::Layout::top_down(egui::Align::Min),
                                                |ui| {
                                                    ui.add(
                                                        egui::Label::new(
                                                            egui::RichText::new(&track.title)
                                                                .strong(),
                                                        )
                                                        .truncate(),
                                                    )
                                                    .on_hover_text(&track.title);
                                                    let duration = track
                                                        .duration
                                                        .map(|d| {
                                                            format!(" · {}", fmt_clock(d as f32))
                                                        })
                                                        .unwrap_or_default();
                                                    ui.add(
                                                        egui::Label::new(
                                                            egui::RichText::new(format!(
                                                                "{}{duration}",
                                                                track.uploader
                                                            ))
                                                            .small()
                                                            .color(aur::colors().muted),
                                                        )
                                                        .truncate(),
                                                    );
                                                },
                                            );
                                        },
                                    );
                                });
                            });
                    }
                });
        }
        if let Some(id) = to_dl {
            self.start_download(format!("https://www.youtube.com/watch?v={id}"));
        }
        egui::CollapsingHeader::new("Detalles técnicos")
            .default_open(false)
            .show(ui, |ui| {
                for l in self.log.lock().unwrap().iter().rev().take(8).rev() {
                    ui.monospace(l);
                }
            });
    }
}

impl eframe::App for Downloader {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if let Some(a) = self.appearance.as_mut() {
            a.theme.update(ctx);
        }
        ctx.request_repaint_after(Duration::from_millis(500));
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("DESCARGAS");
            if let Some(a) = self.appearance.as_mut() {
                if a.theme.selector(ui) {
                    a.save();
                }
            }
            ui.separator();
            self.ui_download(ui);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handoff_invalidates_previous_results_without_starting_a_search() {
        let mut d = Downloader::new();
        *d.status.lock().unwrap() = "Buscando...".into();
        d.results.lock().unwrap().push(SearchTrack {
            title: "Anterior".into(),
            id: "1".into(),
            uploader: String::new(),
            duration: None,
            thumbnail: String::new(),
        });
        d.prepare_query("  Better Together  ");
        assert!(d.open_search);
        assert_eq!(d.query, "Better Together");
        assert!(!d.is_link());
        assert!(d.status.lock().unwrap().is_empty());
        assert!(d.results.lock().unwrap().is_empty());
        assert_eq!(d.search_gen.load(Ordering::Acquire), 1);
        d.prepare_query("Better Together");
        assert_eq!(d.search_gen.load(Ordering::Acquire), 1);
    }

    #[test]
    fn compact_form_shows_the_query_and_action_above_the_player() {
        let ctx = egui::Context::default();
        theme(&ctx);
        configure_fonts(&ctx);
        let mut d = Downloader::new();
        d.prepare_query("Better Together");
        for frame in 0..3 {
            let area = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(620., 275.));
            let input = egui::RawInput {
                screen_rect: Some(area),
                time: Some(frame as f64),
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| d.music_form(ui, false));
            });
            if frame == 2 {
                for text in ["Better Together", "Buscar"] {
                    assert!(
                        output.shapes.iter().any(|shape| {
                            let egui::Shape::Text(t) = &shape.shape else {
                                return false;
                            };
                            t.galley.text() == text
                                && area
                                    .intersect(shape.clip_rect)
                                    .contains_rect(t.visual_bounding_rect())
                        }),
                        "missing or clipped: {text}"
                    );
                }
            }
        }
        assert!(!d.open_search);
        assert!(d.status.lock().unwrap().is_empty());
    }

    #[test]
    fn preparing_a_link_keeps_the_active_download_visible() {
        let mut d = Downloader::new();
        *d.status.lock().unwrap() = "Descargando...".into();
        for input in ["https://example.org/track", "spotify:track:123"] {
            d.prepare_query(input);
            assert!(d.is_link());
            assert_eq!(*d.status.lock().unwrap(), "Descargando...");
        }
    }
}
