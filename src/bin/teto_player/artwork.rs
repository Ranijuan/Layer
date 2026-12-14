//! Carga de portadas, fotos de artistas y fondos del reproductor.
use super::*;

impl Player {
    pub(super) fn request_thumb(&mut self, ctx: &egui::Context, path: &Path) {
        if self.thumb_pending.insert(path.to_path_buf()) {
            let _ = self.thumb_tx.send((path.to_path_buf(), ctx.clone()));
        }
    }

    pub(super) fn no_cover(&self, path: &Path) -> bool {
        self.covers_missing.contains(path) || thumb_none_path(path).exists()
    }

    pub(super) fn cover(
        &mut self,
        ctx: &egui::Context,
        path: &Path,
    ) -> Option<egui::TextureHandle> {
        if let Some(handle) = self.covers.get(path) {
            return Some(handle.clone());
        }
        if self.covers_missing.contains(path) {
            return None;
        }
        let image_path = thumb_path(path);
        if !image_path.exists() {
            if !thumb_none_path(path).exists() {
                self.request_thumb(ctx, path);
            }
            return None;
        }
        let Some(decoded) = image::open(&image_path)
            .ok()
            .map(|img| downscale_max_rgba(img.into_rgba8(), 1024))
        else {
            self.covers_missing.insert(path.to_path_buf());
            return None;
        };
        let size = [decoded.width() as usize, decoded.height() as usize];
        let handle = ctx.load_texture(
            format!("cover:{}", path_key(path)),
            egui::ColorImage::from_rgba_unmultiplied(size, decoded.as_raw()),
            egui::TextureOptions::LINEAR,
        );
        if self.cover_order.len() >= 192 {
            if let Some(oldest) = self.cover_order.pop_front() {
                self.covers.remove(&oldest);
            }
        }
        self.cover_order.push_back(path.to_path_buf());
        self.covers.insert(path.to_path_buf(), handle.clone());
        Some(handle)
    }

    pub(super) fn ensure_artist_pic(&mut self, ctx: &egui::Context, artist: &str) {
        if self.aur.offline {
            return;
        }
        if existing_artist_pic_path(artist).is_file() {
            return;
        }
        if !self.artist_pics_pending.insert(artist.to_string()) {
            return;
        }
        let _ = self.artist_tx.send((artist.to_string(), ctx.clone()));
    }

