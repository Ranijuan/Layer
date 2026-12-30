//! Edición de la cola y controles de sincronización de letras.
use super::*;
use queue::Item;

impl Player {
    pub fn queue_window(&mut self, ctx: &egui::Context) {
        if !self.mixer.open {
            return;
        }
        let mut open = true;
        egui::Window::new("Cola de reproducción")
            .open(&mut open)
            .collapsible(false)
            .default_width(560.)
            .max_width((ctx.screen_rect().width() - 70.).min(780.))
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.spacing_mut().button_padding = egui::vec2(9., 6.);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Importar lista").clicked() {
                        self.mixer.imports.open = true;
                        self.mixer.open = false;
                    }
                    ui.menu_button("Mis colas", |ui| {
                        let names = self.mixer.presets.keys().cloned().collect::<Vec<_>>();
                        if names.is_empty() {
                            ui.label("Guarda tu primera cola abajo.");
                        }
                        egui::ScrollArea::vertical()
                            .max_height(240.)
                            .id_salt("colas")
                            .show(ui, |ui| {
                                for name in names {
                                    if ui.button(&name).clicked() {
                                        let queue = queue::Queue::load(
                                            &self.mixer.presets[&name],
                                            &music_dir(),
                                            None,
                                        );
                                        if queue.tracks.is_empty() {
                                            self.mixer.notice =
                                                "Ya no se encuentran las canciones.".into();
                                        } else {
                                            for item in queue.tracks {
                                                self.mixer.queue.enqueue(item, true);
                                            }
                                            self.mixer.save();
                                            self.mixer.notice =
                                                format!("Añadida a continuación · {name}");
                                        }
                                        ui.close_menu();
                                    }
                                }
                            });
                    });
                    if ui
                        .button(format!("Precarga: {}", self.mixer.preload.mode.label()))
                        .on_hover_text("Cambiar modo de precarga en línea")
                        .clicked()
                    {
                        self.mixer.preload.mode = self.mixer.preload.mode.next();
                        if self.mixer.preload.mode == preload::PreloadMode::Off {
                            self.mixer.preload.cancel_active();
                        }
                    }
                    if ui.button("Vaciar siguientes").clicked() {
                        let q = &mut self.mixer.queue;
                        q.tracks.truncate(q.next_index());
                        q.rearranged();
                        self.mixer.save();
                    }
                    if !self.mixer.active && self.online.stream.is_some() && !self.aur.offline {
                        if accent_button(ui, "Reintentar en línea").clicked() {
                            self.retry_online();
                        }
                        if self.mixer.queue.next_index() < self.mixer.queue.tracks.len()
                            && ui.button("Siguiente").clicked()
                        {
                            self.advance(1, false);
                        }
                    } else if self.mixer.loading && self.online.stream.is_some() {
                        if ui.button("Cancelar conexión").clicked() {
                            self.pause_queue("Conexión cancelada.");
                        }
                    } else if !self.mixer.active
                        && !self.mixer.queue.tracks.is_empty()
                        && accent_button(ui, "Reproducir").clicked()
                    {
                        self.toggle_playback(None);
                    }
                });
                if !self.mixer.notice.is_empty() {
                    ui.label(&self.mixer.notice);
                }
                if let Some(item) = self.mixer.current() {
                    ui.separator();
                    ui.label(
                        egui::RichText::new("AHORA")
                            .small()
                            .color(aur::colors().accent_text()),
                    );
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(item.label()).font(aur::semibold(17.)),
                        )
                        .truncate(),
                    );
                }
                let start = self.mixer.queue.next_index();
                let count = self.mixer.queue.tracks.len() - start;
                ui.label(
                    egui::RichText::new(format!("A CONTINUACIÓN   ·   {count}"))
                        .small()
                        .color(aur::colors().body),
                );
                if count == 0 {
                    ui.label("Añade canciones con el menú ⋯ o desde los resultados en línea.");
                }
                let mut action = None;
                egui::ScrollArea::vertical()
                    .max_height((ctx.screen_rect().height() - 315.).clamp(100., 430.))
                    .auto_shrink([false, true])
                    .show_rows(ui, 34., count, |ui, range| {
                        for row in range {
                            let i = start + row;
                            let item = &self.mixer.queue.tracks[i];
                            ui.horizontal(|ui| {
                                ui.set_height(34.);
                                ui.spacing_mut().item_spacing.x = 5.;
                                if ui
                                    .add_enabled(self.can_play(item), egui::Button::new("▶"))
                                    .on_hover_text("Reproducir ahora")
                                    .clicked()
                                {
                                    action = Some((i, 0));
                                }
                                ui.label(
                                    egui::RichText::new(if matches!(item, Item::Local(_)) {
                                        "Local"
                                    } else {
                                        "En línea"
                                    })
                                    .small()
                                    .color(aur::colors().accent_text()),
                                );
                                ui.add_sized(
                                    egui::vec2((ui.available_width() - 124.).max(50.), 30.),
                                    egui::Label::new(item.label()).truncate(),
                                )
                                .on_hover_text(item.label());
                                for (k, label, enabled, hint) in [
                                    (1, "↑", row > 0, "Subir"),
                                    (2, "↓", row + 1 < count, "Bajar"),
                                    (3, "×", true, "Quitar de la cola"),
                                ] {
                                    if ui
                                        .add_enabled(enabled, egui::Button::new(label))
                                        .on_hover_text(hint)
                                        .clicked()
                                    {
                                        action = Some((i, k));
                                    }
                                }
                            });
                        }
                    });
                if let Some((i, k)) = action {
                    if k == 0 {
                        self.play_index(i);
                    } else {
                        let q = &mut self.mixer.queue;
                        if k == 3 {
                            q.remove_at(i);
                            if i < start + q.priority {
                                q.priority -= 1;
                            }
                        } else {
                            q.swap_at(i, if k == 1 { i - 1 } else { i + 1 });
                        }
                        q.rearranged();
                        self.mixer.save();
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.mixer.name)
                            .hint_text("Nombre de la cola")
                            .desired_width(235.)
                            .char_limit(80),
                    );
                    let name = self.mixer.name.trim();
                    if ui
                        .add_enabled(
                            !name.is_empty() && count > 0 && !self.mixer.presets.contains_key(name),
                            egui::Button::new("Guardar siguientes"),
                        )
                        .on_hover_text("Guarda las próximas canciones en Mis colas")
                        .clicked()
                    {
                        let items = self.mixer.queue.tracks[start..]
                            .iter()
                            .map(Item::encode)
                            .collect::<Vec<_>>();
                        self.mixer
                            .presets
                            .insert(name.to_owned(), serde_json::json!({"tracks":items}));
                        let saved = atomic_write(
                            &conf_dir().join("layer-colas.json"),
                            &serde_json::json!(self.mixer.presets).to_string(),
                        );
                        self.mixer.notice = if saved.is_ok() {
                            format!("Cola guardada · {name}")
                        } else {
                            "Error al guardar la cola".into()
                        };
                        self.mixer.name.clear();
                    }
                });
            });
        self.mixer.open &= open;
    }
    pub fn store_offset(&mut self, delta: f32) {
        if let Some(Item::Video(track)) = self.mixer.current() {
            let key = format!("yt:{}", track.id);
            self.mixer.offset = (delta * 1000.).round() / 1000.;
            self.mixer.offsets.insert(key, self.mixer.offset.into());
            write_atomic(
                &conf_dir().join("layer-desfases.json"),
                &serde_json::json!(self.mixer.offsets).to_string(),
            );
        }
    }
    pub fn offset_controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding = egui::vec2(7., 4.);
            let timed = !self.synced_lyrics.lock().unwrap().is_empty();
            if !timed {
                if ui
                    .button("Sincronizar con este video")
                    .on_hover_text("La duración difiere. Pulsa el verso que está sonando.")
                    .clicked()
                {
                    *self.synced_lyrics.lock().unwrap() = Arc::new(self.mixer.manual.clone());
                    *self.lyrics_status.lock().unwrap() = "Sincronizada · ajuste manual".into();
                    self.mixer.adjust = true;
                }
                return;
            }
            if self.mixer.adjust {
                ui.label("Pulsa el verso que suena");
                if ui.button("Cancelar").clicked() {
                    self.mixer.adjust = false;
                }
                return;
            }
            if ui
                .button("Alinear verso")
                .on_hover_text("Haz clic en la línea que se oye ahora")
                .clicked()
            {
                self.mixer.adjust = true;
            }
            if ui
                .button("−0,5")
                .on_hover_text("Adelantar la letra")
                .clicked()
            {
                self.store_offset(self.mixer.offset - 0.5);
            }
            if ui
                .button(format!("{:+.1} s", self.mixer.offset))
                .on_hover_text("Restablecer el ajuste")
                .clicked()
            {
                self.store_offset(0.);
            }
            if ui
                .button("+0,5")
                .on_hover_text("Retrasar la letra")
                .clicked()
            {
                self.store_offset(self.mixer.offset + 0.5);
            }
        });
    }
}
