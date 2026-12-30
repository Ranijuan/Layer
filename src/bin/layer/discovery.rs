//! Resultados remotos bajo demanda. Las miniaturas viven en memoria.
use super::*;
use egui::{pos2, vec2, Align2, FontId, Rect, Sense, Ui};

impl Player {
    pub(super) fn save_menu(&mut self, ui: &mut Ui, track: &SearchTrack) {
        ui.add_enabled_ui(!self.aur.offline && !self.online.saves.busy(), |ui| {
            ui.menu_button("Guardar", |ui| {
                ui.set_min_width(195.);
                for (label, video) in [
                    ("Solo audio · MP3", false),
                    ("Audio + video · hasta 1080p", true),
                ] {
                    if ui.button(label).clicked() {
                        self.online.notice.clear();
                        self.online.saves.start(track.clone(), video, ui.ctx());
                        ui.close_menu();
                    }
                }
            });
        });
    }

    fn first_online_search(&mut self, ui: &mut Ui) {
        let width = ui.available_width().min(570.);
        let offset = (ui.available_width() - width) / 2.;
        ui.add_space(((ui.available_height() - 220.) * 0.35).max(0.));
        ui.horizontal(|ui| {
            ui.add_space(offset);
            egui::Frame::none()
                .fill(colors().white)
                .rounding(22.)
                .inner_margin(egui::Margin::same(24.))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width((width - 60.).max(240.));
                        ui.label(egui::RichText::new("En línea  ·  YouTube").color(colors().body));
                        ui.add_space(6.);
                        ui.label(
                            egui::RichText::new("Busca tu primera canción").font(semibold(25.)),
                        );
                        ui.label(
                            "Escribe un título o artista. Luego pulsa Escuchar en los resultados.",
                        );
                        ui.add_space(14.);
                        ui.horizontal(|ui| self.search_bar(ui, true, ui.available_width()));
                        ui.add_space(8.);
                        ui.label(
                            egui::RichText::new(
                                "¿Ya tienes canciones en el equipo? Abre Mi música.",
                            )
                            .color(colors().body),
                        );
                    });
                });
        });
    }

    pub(super) fn online_results(&mut self, ui: &mut Ui) {
        if self.aur.offline {
            return;
        }
        if !self.aur.searched_online {
            self.first_online_search(ui);
            return;
        }
        let tracks = self.online.search.search_results();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("En línea").font(semibold(29.)));
            if self.online.stream.is_some() {
                if self.mixer.loading {
                    ui.spinner();
                    ui.label("Conectando al audio…");
                } else if !self.mixer.active && ui.button("Reintentar audio").clicked() {
                    self.retry_online();
                }
            }
        });
        if let Some(label) = self.mixer.imports.hint().map(str::to_owned) {
            ui.horizontal(|ui| {
                if ui.button("‹ Volver a la lista").clicked() {
                    self.mixer.imports.pending = None;
                    self.mixer.imports.open = true;
                }
                ui.add(egui::Label::new(format!("Elige una versión · {label}")).truncate());
            });
        } else if self.online.saves.busy() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.add(egui::Label::new(&self.online.saves.label).truncate());
            });
        } else if !self.online.notice.is_empty() {
            ui.label(egui::RichText::new(&self.online.notice).color(colors().body));
        }
        if tracks.is_empty() {
            let msg = self.online.search.message();
            let area = ui.available_rect_before_wrap();
            let center = area.center();
            let p = ui.painter();
            p.circle_filled(
                center - vec2(0., 47.),
                32.,
                colors().bg.lerp_to_gamma(accent(), 0.17),
            );
            draw_icon(p, Icon::Play, center - vec2(-2., 47.), 12., accent());
            let label = if msg.is_empty() {
                "Escucha antes de guardar"
            } else {
                &msg
            };
            let text = p.layout(
                label.into(),
                semibold(21.),
                colors().ink,
                (area.width() - 24.).min(650.),
            );
            p.galley(center - vec2(text.size().x / 2., 0.), text, colors().ink);
            if msg.is_empty() {
                p.text(
                    center + vec2(0., 52.),
                    Align2::CENTER_CENTER,
                    "Busca una canción o artista en YouTube y pulsa Enter.",
                    FontId::proportional(15.),
                    colors().body,
                );
            }
            return;
        }
        ui.add(
            egui::Label::new(
                egui::RichText::new(format!(
                    "YouTube   ·   {} resultados para «{}»",
                    tracks.len(),
                    self.online.query
                ))
                .color(colors().body),
            )
            .truncate(),
        );
        egui::ScrollArea::vertical()
            .id_salt(("online-results", &self.online.query))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.;
                let width = (ui.available_width() - 12.).max(1.);
                for track in &tracks {
                    let selected = matches!(self.mixer.current(),
                        Some(queue::Item::Video(t)) if t.id == track.id);
                    let (rect, _) = ui.allocate_exact_size(vec2(width, 86.), Sense::hover());
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let hit = Rect::from_min_max(rect.min, rect.max - vec2(154., 0.));
                    let response = ui
                        .interact(hit, ui.id().with(("listen", &track.id)), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    let p = ui.painter_at(rect);
                    let fill = if selected {
                        colors().white.lerp_to_gamma(accent(), 0.16)
                    } else if response.hovered() {
                        colors().soft
                    } else {
                        colors().white
                    };
                    p.rect_filled(rect, 15., fill);
                    let art = Rect::from_min_size(rect.min + vec2(10., 10.), vec2(96., 66.));
                    if let Some(texture) = self.online.search.thumb(&track.id) {
                        egui::Image::new((texture.id(), art.size()))
                            .uv(cover_uv_for_texture(texture.size_vec2(), art.size(), 0.5))
                            .rounding(9.)
                            .paint_at(ui, art);
                    } else {
                        placeholder(&p, art, &track.title);
                    }
                    let button = pos2(hit.right() - 52., rect.center().y);
                    let playing = selected && self.playing_flag.load(Ordering::Acquire);
                    let starting = selected && self.mixer.loading && self.online.stream.is_some();
                    p.circle_filled(
                        button,
                        20.,
                        if response.hovered() || selected {
                            accent()
                        } else {
                            colors().soft
                        },
                    );
                    p.text(
                        button + vec2(0., 29.),
                        Align2::CENTER_CENTER,
                        if starting {
                            "Cancelar"
                        } else if playing {
                            "Pausar"
                        } else {
                            "Escuchar"
                        },
                        semibold(11.),
                        colors().ink,
                    );
                    draw_icon(
                        &p,
                        if playing || starting {
                            Icon::Pause
                        } else {
                            Icon::Play
                        },
                        button,
                        8.,
                        if selected || response.hovered() {
                            colors().on_accent
                        } else {
                            colors().ink
                        },
                    );
                    let x = art.right() + 16.;
                    let limit = (button.x - 44. - x).max(1.);
                    let subtitle = format!(
                        "{}  ·  {}",
                        track.uploader,
                        track
                            .duration
                            .map(|t| fmt_clock(t as f32))
                            .unwrap_or_else(|| "En línea".into())
                    );
                    for (text, font, color, y) in [
                        (&track.title, semibold(16.), colors().ink, -21.),
                        (&subtitle, FontId::proportional(14.), colors().body, 5.),
                    ] {
                        let label = single_line(&p, text, font, color, limit);
                        p.galley(pos2(x, rect.center().y + y), label, color);
                    }
                    if response.on_hover_text(&track.title).clicked() {
                        if selected {
                            self.toggle_playback(None)
                        } else {
                            self.listen(track.clone())
                        }
                    }
                    let menu = Rect::from_center_size(
                        rect.right_center() - vec2(76., 0.),
                        vec2(142., 42.),
                    );
                    let mut row =
                        ui.new_child(egui::UiBuilder::new().max_rect(menu).id_salt(&track.id));
                    row.spacing_mut().button_padding = vec2(12., 9.);
                    row.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.;
                        if self.mixer.imports.pending.is_some() {
                            if ui.button("Elegir").clicked() {
                                self.mixer.imports.choose(track);
                            }
                        } else {
                            self.save_menu(ui, track);
                        }
                        if ui
                            .button("+")
                            .on_hover_text("Añadir al final de la cola")
                            .clicked()
                        {
                            self.enqueue(queue::Item::Video(track.clone()), false);
                        }
                        ui.menu_button("•••", |ui| {
                            if ui.button("Reproducir ahora").clicked() {
                                self.play_now(queue::Item::Video(track.clone()));
                                ui.close_menu();
                            }
                            if ui.button("Reproducir a continuación").clicked() {
                                self.enqueue(queue::Item::Video(track.clone()), true);
                                ui.close_menu();
                            }
                            if ui.button("Añadir a la cola").clicked() {
                                self.enqueue(queue::Item::Video(track.clone()), false);
                                ui.close_menu();
                            }
                        });
                    });
                }
            });
    }
}
