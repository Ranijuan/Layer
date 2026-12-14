//! Filas, playlists y vistas de biblioteca.
use super::*;

impl Player {
    pub(super) fn song_row(
        &mut self,
        ui: &mut egui::Ui,
        p: &PathBuf,
        subtitle: &str,
        current: bool,
        can_delete: bool,
    ) -> RowOut {
        let mut out = RowOut::default();
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, ROW_H), egui::Sense::hover());
        if !ui.is_rect_visible(rect) {
            return out;
        }
        let resp = ui.interact(rect, ui.id().with(("fila", p)), egui::Sense::click());
        let fill = if resp.hovered() || current {
            aur::colors().soft
        } else {
            aur::colors().bg
        };
        ui.painter().rect_filled(rect, 11.0, fill);
        if current {
            ui.painter().circle_filled(
                egui::pos2(rect.left() + 3.0, rect.center().y),
                2.5,
                accent(),
            );
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            out.play = true;
        }

        let cover_rect = egui::Rect::from_min_size(
            rect.min + egui::vec2(8.0, (ROW_H - 42.0) / 2.0),
            egui::vec2(42.0, 42.0),
        );
        if resp.clicked()
            && resp
                .interact_pointer_pos()
                .is_some_and(|pos| cover_rect.contains(pos))
        {
            // Abrir la canción actual conserva su posición y su cola.
            out.play = !current;
            self.open_player();
        }
        if let Some(tex) = self.cover(ui.ctx(), p) {
            ui.painter().image(
                tex.id(),
                cover_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        } else {
            ui.painter()
                .rect_filled(cover_rect, 8.0, aur::colors().soft);
            ui.painter().text(
                cover_rect.center(),
                egui::Align2::CENTER_CENTER,
                "♪",
                egui::FontId::proportional(22.0),
                aur::colors().body,
            );
        }

        let text_rect = egui::Rect::from_min_max(
            egui::pos2(cover_rect.right() + 10.0, rect.top() + 8.0),
            egui::pos2(
                rect.right() - if can_delete { 210.0 } else { 122.0 },
                rect.bottom() - 4.0,
            ),
        );
        let mut tui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(text_rect)
                .id_salt(("fila-texto", p)),
        );
        tui.set_clip_rect(text_rect.intersect(ui.clip_rect()));
        tui.spacing_mut().item_spacing.y = 3.0;
        tui.add(
            egui::Label::new(
                egui::RichText::new(song_name(p))
                    .size(14.0)
                    .color(aur::colors().ink),
            )
            .truncate(),
        );
        tui.add(
            egui::Label::new(
                egui::RichText::new(subtitle)
                    .size(11.0)
                    .color(aur::colors().muted),
            )
            .truncate(),
        );
        let like_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 77.0, rect.center().y),
            egui::vec2(40.0, 38.0),
        );
        let mut like_ui = ui.new_child(egui::UiBuilder::new().max_rect(like_rect));
        self.aur_like(&mut like_ui, p);
        if can_delete {
            let size = fs::metadata(p)
                .map(|m| human_size(m.len()))
                .unwrap_or_default();
            ui.painter().text(
                egui::pos2(rect.right() - 120.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                size,
                egui::FontId::proportional(11.0),
                aur::colors().muted,
            );
        }

        // menú ⋯
        let fname = file_name(p);
        let pls: Vec<(String, bool)> = self
            .playlists
            .iter()
            .map(|n| {
                (
                    n.clone(),
                    self.pl_files
                        .get(n)
                        .map(|v| v.contains(&fname))
                        .unwrap_or(false),
                )
            })
            .collect();
        let btn_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 26.0, rect.center().y),
            egui::vec2(34.0, 30.0),
        );
        let mut bui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(btn_rect)
                .id_salt(("fila-menu", p))
                .layout(egui::Layout::centered_and_justified(
                    egui::Direction::LeftToRight,
                )),
        );
        bui.menu_button("⋯", |ui| {
            ui.set_min_width(200.0);
            if ui.button("▶  Reproducir").clicked() {
                out.play = true;
                ui.close_menu();
            }
            ui.separator();
            ui.label(
                egui::RichText::new("PLAYLISTS")
                    .small()
                    .color(aur::colors().body),
            );
            if pls.is_empty() {
                ui.label("Aún no tienes playlists");
            }
            for (name, has) in &pls {
                let label = if *has {
                    format!("✔  {name}")
                } else {
                    format!("      {name}")
                };
                if ui.button(label).clicked() {
                    out.toggle = Some(name.clone());
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui.button("＋  Nueva playlist…").clicked() {
                out.new_pl = true;
                ui.close_menu();
            }
            if can_delete {
                ui.separator();
                if ui.button("✖  Borrar archivo…").clicked() {
                    out.delete = true;
                    ui.close_menu();
                }
            }
        });
        out
    }

    pub(super) fn show_msg(&mut self, ui: &mut egui::Ui) {
        if let Some((ok, text)) = self.msg.clone() {
            ui.horizontal(|ui| {
                let color = if ok {
                    aur::colors().body
                } else {
                    egui::Color32::from_rgb(160, 48, 48)
                };
                ui.colored_label(color, text);
                if ui.small_button("✕").clicked() {
                    self.msg = None;
                }
            });
        }
    }

    // ---------- vista: música ----------
    pub(super) fn ui_duplicates(&mut self, ui: &mut egui::Ui) {
        if self.duplicate_groups.is_empty() {
            return;
        }
        let groups = self.duplicate_groups.clone();
        let extras: Vec<PathBuf> = groups
            .iter()
            .flat_map(|g| g.iter().skip(1).cloned())
            .collect();
        egui::Frame::group(ui.style())
            .fill(egui::Color32::from_rgb(43, 31, 34))
            .rounding(egui::Rounding::same(12.0))
            .inner_margin(egui::Margin::same(10.0))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{} grupos repetidos", groups.len()))
                            .strong()
                            .color(accent()),
                    );
                    if ui.button("Borrar todas las copias extra").clicked() {
                        self.pending_delete = Some(extras.clone());
                    }
                });
                if let Some(paths) = self.pending_delete.clone() {
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 190, 150),
                        format!(
                            "¿Borrar {} archivos? Se queda la primera copia de cada grupo.",
                            paths.len()
                        ),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Sí, borrar").clicked() {
                            self.delete_files(&paths);
                            self.pending_delete = None;
                        }
                        if ui.button("Cancelar").clicked() {
                            self.pending_delete = None;
                        }
                    });
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .id_salt("repetidos")
                    .show(ui, |ui| {
                        for group in &groups {
                            ui.label(egui::RichText::new(song_name(&group[0])).strong());
                            for (k, p) in group.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    let size = fs::metadata(p)
                                        .map(|m| human_size(m.len()))
                                        .unwrap_or_default();
                                    ui.label(format!("{}  ·  {}", file_name(p), size));
                                    if k == 0 {
                                        ui.label(
                                            egui::RichText::new("(se queda)")
                                                .small()
                                                .color(egui::Color32::from_rgb(160, 230, 170)),
                                        );
                                    }
                                    if self.dup_one.as_ref() == Some(p) {
                                        if ui.button("Sí, borrar").clicked() {
                                            self.delete_files(std::slice::from_ref(p));
                                            self.dup_one = None;
                                        }
                                        if ui.button("No").clicked() {
                                            self.dup_one = None;
                                        }
                                    } else if ui.small_button("Borrar").clicked() {
                                        self.dup_one = Some(p.clone());
                                    }
                                });
                            }
                            ui.add_space(6.0);
                        }
                    });
            });
    }

    // ---------- vista: biblioteca ----------
    pub(super) fn ui_playlist(
        &mut self,
        ui: &mut egui::Ui,
        name: String,
        current: Option<PathBuf>,
    ) {
        ui.heading(name.clone());
        let songs = self.playlist_songs(&name);
        let mut play_all = false;
        let mut ask_del = false;
        let mut do_del = false;
        let mut no_del = false;
        ui.horizontal(|ui| {
            if ui.button("Tocar todo").clicked() {
                play_all = true;
            }
            if self.confirm_pl {
                ui.label("¿Borrar la playlist?");
                if ui.button("Sí").clicked() {
                    do_del = true;
                }
                if ui.button("No").clicked() {
                    no_del = true;
                }
            } else if ui.button("Borrar playlist").clicked() {
                ask_del = true;
            }
        });
        ui.label(format!("{} canciones", songs.len()));
        self.show_msg(ui);
        ui.separator();

        let mut actions: Vec<(usize, RowOut)> = Vec::new();
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show_rows(ui, ROW_H, songs.len(), |ui, range| {
                for i in range {
                    let p = &songs[i];
                    let sub = self.subtitle_for(p);
                    let cur = current.as_deref() == Some(p.as_path());
                    let out = self.song_row(ui, p, &sub, cur, false);
                    actions.push((i, out));
                }
            });
        for (i, out) in actions {
            if self.apply_row(&songs[i], out) {
                self.play_list(songs.clone(), i);
            }
        }
        if play_all && !songs.is_empty() {
            let start = if self.shuffle {
                rand_below(songs.len())
            } else {
                0
            };
            self.play_list(songs.clone(), start);
        }
        if ask_del {
            self.confirm_pl = true;
        }
        if no_del {
            self.confirm_pl = false;
        }
        if do_del {
            delete_playlist(&name);
            self.confirm_pl = false;
            self.refresh_playlists();
            self.view = View::Musica;
        }
    }

    // ---------- vista: letras ----------
}
