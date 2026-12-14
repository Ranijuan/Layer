use eframe::egui;
use std::{
    io::Read,
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::Instant,
};

pub const VW: usize = 640;
pub const VH: usize = 360;
const FRAME_BYTES: usize = VW * VH * 4;

#[derive(Default)]
pub(crate) struct Shared {
    frame: Option<Vec<u8>>,
    seq: u64,
    ended: bool,
}

pub struct Player {
    child: Option<Child>,
    shared: Arc<Mutex<Shared>>,
    texture: Option<egui::TextureHandle>,
    uploaded: u64,
    painted: u64,
    last_debug: Instant,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            child: None,
            shared: Arc::new(Mutex::new(Shared::default())),
            texture: None,
            uploaded: 0,
            painted: 0,
            last_debug: Instant::now(),
        }
    }
}

impl Player {
    pub fn start(&mut self, ctx: &egui::Context, path: &Path) -> Result<(), String> {
        self.stop();
        let vf = format!("fps=24,scale={VW}:{VH}:force_original_aspect_ratio=decrease:flags=fast_bilinear,pad={VW}:{VH}:(ow-iw)/2:(oh-ih)/2:black");
        let mut child = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-re",
                "-stream_loop",
                "-1",
                "-i",
            ])
            .arg(path)
            .args(["-an", "-vf", &vf, "-pix_fmt", "rgba", "-f", "rawvideo", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let out = child
            .stdout
            .take()
            .ok_or_else(|| "ffmpeg no abrió su salida".to_string())?;
        self.shared = Arc::new(Mutex::new(Shared::default()));
        let shared = self.shared.clone();
        let repaint = ctx.clone();
        thread::spawn(move || read_frames(out, &shared, move || repaint.request_repaint()));
        self.child = Some(child);
        Ok(())
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.texture = None;
        self.uploaded = 0;
        self.painted = 0;
    }

    pub fn running(&self) -> bool {
        self.child.is_some()
    }

    pub fn ended(&self) -> bool {
        self.child.is_some() && self.shared.lock().map(|s| s.ended).unwrap_or(true)
    }

    pub fn paint(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        if let Some(rgba) = self.shared.lock().ok().and_then(|mut s| s.frame.take()) {
            let image = egui::ColorImage::from_rgba_unmultiplied([VW, VH], &rgba);
            match &mut self.texture {
                Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
                None => {
                    self.texture = Some(ui.ctx().load_texture(
                        "teto-video",
                        image,
                        egui::TextureOptions::LINEAR,
                    ))
                }
            }
            self.uploaded += 1;
        }
        ui.painter().rect_filled(rect, 12.0, egui::Color32::BLACK);
        if let Some(texture) = &self.texture {
            ui.painter().image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            self.painted += 1;
        }
        if std::env::var_os("TETO_VIDEO_DEBUG").is_some()
            && self.last_debug.elapsed() >= std::time::Duration::from_secs(1)
        {
            let (read, ended) = self
                .shared
                .lock()
                .map(|s| (s.seq, s.ended))
                .unwrap_or_default();
            eprintln!(
                "VIDEO read={read} upload={} paint={} ended={ended} rect={rect:?} clip_ok={}",
                self.uploaded,
                self.painted,
                ui.clip_rect().intersects(rect)
            );
            self.last_debug = Instant::now();
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn read_frames<R: Read>(mut reader: R, shared: &Mutex<Shared>, repaint: impl Fn()) {
    let mut buffer = vec![0u8; FRAME_BYTES];
    while reader.read_exact(&mut buffer).is_ok() {
        if let Ok(mut state) = shared.lock() {
            state.frame = Some(buffer.clone());
            state.seq += 1;
        }
        repaint();
    }
    if let Ok(mut state) = shared.lock() {
        state.ended = true;
    }
    repaint();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn reads_complete_frames_and_marks_end() {
        let shared = Mutex::new(Shared::default());
        read_frames(Cursor::new(vec![0u8; FRAME_BYTES * 3]), &shared, || {});
        let state = shared.lock().unwrap();
        assert_eq!(state.seq, 3);
        assert!(state.ended);
    }

    #[test]
    fn ignores_truncated_frame_without_panicking() {
        let shared = Mutex::new(Shared::default());
        read_frames(
            Cursor::new(vec![0u8; FRAME_BYTES + FRAME_BYTES / 2]),
            &shared,
            || {},
        );
        let state = shared.lock().unwrap();
        assert_eq!(state.seq, 1);
        assert!(state.ended);
    }
}
