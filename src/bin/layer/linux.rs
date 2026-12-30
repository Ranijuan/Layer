//! En Wayland ocultar un viewport no funciona. La ventana toma prestado el
//! reproductor y al cerrarse devuelve el control a la misma sesión de audio.
use super::*;
use eframe::App;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use wayland_client::{
    backend::{Backend, ObjectId},
    protocol::wl_surface::WlSurface,
    Connection, Proxy,
};
#[path = "mpris.rs"]
mod mpris;
pub(super) use mpris::request;
use mpris::{Action, Controls};

struct Session {
    player: Player,
    controls: Option<Controls>,
}

struct Window<'a> {
    session: &'a mut Session,
    wayland: Option<(Connection, WlSurface)>,
}

fn wayland_surface(cc: &eframe::CreationContext<'_>) -> Option<(Connection, WlSurface)> {
    let RawDisplayHandle::Wayland(display) = cc.display_handle().ok()?.as_raw() else {
        return None;
    };
    let RawWindowHandle::Wayland(window) = cc.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: los dos punteros pertenecen al mismo viewport raíz. eframe lo
    // conserva hasta después de on_exit, donde soltamos estos préstamos.
    // El backend invitado no destruye la superficie ni desconecta a winit.
    let (connection, id) = unsafe {
        let backend = Backend::from_foreign_display(display.display.as_ptr().cast());
        let id = ObjectId::from_ptr(WlSurface::interface(), window.surface.as_ptr().cast()).ok()?;
        (Connection::from_backend(backend), id)
    };
    let surface = WlSurface::from_id(&connection, id).ok()?;
    Some((connection, surface))
}

pub(super) fn run(
    options: eframe::NativeOptions,
    create: impl FnOnce(&eframe::CreationContext<'_>) -> Player,
) -> eframe::Result<()> {
    let mut create = Some(create);
    let mut session = None;
    loop {
        let result = eframe::run_native(
            "layer",
            options.clone(),
            Box::new(|cc| {
                theme(&cc.egui_ctx);
                configure_fonts(&cc.egui_ctx);
                if let Some(create) = create.take() {
                    let player = create(cc);
                    let controls = Controls::start(&player)
                        .map_err(|e| {
                            log_line(&format!("Sin controles multimedia de Linux: {e}"));
                        })
                        .ok();
                    session = Some(Session { player, controls });
                }
                let active = session.as_mut().unwrap();
                if let Some(controls) = &active.controls {
                    controls.set_window(Some(cc.egui_ctx.clone()));
                }
                Ok(Box::new(Window {
                    session: active,
                    wayland: wayland_surface(cc),
                }))
            }),
        );
        let Some(active) = session.as_mut() else {
            return result;
        };
        if result.is_err() || !active.wait_for_window() {
            // Soltar el nombre MPRIS antes de permitir el reinicio del actualizador.
            drop(active.controls.take());
            active.player.on_exit(None);
            return result;
        }
    }
}

impl App for Window<'_> {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.session.update_window(ctx, frame);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        // winit procesa la destrucción al entrar de nuevo en su bucle. Retirar
        // el último frame ya evita dejar una ventana congelada mientras tanto.
        if let Some((connection, surface)) = self.wayland.take() {
            surface.attach(None, 0, 0);
            surface.commit();
            if let Err(error) = connection.flush() {
                log_line(&format!("No se pudo ocultar la ventana de Layer: {error}"));
            }
        }
    }
}

impl Session {
    fn update_window(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) {
            return; // La espera en segundo plano atenderá las órdenes pendientes.
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Q)) {
            self.player.quit_requested = true;
        }
        if let Some(controls) = &self.controls {
            for action in controls.receiver.try_iter() {
                match action {
                    Action::Raise => ctx.send_viewport_cmd(egui::ViewportCommand::Focus),
                    Action::Quit => self.player.quit_requested = true,
                    other => self.player.media_key(other),
                }
            }
        }
        if self.player.quit_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.player.update(ctx, frame);
        if let Some(controls) = &self.controls {
            controls.publish(&self.player);
        }
    }

    fn wait_for_window(&mut self) -> bool {
        // Si fallaron ambos canales de control no dejar un proceso inaccesible.
        let Some(controls) = &self.controls else {
            return false;
        };
        let player = &mut self.player;
        if player.quit_requested || player.restart.is_some() {
            return false;
        }
        controls.set_window(None);
        player.release_window();
        loop {
            player.poll_saved_track();
            player.poll_audio();
            player.sync_audio_state(None);
            controls.publish(player);
            let interval = if player.mixer.loading || player.playing_flag.load(Ordering::Acquire) {
                Duration::from_millis(100)
            } else {
                Duration::from_millis(500)
            };
            match controls.receiver.recv_timeout(interval) {
                Ok(Action::Raise) => return true,
                Ok(Action::Quit) | Err(mpsc::RecvTimeoutError::Disconnected) => return false,
                Ok(action) => player.media_key(action),
                Err(mpsc::RecvTimeoutError::Timeout) => (),
            }
        }
    }
}

impl Player {
    fn release_window(&mut self) {
        self.stop_video();
        // Los identificadores de textura sólo sirven en el contexto que los creó.
        self.frame_covers.clear();
        self.covers.clear();
        self.cover_order.clear();
        self.artist_textures.clear();
        self.album_textures.clear();
        self.downloader.clear_textures();
        self.online.clear_textures();
        self.aur.theme.reset_window();
        self.seek_drag = None;
    }

    fn media_key(&mut self, action: Action) {
        match action {
            Action::Next => self.advance(1, false),
            Action::Previous => self.advance(-1, false),
            Action::Toggle => self.toggle_playback(None),
            Action::Play if !self.mixer.active => self.toggle_playback(None),
            Action::Play | Action::Pause if self.mixer.active => {
                self.audio_cmd(vec![
                    "set_property".into(),
                    "pause".into(),
                    matches!(action, Action::Pause).into(),
                ]);
            }
            Action::Stop => {
                self.mixer.preload.cancel_instant();
                self.end_queue();
            }
            Action::Volume(volume) => self.apply_volume(volume),
            _ => (),
        }
    }
}
