//! Carga de portadas, fotos de artistas y fondos del reproductor.
use super::*;

pub(super) struct Cover {
    texture: egui::TextureHandle,
    pub(super) tint: Option<egui::Color32>,
}

fn only_audio(streams: &[u8]) -> bool {
    let mut kinds = streams
        .split(|&b| b == b'\n')
        .map(<[u8]>::trim_ascii)
        .filter(|s| !s.is_empty());
    kinds.next() == Some(b"audio".as_slice()) && kinds.all(|s| s == b"audio")
}

// Un fallo de extracción no prueba que falte la imagen. Solo recordar la
// ausencia cuando ffprobe reconoce el audio sin pistas de imagen adjuntas.
pub(super) fn verified_audio_only(path: &Path) -> bool {
    let mut cmd = tool_command("ffprobe");
    cmd.args([
        "-v",
        "error",
        "-show_entries",
        "stream=codec_type",
        "-of",
        "csv=p=0",
        "-i",
    ])
    .arg(path);
    output_with_timeout(&mut cmd, Duration::from_secs(10))
        .is_ok_and(|o| o.status.success() && o.stderr.is_empty() && only_audio(&o.stdout))
}

fn cached_audio_only(path: &Path) -> bool {
    let Ok(checked) = fs::metadata(thumb_none_path(path)).and_then(|m| m.modified()) else {
        return false;
    };
    fs::metadata(path)
        .and_then(|m| m.modified())
        .is_ok_and(|changed| changed <= checked)
}

// Una muestra de 16 × 16 en la imagen ya decodificada. Agrupamos por tono
// para que el blanco, el negro y los fondos grises no apaguen la paleta.
fn cover_tint(image: &image::RgbaImage) -> Option<egui::Color32> {
    let mut bins = [(0_f32, 0_f32); 12];
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    for y in 0..16 {
        for x in 0..16 {
            let [r, g, b, a] = image
                .get_pixel((2 * x + 1) * w / 32, (2 * y + 1) * h / 32)
                .0;
            if a < 128 {
                continue;
            }
            let chroma = r.max(g).max(b) - r.min(g).min(b);
            if chroma < 24 {
                continue;
            }
            let color = egui::ecolor::Hsva::from_srgb([r, g, b]);
            let bin = &mut bins[((color.h * 12.) as usize).min(11)];
            bin.0 += chroma as f32;
            bin.1 += color.h * chroma as f32;
        }
    }
    let (weight, sum) = bins.into_iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    (weight >= 320.).then(|| egui::ecolor::Hsva::new(sum / weight, 0.83, 0.83, 1.).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_tool_or_embedded_image_cannot_mark_an_mp3_as_audio_only() {
        assert!(!only_audio(b""));
        assert!(!only_audio(b"audio\r\nvideo\r\n"));
        assert!(!only_audio(b"video\naudio\n"));
        assert!(only_audio(b"audio\r\n"));
        assert!(only_audio(b"audio\n"));
    }

    #[test]
    fn cover_colors_ignore_greys_and_follow_the_artwork() {
        let mut art = image::RgbaImage::from_pixel(32, 32, image::Rgba([158, 158, 158, 255]));
        assert!(cover_tint(&art).is_none());
        for x in 0..10 {
            for y in 0..32 {
                art.put_pixel(x, y, image::Rgba([18, 45, 221, 255]));
            }
        }
        let tint = cover_tint(&art).unwrap();
        assert!(tint.b() > tint.r() && tint.b() > tint.g());
        let red = image::RgbaImage::from_pixel(1, 1, image::Rgba([207, 38, 42, 255]));
        let tint = cover_tint(&red).unwrap();
        assert!(tint.r() > tint.b() && tint.r() > tint.g());
    }
}

impl Player {
    pub(super) fn request_thumb(&mut self, ctx: &egui::Context, path: &Path) {
        if self.thumb_pending.insert(path.to_path_buf()) {
            let _ = self.thumb_tx.send((path.to_path_buf(), ctx.clone()));
        }
    }

    pub(super) fn cover(
        &mut self,
        ctx: &egui::Context,
        path: &Path,
    ) -> Option<egui::TextureHandle> {
        if let Some(cover) = self.covers.get(path) {
            return Some(cover.texture.clone());
        }
        if self.covers_missing.contains(path) {
            return None;
        }
        let image_path = thumb_path(path);
        if !image_path.exists() {
            if !cached_audio_only(path) {
                self.request_thumb(ctx, path);
            }
            return None;
        }
        let Some(decoded) = image::open(&image_path)
            .ok()
            .map(|img| downscale_max_rgba(img.into_rgba8(), 1080))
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
        if self.cover_order.len() >= 64 {
            if let Some(oldest) = self.cover_order.pop_front() {
                self.covers.remove(&oldest);
            }
        }
        self.cover_order.push_back(path.to_path_buf());
        self.covers.insert(
            path.to_path_buf(),
            Cover {
                texture: handle.clone(),
                tint: cover_tint(&decoded),
            },
        );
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
