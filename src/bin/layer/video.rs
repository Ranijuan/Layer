use eframe::egui;
use layer::tool_command;
use std::{
    io::Read,
    path::Path,
    process::{Child, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::Instant,
};

pub const VW: usize = 1920;
pub const VH: usize = 1080;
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
    started_at: Instant,
    paused: bool,
}

#[cfg(unix)]
fn suspend(child: &std::process::Child, paused: bool) -> bool {
    let signal = if paused { "-STOP" } else { "-CONT" };
    std::process::Command::new("kill")
        .arg(signal)
        .arg(child.id().to_string())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(windows)]
fn suspend(child: &std::process::Child, paused: bool) -> bool {
    use std::os::windows::io::{AsRawHandle, RawHandle};
    #[link(name = "ntdll")]
    extern "system" {
        fn NtSuspendProcess(process: RawHandle) -> i32;
        fn NtResumeProcess(process: RawHandle) -> i32;
    }
    // SAFETY: el handle sigue válido mientras exista `child`.
    let status = unsafe {
        if paused {
            NtSuspendProcess(child.as_raw_handle())
        } else {
            NtResumeProcess(child.as_raw_handle())
        }
    };
    status >= 0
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
            started_at: Instant::now(),
            paused: false,
        }
    }
}

impl Player {
    pub fn start(
        &mut self,
        ctx: &egui::Context,
        path: &Path,
        clip_start: Option<u32>,
    ) -> Result<(), String> {
        // Keep the last frame while seeking/restarting this same track, so the
        // artwork or lyrics layout does not flash between video frames.
        let previous_texture = self.texture.take();
        self.stop();
        self.texture = previous_texture;
        let vf = format!("fps=15,scale={VW}:{VH}:force_original_aspect_ratio=decrease:flags=fast_bilinear,pad={VW}:{VH}:(ow-iw)/2:(oh-ih)/2:black");
        let mut command = tool_command("ffmpeg");
        command.args(["-hide_banner", "-loglevel", "error", "-re"]);
        if let Some(start) = clip_start {
            command.args(["-ss", &start.to_string()]);
        } else {
            command.args(["-stream_loop", "-1"]);
        }
        command.arg("-i").arg(path);
        if clip_start.is_some() {
            command.args(["-t", "15"]);
        }
        let mut child = command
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
        self.started_at = Instant::now();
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
        self.paused = false;
    }

    pub fn running(&self) -> bool {
        self.child.is_some()
    }

    pub fn has_frame(&self) -> bool {
        self.child.is_some()
            && (self.texture.is_some() || self.shared.lock().map(|s| s.seq > 0).unwrap_or(false))
    }

    pub fn ended(&self) -> bool {
        self.child.is_some() && self.shared.lock().map(|s| s.ended).unwrap_or(true)
    }

    pub fn failed_early(&self) -> bool {
        self.started_at.elapsed() < std::time::Duration::from_millis(500)
    }

    pub fn set_paused(&mut self, paused: bool) {
        if self.paused == paused {
            return;
        }
        // A paused song still needs one frame from the newly selected position.
        if paused
            && self
                .shared
                .lock()
                .map(|s| s.seq == 0 && !s.ended)
                .unwrap_or(false)
        {
            return;
        }
        if let Some(child) = &self.child {
            if suspend(child, paused) {
                self.paused = paused;
            }
        }
    }

    pub fn paint(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        self.paint_inner(ui, rect, false);
    }

    pub fn paint_background(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        self.paint_inner(ui, rect, true);
    }

    fn paint_inner(&mut self, ui: &mut egui::Ui, rect: egui::Rect, cover: bool) {
        if let Some(rgba) = self.shared.lock().ok().and_then(|mut s| s.frame.take()) {
            let image = egui::ColorImage::from_rgba_unmultiplied([VW, VH], &rgba);
            match &mut self.texture {
                Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
                None => {
                    self.texture = Some(ui.ctx().load_texture(
                        "layer-video",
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
                if cover {
                    super::cover_uv_for_texture(egui::vec2(VW as f32, VH as f32), rect.size(), 0.5)
                } else {
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0))
                },
                egui::Color32::WHITE,
            );
            self.painted += 1;
        }
        if std::env::var_os("LAYER_VIDEO_DEBUG").is_some()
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

    #[test]
    fn decodes_and_restarts_a_local_clip() {
        let path =
            std::env::temp_dir().join(format!("layer-video-test-{}.mp4", std::process::id()));
        let made = tool_command("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:s=160x90:r=15",
                "-t",
                "1",
                "-c:v",
                "mpeg4",
                "-y",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(made.success());
        let ctx = egui::Context::default();
        let mut player = Player::default();
        for _ in 0..2 {
            player.start(&ctx, &path, Some(0)).unwrap();
            let deadline = Instant::now() + std::time::Duration::from_secs(5);
            while !player.ended() && Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            assert!(player.ended());
            assert!(player.shared.lock().unwrap().seq > 0);
        }
        player.stop();
    }

    #[cfg(unix)]
    #[test]
    fn moving_video_changes_frames_and_freezes_on_pause() {
        let path =
            std::env::temp_dir().join(format!("layer-motion-test-{}.mp4", std::process::id()));
        let made = tool_command("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=160x90:r=15",
                "-t",
                "4",
                "-c:v",
                "mpeg4",
                "-y",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(made.success());
        let mut player = Player::default();
        player
            .start(&egui::Context::default(), &path, Some(0))
            .unwrap();
        let deadline = Instant::now() + std::time::Duration::from_secs(4);
        while player.shared.lock().unwrap().seq < 3 && Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        let first = player
            .shared
            .lock()
            .unwrap()
            .frame
            .clone()
            .expect("first frame");
        std::thread::sleep(std::time::Duration::from_millis(300));
        let second = player
            .shared
            .lock()
            .unwrap()
            .frame
            .clone()
            .expect("second frame");
        assert_ne!(first, second, "the video must visibly change");
        player.set_paused(true);
        assert!(player.paused, "ffmpeg must actually be paused");
        std::thread::sleep(std::time::Duration::from_millis(200));
        let paused_seq = player.shared.lock().unwrap().seq;
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(paused_seq, player.shared.lock().unwrap().seq);
        player.set_paused(false);
        std::thread::sleep(std::time::Duration::from_millis(350));
        assert!(player.shared.lock().unwrap().seq > paused_seq);
        player.stop();
    }

    #[cfg(unix)]
    #[test]
    fn paused_video_can_show_first_frame_after_seek() {
        let path =
            std::env::temp_dir().join(format!("layer-preview-test-{}.mp4", std::process::id()));
        let made = tool_command("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=160x90:r=15",
                "-t",
                "3",
                "-c:v",
                "mpeg4",
                "-y",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(made.success());
        let mut player = Player::default();
        let ctx = egui::Context::default();
        for start in [0, 1] {
            player.start(&ctx, &path, Some(start)).unwrap();
            let deadline = Instant::now() + std::time::Duration::from_secs(5);
            while !player.has_frame() && Instant::now() < deadline {
                player.set_paused(true);
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            assert!(
                player.has_frame(),
                "paused video should show a preview at {start}s"
            );
            player.set_paused(true);
            assert!(player.paused);
        }
        player.stop();
    }
}
