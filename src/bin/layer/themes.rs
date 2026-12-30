use super::*;
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Light,
    Dark,
    System,
}
impl Mode {
    pub fn parse(s: &str) -> Self {
        match s {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "Claro",
            Self::Dark => "Oscuro",
            Self::System => "Sistema",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Palette {
    pub bg: egui::Color32,
    pub white: egui::Color32,
    pub ink: egui::Color32,
    pub body: egui::Color32,
    pub muted: egui::Color32,
    pub border: egui::Color32,
    pub soft: egui::Color32,
    pub yellow: egui::Color32,
    pub pink: egui::Color32,
    pub on_accent: egui::Color32,
    pub dark: bool,
}
const fn rgb(r: u8, g: u8, b: u8) -> egui::Color32 {
    egui::Color32::from_rgb(r, g, b)
}
impl Palette {
    pub const LIGHT: Self = Self {
        bg: rgb(255, 254, 250),
        white: rgb(255, 255, 255),
        ink: rgb(17, 17, 17),
        body: rgb(102, 102, 96),
        muted: rgb(108, 108, 102),
        border: rgb(236, 236, 230),
        soft: rgb(245, 245, 240),
        yellow: rgb(255, 233, 61),
        pink: rgb(255, 233, 241),
        on_accent: rgb(17, 17, 17),
        dark: false,
    };
    pub const DARK: Self = Self {
        bg: rgb(18, 18, 20),
        white: rgb(25, 25, 28),
        ink: rgb(244, 244, 240),
        body: rgb(195, 195, 188),
        muted: rgb(155, 155, 150),
        border: rgb(52, 52, 55),
        soft: rgb(37, 37, 41),
        yellow: rgb(255, 233, 61),
        pink: rgb(90, 39, 60),
        on_accent: rgb(17, 17, 17),
        dark: true,
    };
    fn scheme(v: &Value) -> Option<Self> {
        let c = &v["colours"];
        let color = |k: &str| -> Option<egui::Color32> {
            let s = c[k].as_str()?.trim_start_matches('#');
            if s.len() != 6 {
                return None;
            }
            let n = u32::from_str_radix(s, 16).ok()?;
            Some(rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
        };
        let dark = v["mode"].as_str()? == "dark";
        Some(Self {
            bg: color("background")?,
            white: color("surfaceContainerLow")?,
            ink: color("onSurface")?,
            body: color("onSurfaceVariant")?,
            muted: color("onSurfaceVariant")?,
            border: color("outlineVariant")?,
            soft: color("surfaceContainerHigh")?,
            yellow: color("primary")?,
            on_accent: color("onPrimary")?,
            pink: if dark {
                rgb(90, 39, 60)
            } else {
                rgb(255, 233, 241)
            },
            dark,
        })
    }
    /// Acento para textos y barras: en claro se oscurece hasta que se distinga del fondo.
    pub fn accent_text(self) -> egui::Color32 {
        self.accent_with_contrast(4.5)
    }
    pub fn accent_bar(self) -> egui::Color32 {
        self.accent_with_contrast(3.0)
    }
    fn accent_with_contrast(self, min: f32) -> egui::Color32 {
        let mut color = self.yellow;
        if self.dark {
            return color;
        }
        // Se mide contra la superficie clara más oscura donde se usa.
        let base = luminance(self.border) + 0.05;
        for _ in 0..40 {
            if base / (luminance(color) + 0.05) >= min {
                break;
            }
            color = color.lerp_to_gamma(rgb(0, 0, 0), 0.06);
        }
        color
    }
    fn apply(self, ctx: &egui::Context) {
        // Sólo el hilo de la interfaz pinta; los trabajadores no leen esta paleta.
        COLORS.with(|p| p.set(self));
        let mut v = if self.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        v.panel_fill = self.white;
        v.window_fill = self.bg;
        v.extreme_bg_color = self.bg;
        v.faint_bg_color = self.soft;
        v.override_text_color = None;
        v.selection.bg_fill = self.yellow;
        v.selection.stroke.color = self.on_accent;
        v.hyperlink_color = if self.dark { self.yellow } else { self.ink };
        v.window_stroke = egui::Stroke::new(1.0_f32, self.border);
        v.window_rounding = egui::Rounding::same(18.0);
        v.menu_rounding = egui::Rounding::same(12.0);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.bg_fill = self.white;
            w.weak_bg_fill = self.white;
            w.bg_stroke = egui::Stroke::new(1.0_f32, self.border);
            w.fg_stroke = egui::Stroke::new(1.0_f32, self.ink);
            w.rounding = egui::Rounding::same(10.0);
        }
        v.widgets.hovered.bg_fill = self.soft;
        v.widgets.hovered.weak_bg_fill = self.soft;
        // egui usa también active.fg_stroke para títulos y texto strong.
        // El color on_accent se reserva a selección y botones de acento.
        v.widgets.active.bg_fill = self.soft;
        v.widgets.active.weak_bg_fill = self.soft;
        ctx.set_visuals(v);
    }
}
thread_local! { static COLORS: Cell<Palette> = const {Cell::new(Palette::LIGHT)}; }
pub(super) fn colors() -> Palette {
    COLORS.with(Cell::get)
}

fn system_palette() -> Palette {
    if let Some(p) = fs::read_to_string(home().join(".local/state/caelestia/scheme.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| Palette::scheme(&v))
    {
        return p;
    }
    // GTK es el respaldo cuando Caelestia no ha escrito todavía su esquema.
    let css = fs::read_to_string(home().join(".config/gtk-3.0/gtk.css")).unwrap_or_default();
    let gtk = |key: &str| {
        css.lines().find_map(|line| {
            let rest = line.trim().strip_prefix(&format!("@define-color {key} "))?;
            let n = u32::from_str_radix(
                rest.trim().trim_end_matches(';').trim_start_matches('#'),
                16,
            )
            .ok()?;
            Some(rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
        })
    };
    let bg = gtk("window_bg_color");
    let mut p = if bg.is_some_and(|c| (c.r() as u32 + c.g() as u32 + c.b() as u32) < 384) {
        Palette::DARK
    } else {
        Palette::LIGHT
    };
    if let Some(c) = bg {
        p.bg = c;
    }
    if let Some(c) = gtk("window_fg_color") {
        p.ink = c;
    }
    if let Some(c) = gtk("accent_color") {
        p.yellow = c;
    }
    if let Some(c) = gtk("accent_fg_color") {
        p.on_accent = c;
    }
    p
}

pub(super) struct Manager {
    pub mode: Mode,
    pub accent: usize,
    pub motion: bool,
    system: Palette,
    applied: Option<(Palette, egui::Theme)>,
    rx: mpsc::Receiver<Palette>,
}
impl Manager {
    pub fn new(mode: Mode) -> Self {
        let system = system_palette();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            while tx.send(system_palette()).is_ok() {
                thread::sleep(Duration::from_secs(2));
            }
        });
        Self {
            mode,
            accent: 0,
            motion: true,
            system,
            applied: None,
            rx,
        }
    }
    #[cfg(target_os = "linux")]
    pub(super) fn reset_window(&mut self) {
        self.applied = None;
    }

    pub fn update(&mut self, ctx: &egui::Context) {
        for p in self.rx.try_iter() {
            self.system = p;
        }
        let mut p = match self.mode {
            Mode::Light => Palette::LIGHT,
            Mode::Dark => Palette::DARK,
            // En Windows no hay esquema de escritorio que leer: manda el modo del sistema.
            Mode::System if cfg!(windows) => match ctx.system_theme() {
                Some(egui::Theme::Dark) => Palette::DARK,
                _ => Palette::LIGHT,
            },
            Mode::System => self.system,
        };
        // El selector de colores muestra el amarillo de la paleta en uso.
        if cfg!(windows) && self.mode == Mode::System {
            self.system = p;
        }
        if let Some(color) = accent_color(self.accent) {
            p.yellow = color;
            // White or black always provides at least 4.5:1 on a solid color.
            p.on_accent = if luminance(color) > 0.179 {
                rgb(0, 0, 0)
            } else {
                rgb(255, 255, 255)
            };
        }
        // egui guarda un estilo por tema: si el sistema cambia, hay que volver a aplicarlo.
        let current = Some((p, ctx.theme()));
        if self.applied != current {
            p.apply(ctx);
            self.applied = current;
        }
    }
    pub fn selector(&mut self, ui: &mut egui::Ui) -> bool {
        let old = self.mode;
        let old_accent = self.accent;
        let old_motion = self.motion;
        let menu = ui.menu_button(
            egui::RichText::new("      Apariencia      ").size(14.),
            |ui| {
                ui.set_min_width(186.);
                ui.spacing_mut().button_padding = egui::vec2(9., 6.);
                ui.label(egui::RichText::new("Tema").strong());
                for mode in [Mode::System, Mode::Light, Mode::Dark] {
                    ui.selectable_value(&mut self.mode, mode, mode.label());
                }
                ui.separator();
                ui.label(egui::RichText::new("Color de acento").strong());
                for (index, (name, color)) in ACCENTS.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let (dot, response) =
                            ui.allocate_exact_size(egui::vec2(18., 22.), egui::Sense::click());
                        let original = match self.mode {
                            Mode::System => self.system.yellow,
                            Mode::Light => Palette::LIGHT.yellow,
                            Mode::Dark => Palette::DARK.yellow,
                        };
                        ui.painter()
                            .circle_filled(dot.center(), 6., color.unwrap_or(original));
                        if response.clicked() {
                            self.accent = index;
                        }
                        ui.selectable_value(&mut self.accent, index, *name);
                    });
                }
                ui.separator();
                ui.checkbox(&mut self.motion, "Animaciones");
            },
        );
        let rect = menu.response.rect;
        super::tour::mark(ui.ctx(), "appearance", rect);
        ui.painter().circle_filled(
            rect.left_center() + egui::vec2(19., 0.),
            6.,
            colors().yellow,
        );
        let c = rect.right_center() - egui::vec2(18., 0.);
        ui.painter().add(egui::Shape::line(
            vec![
                c + egui::vec2(-4., -2.),
                c + egui::vec2(0., 2.),
                c + egui::vec2(4., -2.),
            ],
            egui::Stroke::new(1.6_f32, colors().body),
        ));
        old != self.mode || old_accent != self.accent || old_motion != self.motion
    }
}

const ACCENTS: [(&str, Option<egui::Color32>); 6] = [
    ("Original", None),
    ("Rosa", Some(rgb(239, 90, 133))),
    ("Violeta", Some(rgb(169, 127, 237))),
    ("Océano", Some(rgb(70, 184, 210))),
    ("Verde", Some(rgb(89, 200, 133))),
    ("Ámbar", Some(rgb(245, 181, 66))),
];
fn accent_color(index: usize) -> Option<egui::Color32> {
    ACCENTS.get(index).and_then(|(_, color)| *color)
}
fn luminance(color: egui::Color32) -> f32 {
    fn channel(c: u8) -> f32 {
        let v = c as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follows_arbitrary_system_accent() {
        let mut v = serde_json::json!({"mode":"dark","colours":{"background":"120d10","surfaceContainerLow":"181216","onSurface":"f2e1ea","onSurfaceVariant":"b6a7b0","outlineVariant":"50454c","surfaceContainerHigh":"251d23","primary":"1234ab","onPrimary":"ffffff"}});
        assert_eq!(Palette::scheme(&v).unwrap().yellow, rgb(18, 52, 171));
        v["colours"]["primary"] = Value::from("5f310b");
        assert_eq!(Palette::scheme(&v).unwrap().yellow, rgb(95, 49, 11));
        v["colours"]["primary"] = Value::from("broken");
        assert!(Palette::scheme(&v).is_none());
    }
    #[test]
    fn strong_text_and_selection_keep_their_own_contrast() {
        let ctx = egui::Context::default();
        for palette in [Palette::LIGHT, Palette::DARK] {
            palette.apply(&ctx);
            let style = ctx.style();
            assert_eq!(style.visuals.strong_text_color(), palette.ink);
            assert_eq!(style.visuals.selection.stroke.color, palette.on_accent);
            assert_ne!(
                style.visuals.selection.bg_fill,
                style.visuals.selection.stroke.color
            );
        }
    }

    #[test]
    fn light_accent_is_visible_in_text_and_bars() {
        let mut p = Palette::LIGHT;
        for index in 0..ACCENTS.len() {
            p.yellow = accent_color(index).unwrap_or(Palette::LIGHT.yellow);
            let ratio = |c| (luminance(p.border) + 0.05) / (luminance(c) + 0.05);
            assert!(ratio(p.accent_text()) >= 4.5, "texto {index}");
            assert!(ratio(p.accent_bar()) >= 3.0, "barra {index}");
        }
        assert_eq!(Palette::DARK.accent_text(), Palette::DARK.yellow);
    }

    #[test]
    fn every_accent_has_readable_foreground() {
        for index in 1..ACCENTS.len() {
            let l = luminance(accent_color(index).unwrap());
            let ratio = if l > 0.179 {
                (l + 0.05) / 0.05
            } else {
                1.05 / (l + 0.05)
            };
            assert!(ratio >= 4.5, "accent {index}: {ratio}");
        }
    }
}
