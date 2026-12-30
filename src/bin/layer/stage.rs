//! Composición compartida de Reproductor y Letra.
use super::*;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};

// Un degradado de cuatro vértices usa el color de la portada ya cargada.
pub(super) fn wash(p: &egui::Painter, area: Rect, tint: Color32, base: Color32) {
    let mut mesh = egui::Mesh::default();
    for (corner, weight) in [
        (area.left_top(), 0.31),
        (area.right_top(), 0.09),
        (area.right_bottom(), 0.03),
        (area.left_bottom(), 0.12),
    ] {
        mesh.colored_vertex(corner, base.lerp_to_gamma(tint, weight));
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(mesh);
}

pub(super) fn follow(ui: &mut Ui, area: Rect, id: egui::Id, target: f32, end: f32) -> f32 {
    let automatic = ui
        .ctx()
        .animate_value_with_time(id.with("position"), target, 0.24);
    let mut manual = ui.ctx().data(|d| d.get_temp::<f32>(id));
    if ui.rect_contains_pointer(area) {
        let dy = ui.input(|input| input.smooth_scroll_delta.y);
        if dy.abs() > 0.01 {
            manual = Some((manual.unwrap_or(automatic) - dy).clamp(0., end));
        }
    }
    if let Some(offset) = manual {
        ui.ctx().data_mut(|d| d.insert_temp(id, offset));
        return offset;
    }
    automatic
}

pub(super) fn resume_button(ui: &mut Ui, area: Rect, id: egui::Id) {
    if ui.ctx().data(|d| d.get_temp::<f32>(id)).is_some() {
        let rect = Rect::from_min_size(area.right_top() - vec2(132., -3.), vec2(126., 34.));
        if ui
            .put(
                rect,
                egui::Button::new(egui::RichText::new("Sincronizar").color(colors().on_accent))
                    .fill(accent())
                    .rounding(18.),
            )
            .clicked()
        {
            ui.ctx().data_mut(|d| d.remove::<f32>(id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lyric_scroll_stays_manual_until_resume_is_pressed() {
        let ctx = egui::Context::default();
        let id = egui::Id::new("scroll-test");
        let frame = |target: f32, events: Vec<egui::Event>| {
            let mut position = 0.;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(760., 600.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let area = ui.available_rect_before_wrap();
                        position = follow(ui, area, id, target, 600.);
                        resume_button(ui, area, id);
                    });
                },
            );
            position
        };
        let mouse = pos2(675., 29.);
        frame(80., vec![egui::Event::PointerMoved(mouse)]);
        let manual = frame(
            80.,
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., -7.),
                modifiers: Default::default(),
            }],
        );
        assert!(manual > 80.);
        for _ in 0..25 {
            frame(480., vec![]);
        }
        assert!(ctx
            .data(|d| d.get_temp::<f32>(id))
            .is_some_and(|offset| offset < 150.));
        for pressed in [true, false] {
            frame(
                480.,
                vec![egui::Event::PointerButton {
                    pos: mouse,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
            );
        }
        assert!(ctx.data(|d| d.get_temp::<f32>(id)).is_none());
        assert!((frame(480., vec![]) - 480.).abs() < 1.);
    }
}

impl Player {
    pub(super) fn stage_tabs(&mut self, ui: &mut Ui, header: Rect, lyrics: bool) {
        let center = header.center_top() + vec2(if header.width() < 860. { -56. } else { 0. }, 18.);
        let rect = Rect::from_center_size(center, vec2(236., 40.));
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 20., colors().white);
        let slide = ui.id().with("stage-tab");
        let slide = motion::ease(motion::toggle(ui.ctx(), slide, lyrics, 0.2));
        let selected = Rect::from_min_size(rect.min + vec2(3. + slide * 115., 3.), vec2(115., 34.));
        p.rect_filled(selected, 17., accent());
        for (index, label) in ["Reproductor", "Letra"].iter().enumerate() {
            let button = Rect::from_min_size(
                rect.min + vec2(3. + index as f32 * 115., 3.),
                vec2(115., 34.),
            );
            let active = lyrics == (index == 1);
            p.text(
                button.center(),
                Align2::CENTER_CENTER,
                label,
                semibold(14.),
                if active {
                    colors().on_accent
                } else {
                    colors().body
                },
            );
            if ui
                .interact(button, ui.id().with(("stage-mode", index)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
                && !active
            {
                if index == 0 {
                    self.open_player()
                } else {
                    self.open_lyrics()
                }
            }
        }
    }

    pub(super) fn music_stage(
        &mut self,
        ui: &mut Ui,
        current: Option<&Path>,
        details: &TrackDetails,
        playing: bool,
        lyrics: bool,
        status: &str,
    ) {
        let area = ui.available_rect_before_wrap().shrink2(vec2(8., 4.));
        let timed = !self.synced_lyrics.lock().unwrap().is_empty();
        let text = timed || status.starts_with("Sin sincronización");
        if lyrics && (text || (self.online.stream.is_some() && !self.mixer.loading)) {
            self.lyric_panel(ui, area, playing, false, timed);
        } else if let Some((left, right)) = player_columns(area).filter(|_| text) {
            self.album_stage(ui, left, current, details, playing);
            self.lyric_panel(ui, right, playing, true, timed);
        } else {
            self.album_stage(ui, area, current, details, playing);
        }
    }

    fn album_stage(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        path: Option<&Path>,
        details: &TrackDetails,
        playing: bool,
    ) {
        let vinyl = self.aur.video_mode == 0 && self.aur.turntable_enabled && path.is_some();
        let compact = area.height() < 490.;
        let size = if compact { 22. } else { 29. };
        let mut job = egui::text::LayoutJob::simple_singleline(
            details.title.clone(),
            semibold(size),
            colors().ink,
        );
        job.wrap = egui::text::TextWrapping::wrap_at_width((area.width() - 16.).min(680.));
        job.wrap.max_rows = 2;
        job.halign = egui::Align::Center;
        let p = ui.painter_at(area);
        let title = p.layout_job(job);
        let gap = if compact { 16. } else { 28. };
        let info = title.size().y + gap + if compact { 58. } else { 74. };
        let ratio = if vinyl { 0.74 } else { 1. };
        let width = (area.width() * 0.91)
            .min(if vinyl { 580. } else { 470. })
            .min((area.height() - info - 10.).max(90.) / ratio);
        let top = area.center().y - (width * ratio + info) * 0.5;
        let sleeve = Rect::from_min_size(
            pos2(area.center().x - width / 2., top),
            vec2(width, width * ratio),
        );
        let origin = sleeve.center_bottom() + vec2(0., gap);
        // En pausa la portada se recoge un poco.
        let rest = egui::Id::new("stage-rest");
        let rest = motion::ease(motion::toggle(ui.ctx(), rest, !playing, 0.3));
        let sleeve = if vinyl {
            sleeve
        } else {
            motion::scale(sleeve, 1. - 0.05 * rest)
        };
        if vinyl {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(sleeve));
            self.draw_turntable(&mut child, path, playing, width, false);
        } else {
            for i in 1..=8 {
                let k = i as f32;
                p.rect_filled(
                    sleeve.expand(k * 1.9).translate(vec2(0., k * 1.3)),
                    14. + k * 2.,
                    Color32::from_black_alpha(6),
                );
            }
            self.aur_live_cover(ui, sleeve, path, &details.title, "stage");
            p.rect_stroke(
                sleeve,
                14.,
                Stroke::new(1_f32, Color32::from_white_alpha(32)),
            );
        }
        let title_box =
            Rect::from_center_size(origin + vec2(0., title.size().y / 2.), title.size());
        ui.interact(title_box, ui.id().with("album-title"), Sense::hover())
            .on_hover_text(&details.title);
        let mut y = origin.y + title.size().y + 8.;
        p.galley(origin, title, colors().ink);
        for (i, value) in [
            details.artist.clone(),
            format!("{}  ·  {}", details.album, details.duration),
        ]
        .iter()
        .enumerate()
        {
            let font = FontId::proportional(if i == 0 {
                if compact {
                    16.
                } else {
                    19.
                }
            } else {
                13.
            });
            let color = if i == 0 { colors().ink } else { colors().body };
            let line = single_line(&p, value, font, color, (area.width() - 20.).min(650.));
            let top = pos2(area.center().x - line.size().x / 2., y);
            ui.interact(
                Rect::from_min_size(top, line.size()),
                ui.id().with(("credit", i)),
                Sense::hover(),
            )
            .on_hover_text(value);
            y += line.size().y + 7.;
            p.galley(top, line, color);
        }
    }

    fn lyric_panel(&mut self, ui: &mut Ui, area: Rect, playing: bool, compact: bool, timed: bool) {
        let panel =
            Rect::from_center_size(area.center(), vec2(area.width().min(1020.), area.height()));
        let p = ui.painter_at(panel);
        if compact {
            p.rect_filled(panel, 24., colors().bg.gamma_multiply(0.48));
            p.rect_stroke(panel, 24., Stroke::new(1_f32, colors().border));
        }
        let body = panel.shrink2(vec2(if compact { 26. } else { 14. }, 18.));
        let point = body.left_top() + vec2(6., 10.);
        p.circle_filled(point, 4., accent());
        p.text(
            point + vec2(14., 0.),
            Align2::LEFT_CENTER,
            if timed {
                "LETRA SINCRONIZADA"
            } else {
                "LETRA SIN SINCRONIZAR"
            },
            semibold(12.),
            colors().body,
        );
        let lines = Rect::from_min_max(body.min + vec2(0., 32.), body.max);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(lines)
                .id_salt(("stage-lines", compact)),
        );
        child.set_clip_rect(lines.intersect(ui.clip_rect()));
        self.aur_lyrics(&mut child, playing, compact, LyricsStyle::Normal);
    }
}
