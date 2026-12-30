//! Tutorial guiado: oscurece la ventana y señala cada parte mientras la explica.
use super::*;
use egui::{pos2, vec2, Color32, Rect, Sense, Stroke, Vec2};

struct Step {
    title: &'static str,
    text: &'static str,
    /// Zona que se ilumina; sin zona, la tarjeta va al centro.
    target: Option<&'static str>,
    view: View,
}

const STEPS: usize = 11;

fn step(index: usize) -> Step {
    let (title, text, target, view) = match index {
        0 => (
            "Bienvenido a Layer",
            "Aquí juntas la música que tienes en el PC con la que encuentras en YouTube. Te muestro todo en un minuto. Puedes avanzar con las flechas del teclado y salir con Esc.",
            None,
            View::Musica,
        ),
        1 => (
            "El menú",
            "Inicio muestra lo que suena y lo último que agregaste. Biblioteca tiene todas tus canciones. En Artistas y Álbumes las ves ordenadas, y en Descargas agregas música.",
            Some("menu"),
            View::Musica,
        ),
        2 => (
            "Buscar en tu música",
            "Escribe el nombre de una canción o de un artista. Con Ctrl+F llegas aquí desde cualquier pantalla.",
            Some("search"),
            View::Musica,
        ),
        3 => (
            "Escuchar en línea",
            "Este botón cambia el buscador a YouTube. Escribes, presionas Enter y le das a Escuchar. A veces YouTube bloquea la conexión: si pasa, espera un rato y vuelve a intentar.",
            Some("online"),
            View::EnLinea,
        ),
        4 => (
            "Agregar música",
            "Abre «Agregar música» para buscar una canción o pegar un enlace. Si ya tienes MP3, dale a «Abrir carpeta» y cópialos ahí: aparecen solos en unos segundos.",
            Some("downloads"),
            View::Descargas,
        ),
        5 => (
            "Tu biblioteca",
            "Cambia entre canciones y playlists, importa una lista o mezcla todo con Aleatorio. La revisión de duplicados está temporalmente deshabilitada en esta versión de prueba.",
            Some("library"),
            View::Biblioteca,
        ),
        6 => (
            "Me gusta y playlists",
            "El corazón de cada canción la guarda en Me gusta. Con «Nueva playlist» creas una lista, y desde el botón de opciones de cada canción la agregas.",
            Some("playlists"),
            View::Biblioteca,
        ),
        7 => (
            "Controles",
            "Aleatorio, anterior, reproducir, siguiente y repetir. Con el teclado: Espacio pausa y las flechas izquierda y derecha mueven 5 segundos.",
            Some("controls"),
            View::Musica,
        ),
        8 => (
            "Cola, letra y volumen",
            "En Cola ves y ordenas lo que sigue. «Ver letra» abre la letra de la canción. El botón de la versión sirve para buscar actualizaciones.",
            Some("extras"),
            View::Musica,
        ),
        9 => (
            "Apariencia",
            "Elige tema claro u oscuro, o «Sistema» para que siga al sistema. También puedes cambiar el color.",
            Some("appearance"),
            View::Musica,
        ),
        _ => (
            "Un símbolo que crece contigo",
            "El símbolo gana un cuadrito cuando llegas a 1, 10, 25, 50, 100 y 250 canciones. Pon el mouse encima para ver cuántas te faltan. Este tutorial queda siempre en el botón Tutorial.",
            Some("logo"),
            View::Musica,
        ),
    };
    Step {
        title,
        text,
        target,
        view,
    }
}

fn mark_id(name: &str) -> egui::Id {
    egui::Id::new(("layer-tour", name))
}

/// Recuerda dónde quedó dibujada una parte de la interfaz.
pub(super) fn mark(ctx: &egui::Context, name: &str, rect: Rect) {
    ctx.data_mut(|d| d.insert_temp(mark_id(name), rect));
}