    // banner del artista: su foto (Deezer) achicada; None si aún no hay
    pub(super) fn artist_banner_tex(
        &mut self,
        ctx: &egui::Context,
        name: &str,
    ) -> Option<egui::TextureHandle> {
        if let Some(t) = self.artist_textures.get(name) {
            return Some(t.clone());
        }
        if name == "Artista desconocido" || self.artist_tex_missing.contains(name) {
            return None;
        }
        let pic = existing_artist_pic_path(name);
        if pic.exists() {
            let Some(img) = image::open(&pic).ok().map(|i| i.into_rgba8()) else {
                self.artist_tex_missing.insert(name.to_string());
                return None;
            };
            let img = downscale_max_rgba(img, 768);
            let size = [img.width() as usize, img.height() as usize];
            let tex = ctx.load_texture(
                format!("banner:{}", path_key(Path::new(name))),
                egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()),
                egui::TextureOptions::LINEAR,
            );
            self.artist_textures.insert(name.to_string(), tex.clone());
            return Some(tex);
        }
        if !artist_none_is_fresh(&pic.with_extension("none")) {
            self.ensure_artist_pic(ctx, name);
        }
        None
    }

    // foto borrosa del artista: no se pixela al estirarla en un banner ancho
    pub(super) fn background_cover(
        &mut self,
        ctx: &egui::Context,
        path: &Path,
        artist: &str,
    ) -> Option<egui::TextureHandle> {
        let palette = aur::colors();
        let key = (path.to_path_buf(), palette.bg, palette.dark);
        if let Some(handle) = self.background_covers.get(&key) {
            return Some(handle.clone());
        }
        if self.background_missing.contains(path) {
            return None;
        }
        let thumb = thumb_path(path);
        let source = if thumb.exists() {
            thumb
        } else if self.no_cover(path) {
            if artist.is_empty() || artist == "Artista desconocido" {
                return None;
            }
            let pic = existing_artist_pic_path(artist);
            if pic.exists() {
                pic
            } else {
                self.ensure_artist_pic(ctx, artist);
                return None;
            }
        } else {
            self.request_thumb(ctx, path);
            return None;
        };
        let Some(decoded) = image::open(&source)
            .ok()
            .map(|i| square_crop(i.into_rgba8()))
        else {
            self.background_missing.insert(path.to_path_buf());
            return None;
        };
        let small =
            image::imageops::resize(&decoded, 160, 160, image::imageops::FilterType::Triangle);
        let mut blurred = image::imageops::blur(&small, 5.0);
        // Mezcla opaca preparada una vez por portada y tema: la opacidad
        // queda estable también en fondos claros y ventanas translúcidas.
        let amount = if palette.dark { 0.12_f32 } else { 0.055_f32 };
        let base = [palette.bg.r(), palette.bg.g(), palette.bg.b()];
        for pixel in blurred.pixels_mut() {
            for i in 0..3 {
                pixel[i] =
                    (base[i] as f32 * (1.0 - amount) + pixel[i] as f32 * amount).round() as u8;
            }
            pixel[3] = 255;
        }
        let size = [blurred.width() as usize, blurred.height() as usize];
        let handle = ctx.load_texture(
            format!("bg:{}", path_key(path)),
            egui::ColorImage::from_rgba_unmultiplied(size, blurred.as_raw()),
            egui::TextureOptions::LINEAR,
        );
        if self.background_covers.len() >= 8 {
            if let Some(oldest) = self.background_covers.keys().next().cloned() {
                self.background_covers.remove(&oldest);
            }
        }
        self.background_covers.insert(key, handle.clone());
        Some(handle)
    }

    // tocadiscos: plato con vinilo, etiqueta con la portada girando, y brazo
    pub(super) fn draw_turntable(
        &mut self,
        ui: &mut egui::Ui,
        path: Option<&Path>,
        playing: bool,
        width: f32,
        clickable: bool,
    ) -> egui::Response {
        use std::f32::consts::{PI, TAU};
        let height = width * 0.74;
        let sense = if clickable {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), sense);
        if clickable && response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        let now = Instant::now();
        if playing {
            let dt = now
                .duration_since(self.last_disc_tick)
                .as_secs_f32()
                .min(0.1);
            self.disc_angle = (self.disc_angle + dt * 1.2) % TAU;
        }
        self.last_disc_tick = now;

        let texture = path.and_then(|p| self.cover(ui.ctx(), p));
        let arm_t = ui.ctx().animate_value_with_time(
            egui::Id::new(("turntable-arm", clickable)),
            if playing { 1.0 } else { 0.0 },
            0.5,
        );
        let painter = ui.painter_at(rect);
        let pt = |x: f32, y: f32| rect.min + egui::vec2(x * width, y * width);
        let acc = accent();
        let rgb = egui::Color32::from_rgb;

        // base
        painter.rect_filled(rect, 0.06 * width, aur::colors().bg);
        let c = pt(0.38, 0.37);
        let r = 0.34 * width;
        painter.circle_filled(
            c + egui::vec2(0.0, 0.012 * width),
            r * 1.05,
            egui::Color32::from_black_alpha(70),
        );
        painter.circle_filled(c, r * 1.04, rgb(30, 22, 24));
        painter.circle_filled(c, r, rgb(14, 10, 11));
        if width >= 200.0 {
            for k in 0..7 {
                painter.circle_stroke(
                    c,
                    r * (0.66 + 0.045 * k as f32),
                    egui::Stroke::new(1.0_f32, egui::Color32::from_white_alpha(14)),
                );
            }
        }
        // brillo que gira con el disco
        for base in [self.disc_angle, self.disc_angle + PI] {
            let mut pts = vec![c];
            for i in 0..=8 {
                let a = base + 0.5 * i as f32 / 8.0;
                pts.push(c + egui::vec2(a.cos(), a.sin()) * r * 0.96);
            }
            painter.add(egui::Shape::convex_polygon(
                pts,
                egui::Color32::from_white_alpha(10),
                egui::Stroke::NONE,
            ));
        }
        painter.circle_stroke(c, r, egui::Stroke::new(1.0_f32, aur::colors().ink));

        // etiqueta central = portada girando
        let rl = r * 0.40;
        if let Some(tex) = texture {
            let mut mesh = egui::Mesh::with_texture(tex.id());
            mesh.vertices.push(egui::epaint::Vertex {
                pos: c,
                uv: egui::pos2(0.5, 0.5),
                color: egui::Color32::WHITE,
            });
            let steps = 64;
            for i in 0..=steps {
                let a = TAU * i as f32 / steps as f32;
                let pos = c + egui::vec2(a.cos(), a.sin()) * rl;
                let ua = a + self.disc_angle;
                let uv = egui::pos2(0.5 + ua.cos() * 0.5, 0.5 + ua.sin() * 0.5);
                mesh.vertices.push(egui::epaint::Vertex {
                    pos,
                    uv,
                    color: egui::Color32::WHITE,
                });
            }
            for i in 0..steps {
                mesh.add_triangle(0, i + 1, i + 2);
            }
            painter.add(egui::Shape::mesh(mesh));
        } else {
            painter.circle_filled(c, rl, aur::colors().soft);
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                "aur",
                egui::FontId::proportional(rl * 0.5),
                aur::colors().body,
            );
        }
        painter.circle_stroke(c, rl, egui::Stroke::new(1.0_f32, aur::colors().border));
        painter.circle_filled(c, 0.015 * width, acc);

        // brazo: reposo (afuera) -> tocando (sobre el disco)
        let pivot = pt(0.92, 0.09);
        let head_play = c + egui::vec2((-0.35f32).cos(), (-0.35f32).sin()) * (0.72 * r);
        let a_play = (head_play.y - pivot.y).atan2(head_play.x - pivot.x);
        let len = (head_play - pivot).length();
        let a = (a_play - 1.15) + 1.15 * arm_t;
        let dir = egui::vec2(a.cos(), a.sin());
        let head = pivot + dir * len;
        let sh = egui::vec2(0.01, 0.012) * width;
        painter.line_segment(
            [pivot + sh, head + sh],
            egui::Stroke::new(0.022 * width, egui::Color32::from_black_alpha(70)),
        );
        painter.line_segment(
            [pivot, pivot - dir * 0.11 * width],
            egui::Stroke::new(0.05 * width, rgb(120, 88, 90)),
        );
        painter.line_segment(
            [pivot, head],
            egui::Stroke::new(0.022 * width, rgb(205, 196, 196)),
        );
        painter.line_segment(
            [head - dir * 0.03 * width, head + dir * 0.02 * width],
            egui::Stroke::new(0.045 * width, rgb(40, 30, 32)),
        );
        painter.circle_filled(pivot, 0.024 * width, aur::colors().ink);
        painter.circle_filled(pivot, 0.008 * width, aur::colors().border);
        painter.circle_filled(head, 0.012 * width, acc);
        response
    }
}
