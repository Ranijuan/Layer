//! Filas, playlists y vistas de biblioteca.
use super::*;

impl Player {
    /// Las primeras filas entran una tras otra al abrir una lista.
    pub(super) fn song_row(
        &mut self,
        ui: &mut egui::Ui,
        p: &PathBuf,
        subtitle: &str,
        current: bool,
        show_file_size: bool,
    ) -> RowOut {
        let delay = self.aur.next_row().min(14) as f32 * 0.028;
        let t = motion::enter(ui.ctx(), self.aur.rows_elapsed(), delay, 0.24);
        let opacity = ui.opacity();
        ui.set_opacity(opacity * t);
        let out = self.song_row_content(ui, p, subtitle, current, show_file_size, 16. * (1. - t));
        ui.set_opacity(opacity);
        out
    }

    fn song_row_content(
        &mut self,
        ui: &mut egui::Ui,
        p: &PathBuf,
        subtitle: &str,
        current: bool,
        show_file_size: bool,
        shift: f32,
    ) -> RowOut {
        let mut out = RowOut::default();
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, ROW_H), egui::Sense::hover());
        if !ui.is_rect_visible(rect) {
            return out;
        }
        let rect = rect.translate(egui::vec2(shift, 0.));
        let resp = ui.interact(rect, ui.id().with(("fila", p)), egui::Sense::click());
        let hover = motion::toggle(ui.ctx(), resp.id.with("hover"), resp.hovered(), 0.12);
        let fill = if current {
            aur::colors().bg.lerp_to_gamma(accent(), 0.15)
        } else {
            aur::colors().bg.lerp_to_gamma(aur::colors().soft, hover)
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
        let name = song_name(p);
        self.aur_cover(ui, cover_rect, Some(p), &name);
        if current {
            let playing = self.playing_flag.load(Ordering::Acquire);
            motion::bars(ui, cover_rect, playing, accent());
        }

        let text_rect = egui::Rect::from_min_max(
            egui::pos2(cover_rect.right() + 10.0, rect.top() + 8.0),
            egui::pos2(
                rect.right() - if show_file_size { 210.0 } else { 122.0 },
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
                egui::RichText::new(aur::display_title(&name, subtitle))
                    .font(aur::semibold(14.))
                    .color(aur::colors().ink),
            )
            .truncate(),
        );
        tui.add(
            egui::Label::new(
                egui::RichText::new(subtitle)
                    .size(12.5)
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
        if show_file_size {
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
        bui.menu_button("•••", |ui| {
            ui.set_min_width(200.0);
            if ui.button("Reproducir a continuación").clicked() {
                self.enqueue(queue::Item::Local(p.clone()), true);
                ui.close_menu();
            }
            if ui.button("Añadir a la cola").clicked() {
                self.enqueue(queue::Item::Local(p.clone()), false);
                ui.close_menu();
            }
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

    // ---------- vista: biblioteca ----------
    pub(super) fn ui_playlist(
        &mut self,
        ui: &mut egui::Ui,
        name: String,
        current: Option<PathBuf>,
    ) {
        let songs = self.playlist_songs(&name);
        let mut play_all = false;
        aur::section_banner(
            ui,
            &name,
            &format!("Playlist  ·  {} canciones", songs.len()),
            accent(),
            |ui| {
                if accent_button(ui, "Reproducir").clicked() {
                    play_all = true;
                }
            },
        );
        let mut ask_del = false;
        let mut do_del = false;
        let mut no_del = false;
        ui.horizontal(|ui| {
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
            self.play_first(songs.clone());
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