/// Busca un lado libre junto a la zona iluminada; si no hay, usa el centro.
fn card_rect(screen: Rect, hole: Option<Rect>, size: Vec2) -> Rect {
    let room = screen.shrink(14.);
    let gap = 16.;
    if size.x > room.width() || size.y > room.height() {
        return Rect::from_center_size(screen.center(), size);
    }
    if let Some(hole) = hole {
        let x = (hole.center().x - size.x / 2.).clamp(room.left(), room.right() - size.x);
        let y = (hole.center().y - size.y / 2.).clamp(room.top(), room.bottom() - size.y);
        for corner in [
            pos2(hole.right() + gap, y),
            pos2(x, hole.bottom() + gap),
            pos2(x, hole.top() - gap - size.y),
            pos2(hole.left() - gap - size.x, y),
        ] {
            let card = Rect::from_min_size(corner, size);
            if room.contains_rect(card) {
                return card;
            }
        }
        // La zona ocupa casi todo: la tarjeta va abajo, lejos de los títulos.
        return Rect::from_min_size(
            pos2(
                (room.right().min(hole.right() - gap) - size.x)
                    .clamp(room.left(), room.right() - size.x),
                (room.bottom().min(hole.bottom() - gap) - size.y)
                    .clamp(room.top(), room.bottom() - size.y),
            ),
            size,
        );
    }
    Rect::from_center_size(screen.center(), size)
}

impl Player {
    pub(super) fn start_tour(&mut self) {
        self.mixer.open = false;
        self.updater.open = false;
        self.filter.clear();
        self.go_to_step(0);
    }

    fn go_to_step(&mut self, index: usize) {
        self.view = step(index).view;
        // Con el modo offline la pantalla en línea no existe.
        if self.aur.offline && self.view == View::EnLinea {
            self.view = View::Musica;
        }
        self.aur.library_filter = 0;
        self.tour = Some(index);
    }

    fn end_tour(&mut self) {
        self.tour = None;
        self.view = View::Musica;
        if !self.aur.tutorial_seen {
            self.aur.tutorial_seen = true;
            self.aur.save();
        }
    }

