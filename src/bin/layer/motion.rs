//! Animaciones de la interfaz. Todas se apagan juntas desde Apariencia.
use eframe::egui::{self, pos2, vec2, Color32, Id, Rect};
use std::{
    hash::{Hash, Hasher},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

static ON: AtomicBool = AtomicBool::new(true);

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Aplica la preferencia también a los menús y listas de egui.
pub fn set(ctx: &egui::Context, value: bool) {
    let time = if value { 0.12 } else { 0. };
    ON.store(value, Ordering::Relaxed);
    if ctx.style().animation_time != time {
        ctx.all_styles_mut(|style| style.animation_time = time);
    }
}

/// Arranca rápido y frena al llegar.
pub fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}

/// De 0 a 1 mientras `value` es verdadero, y de vuelta.
pub fn toggle(ctx: &egui::Context, id: Id, value: bool, seconds: f32) -> f32 {
    let seconds = if on() { seconds } else { 0. };
    ctx.animate_bool_with_time(id, value, seconds)
}

pub fn value(ctx: &egui::Context, id: Id, target: f32, seconds: f32) -> f32 {
    let seconds = if on() { seconds } else { 0. };
    ctx.animate_value_with_time(id, target, seconds)
}

/// Entrada tras `elapsed` segundos, con un retraso para escalonar elementos.
pub fn enter(ctx: &egui::Context, elapsed: f32, delay: f32, seconds: f32) -> f32 {
    if !on() || elapsed >= delay + seconds {
        return 1.;
    }
    ctx.request_repaint();
    ease((elapsed - delay) / seconds)
}

/// Va de 0 a 1 cada vez que cambia `key`. La primera vez ya está en 1.
pub fn since(ctx: &egui::Context, id: Id, key: impl Hash, seconds: f32) -> f32 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    let key = hasher.finish();
    let now = ctx.input(|i| i.time);
    let started = ctx.data_mut(|d| {
        let state = d.get_temp_mut_or_insert_with(id, || (key, f64::NEG_INFINITY));
        if state.0 != key {
            *state = (key, now);
        }
        state.1
    });
    if started.is_infinite() {
        return 1.;
    }
    enter(ctx, (now - started) as f32, 0., seconds)
}

/// Lleva un rectángulo hasta su nuevo lugar. La primera vez aparece ya puesto.
pub fn glide(ctx: &egui::Context, id: Id, target: Rect, seconds: f32) -> Rect {
    let now = ctx.input(|i| i.time);
    let at = |(from, to, start): (Rect, Rect, f64)| {
        let t = ease((now - start) as f32 / seconds);
        Rect::from_min_max(from.min.lerp(to.min, t), from.max.lerp(to.max, t))
    };
    let state = ctx.data_mut(|d| {
        let state = d.get_temp_mut_or_insert_with(id, || (target, target, f64::NEG_INFINITY));
        if state.1 != target {
            *state = (at(*state), target, now);
        }
        *state
    });
    if !on() || now - state.2 >= f64::from(seconds) {
        return target;
    }
    ctx.request_repaint();
    at(state)
}

/// Olvida la posición para que la próxima aparición no venga desde lejos.
pub fn forget(ctx: &egui::Context, id: Id) {
    ctx.data_mut(|d| d.remove::<(Rect, Rect, f64)>(id));
}

pub fn scale(rect: Rect, factor: f32) -> Rect {
    Rect::from_center_size(rect.center(), rect.size() * factor)
}

/// Barritas que se mueven sobre la portada de lo que suena.
pub fn bars(ui: &egui::Ui, cover: Rect, playing: bool, color: Color32) {
    let ctx = ui.ctx();
    let live = toggle(ctx, Id::new("layer-bars"), playing, 0.3);
    let time = if on() { ctx.input(|i| i.time) } else { 0.4 };
    let p = ui.painter();
    p.rect_filled(
        cover,
        (cover.width() * 0.16).min(14.),
        Color32::from_black_alpha(130),
    );
    for i in 0..3 {
        let wave = (time * (5.2 + f64::from(i) * 1.3) + f64::from(i) * 1.9).sin() as f32;
        let height = 4. + live * (6. + 6. * wave);
        let x = cover.center().x + (i as f32 - 1.) * 7.;
        let base = cover.center().y + 9.;
        p.rect_filled(
            Rect::from_min_max(pos2(x - 2., base - height), pos2(x + 2., base)),
            1.5,
            color,
        );
    }
    // Quince cuadros por segundo bastan y casi no gastan.
    if playing && on() && ctx.input(|i| i.viewport().focused.unwrap_or(true)) {
        ctx.request_repaint_after(Duration::from_millis(66));
    }
}

/// Chispas al guardar una canción en Me gusta.
pub fn burst(ui: &egui::Ui, center: egui::Pos2, t: f32, color: Color32) {
    if t >= 1. {
        return;
    }
    let p = ui.painter();
    let fade = color.gamma_multiply(1. - t);
    p.circle_stroke(
        center,
        12. + 9. * t,
        egui::Stroke::new(2.5 * (1. - t), fade),
    );
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.;
        p.circle_filled(
            center + vec2(a.cos(), a.sin()) * (13. + 11. * t),
            2.4 * (1. - t),
            fade,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &egui::Context, time: f64, mut draw: impl FnMut(&egui::Context)) {
        let input = egui::RawInput {
            time: Some(time),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| draw(ctx));
    }

    #[test]
    fn changes_animate_but_the_first_appearance_does_not() {
        let ctx = egui::Context::default();
        let id = Id::new("prueba");
        let (mut t, mut r) = (0., Rect::ZERO);
        let here = Rect::from_min_size(pos2(0., 0.), vec2(10., 10.));
        let there = here.translate(vec2(100., 0.));
        frame(&ctx, 1., |c| {
            t = since(c, id, "a", 0.4);
            r = glide(c, id.with(1), here, 0.4);
        });
        assert_eq!((t, r), (1., here));
        for (time, moving) in [(2., true), (2.2, true), (2.5, false)] {
            frame(&ctx, time, |c| {
                t = since(c, id, "b", 0.4);
                r = glide(c, id.with(1), there, 0.4);
            });
            assert_eq!(t < 1., moving, "{time}");
            assert_eq!(r != there, moving, "{time}");
        }
    }

    #[test]
    fn easing_stays_in_range_and_never_goes_back() {
        let steps: Vec<_> = (-2..=12).map(|i| ease(i as f32 / 10.)).collect();
        assert!(steps.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!((steps[0], steps[14]), (0., 1.));
    }
}
