//! Búsqueda y ventana de descargas.
use super::*;

// =====================================================
//  VENTANA DE DESCARGAS (teto-player --descargas)
// =====================================================
pub(super) struct Downloader {
    query: String,
    status: Arc<Mutex<String>>,
    results: Arc<Mutex<Vec<SearchTrack>>>,
    search_gen: Arc<AtomicU64>,
    thumb_tx: mpsc::Sender<(u64, String, egui::ColorImage)>,
    thumb_rx: mpsc::Receiver<(u64, String, egui::ColorImage)>,
    thumbs: HashMap<String, egui::TextureHandle>,
    pub(super) appearance: Option<aur::State>,
    log: Arc<Mutex<Vec<String>>>,
    progress: Arc<Mutex<(u32, u32)>>,
}

impl Downloader {
    pub(super) fn new() -> Self {
        let (thumb_tx, thumb_rx) = mpsc::channel();
        Self {
            query: String::new(),
            status: Arc::new(Mutex::new(String::new())),
            results: Arc::new(Mutex::new(vec![])),
            search_gen: Arc::new(AtomicU64::new(0)),
            thumb_tx,
            thumb_rx,
            thumbs: HashMap::new(),
            appearance: None,
            log: Arc::new(Mutex::new(vec![])),
            progress: Arc::new(Mutex::new((0, 0))),
        }
    }

    fn start_search(&mut self, q: String, ctx: &egui::Context) {
        if q.is_empty() {
            return;
        }
        let results = self.results.clone();
        let status = self.status.clone();
        let generation = self.search_gen.fetch_add(1, Ordering::AcqRel) + 1;
        let gen_ref = self.search_gen.clone();
        let tx = self.thumb_tx.clone();
        let ctx = ctx.clone();
        results.lock().unwrap().clear();
        self.thumbs.clear();
        *status.lock().unwrap() = "Buscando...".into();
        thread::spawn(move || match yt_search_tracks(&q) {
            Ok(list) => {
                if gen_ref.load(Ordering::Acquire) != generation {
                    return;
                }
                *results.lock().unwrap() = list.clone();
                *status.lock().unwrap() = if list.is_empty() {
                    "No encontré resultados. Prueba título y artista."
                } else {
                    "Comprueba la portada y el canal antes de descargar."
                }
                .into();
                ctx.request_repaint();
                let dir = home().join(".cache/teto-player/busquedas");
                let _ = fs::create_dir_all(&dir);
                for track in list {
                    if gen_ref.load(Ordering::Acquire) != generation {
                        break;
                    }
                    let path = dir.join(format!("{}.jpg", track.id));
                    let bytes = fs::read(&path).ok().or_else(|| {
                        let o = Command::new("curl")
                            .args([
                                "-fsSL",
                                "--max-time",
                                "5",
                                "--max-filesize",
                                "2097152",
                                &track.thumbnail,
                            ])
                            .output()
                            .ok()?;
                        if !o.status.success() {
                            return None;
                        }
                        Some(o.stdout)
                    });
                    if let Some(bytes) = bytes {
                        if let Ok(img) = image::load_from_memory(&bytes) {
                            let img = img.thumbnail(192, 192).to_rgba8();
                            if !path.exists() {
                                let _ = fs::write(&path, &bytes);
                            }
                            let ci = egui::ColorImage::from_rgba_unmultiplied(
                                [img.width() as usize, img.height() as usize],
                                img.as_raw(),
                            );
                            if tx.send((generation, track.id, ci)).is_err() {
                                break;
                            }
                            ctx.request_repaint();
                        }
                    }
                }
            }
            Err(e) => {
                if gen_ref.load(Ordering::Acquire) == generation {
                    *status.lock().unwrap() = e;
                    ctx.request_repaint();
                }
            }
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
            let ok = download_any(&target, |line| {
                if let Some(p) = parse_progress(&line) {
                    *progress.lock().unwrap() = p;
                }
                let mut l = log.lock().unwrap();
                l.push(line);
                if l.len() > 30 {
                    l.remove(0);
                }
            });
            *status.lock().unwrap() = if ok {
                "Listo. Ya aparece en el player.".to_string()
            } else {
                "Error al descargar (revisa yt-dlp, spotdl y ffmpeg).".to_string()
            };
        });
    }

    pub(super) fn ui_download(&mut self, ui: &mut egui::Ui) {
        for (generation, id, image) in self.thumb_rx.try_iter() {
            if generation == self.search_gen.load(Ordering::Acquire) {
                self.thumbs.insert(
                    id.clone(),
                    ui.ctx().load_texture(
                        format!("search-{id}"),
                        image,
                        egui::TextureOptions::LINEAR,
                    ),
                );
            }
        }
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
                    ui.label("Descarga en curso");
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
                        if accent_button(ui, "Buscar").clicked() {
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
            if q.starts_with("http") || q.starts_with("spotify:") {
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
                                    if let Some(tex) = self.thumbs.get(&track.id) {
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
        egui::CollapsingHeader::new("Terminal")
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