    pub(super) fn tour_window(&mut self, ctx: &egui::Context) {
        let Some(index) = self.tour else {
            return;
        };
        let current = step(index);
        let (exit, mut back, mut next) = ctx.input_mut(|i| {
            let none = egui::Modifiers::NONE;
            (
                i.consume_key(none, egui::Key::Escape),
                i.consume_key(none, egui::Key::ArrowLeft),
                i.consume_key(none, egui::Key::ArrowRight) || i.consume_key(none, egui::Key::Enter),
            )
        });
        let mut skip = exit;
        let screen = ctx.screen_rect();
        let hole = current
            .target
            .and_then(|name| ctx.data(|d| d.get_temp::<Rect>(mark_id(name))))
            .map(|rect| rect.expand(7.).intersect(screen.shrink(3.)))
            .map(|rect| Rect::from_min_max(rect.min.round(), rect.max.round()))
            .filter(|rect| rect.is_positive());
        // El hueco viaja de una parte a otra en vez de saltar.
        let glide = egui::Id::new("layer-tour-hole");
        let target = hole;
        let hole = hole.map(|rect| {
            let rect = motion::glide(ctx, glide, rect, 0.3);
            Rect::from_min_max(rect.min.round(), rect.max.round())
        });
        if hole.is_none() {
            motion::forget(ctx, glide);
        }
        let fresh = motion::since(ctx, egui::Id::new("layer-tour-step"), index, 0.3);
        let p = aur::colors();
        egui::Area::new(egui::Id::new("layer-tour"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .constrain(false)
            .show(ctx, |ui| {
                // La capa recibe los clics para que no lleguen a lo que hay debajo.
                ui.allocate_rect(screen, Sense::click_and_drag());
                let painter = ui.painter().clone();
                let dim = Color32::from_black_alpha(170);
                if let Some(hole) = hole {
                    for part in [
                        Rect::from_min_max(screen.min, pos2(screen.right(), hole.top())),
                        Rect::from_min_max(pos2(screen.left(), hole.bottom()), screen.max),
                        Rect::from_min_max(pos2(screen.left(), hole.top()), hole.left_bottom()),
                        Rect::from_min_max(hole.right_top(), pos2(screen.right(), hole.bottom())),
                    ] {
                        // Una malla no suaviza los bordes, así no quedan líneas entre partes.
                        let mut mesh = egui::Mesh::default();
                        mesh.add_colored_rect(part, dim);
                        painter.add(mesh);
                    }
                    painter.rect_stroke(hole, 12., Stroke::new(2.5_f32, p.yellow));
                } else {
                    painter.rect_filled(screen, 0., dim);
                }

                let inside = 340.;
                let body = painter.layout(
                    current.text.into(),
                    egui::FontId::proportional(14.),
                    p.body,
                    inside,
                );
                let size = vec2(inside + 44., body.size().y + 146.);
                let card = card_rect(screen, target, size).translate(vec2(0., 12. * (1. - fresh)));
                ui.multiply_opacity(0.2 + 0.8 * fresh);
                let painter = ui.painter().clone();
                painter.rect_filled(
                    card.translate(vec2(0., 6.)),
                    20.,
                    Color32::from_black_alpha(60),
                );
                painter.rect(card, 20., p.white, Stroke::new(1.0_f32, p.border));
                let left = card.min + vec2(22., 20.);
                painter.text(
                    left,
                    egui::Align2::LEFT_TOP,
                    format!("{} de {STEPS}", index + 1),
                    aur::semibold(12.),
                    p.accent_text(),
                );
                painter.text(
                    left + vec2(0., 20.),
                    egui::Align2::LEFT_TOP,
                    current.title,
                    aur::semibold(20.),
                    p.ink,
                );
                painter.galley(left + vec2(0., 52.), body, p.body);

                let row = Rect::from_min_max(
                    pos2(card.left() + 22., card.bottom() - 58.),
                    pos2(card.right() - 22., card.bottom() - 18.),
                );
                let mut buttons = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(row)
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                );
                let last = index + 1 == STEPS;
                next |= aur::primary(&mut buttons, if last { "Listo" } else { "Siguiente" });
                if index > 0 {
                    back |= buttons.button("Atrás").clicked();
                }
                if !last {
                    let mut left_side = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(row)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    left_side.spacing_mut().button_padding.x = 0.;
                    skip |= left_side
                        .add(
                            egui::Button::new(egui::RichText::new("Saltar").color(p.body))
                                .frame(false),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked();
                }
            });
        if skip || next && index + 1 == STEPS {
            self.end_tour();
        } else if next {
            self.go_to_step(index + 1);
        } else if back && index > 0 {
            self.go_to_step(index - 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_stays_on_screen_and_does_not_cover_what_it_explains() {
        let size = vec2(384., 250.);
        for screen in [vec2(760., 600.), vec2(1240., 754.), vec2(1920., 1000.)] {
            let screen = Rect::from_min_size(pos2(0., 0.), screen);
            let holes = [
                Rect::from_min_size(pos2(10., 60.), vec2(170., 230.)),
                Rect::from_min_size(pos2(200., 20.), vec2(300., 42.)),
                Rect::from_min_size(
                    pos2(screen.center().x - 140., screen.bottom() - 90.),
                    vec2(280., 76.),
                ),
                Rect::from_min_size(
                    pos2(screen.right() - 210., screen.bottom() - 90.),
                    vec2(190., 70.),
                ),
            ];
            for hole in holes {
                let card = card_rect(screen, Some(hole), size);
                assert!(screen.contains_rect(card));
                assert!(!card.intersects(hole), "{screen:?} {hole:?}");
            }
            assert!(screen.contains_rect(card_rect(screen, None, size)));
        }
    }

    #[test]
    fn every_step_explains_something() {
        for index in 0..STEPS {
            let s = step(index);
            assert!(!s.title.is_empty() && s.text.len() > 40);
            assert_eq!(s.target.is_none(), index == 0);
        }
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    #[test]
    fn tour_card_stays_in_viewport_at_small_desktop_scale() {
        for screen_size in [vec2(910., 512.), vec2(1536., 864.), vec2(1280., 720.)] {
            let screen = Rect::from_min_size(pos2(0., 0.), screen_size);
            let card = vec2(384., 206.);
            for target in [
                None,
                Some(screen.shrink(3.)),
                Some(Rect::from_min_size(pos2(30., 30.), vec2(90., 80.))),
            ] {
                assert!(screen.contains_rect(card_rect(screen, target, card)));
            }
        }
        let screen = Rect::from_min_size(pos2(0., 0.), vec2(300., 200.));
        let _ = card_rect(screen, Some(screen), vec2(384., 206.));
    }
}
