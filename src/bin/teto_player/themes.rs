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
        muted: rgb(126, 126, 120),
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
    system: Palette,
    applied: Option<Palette>,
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
            system,
            applied: None,
            rx,
        }
    }
    pub fn update(&mut self, ctx: &egui::Context) {
        for p in self.rx.try_iter() {
            self.system = p;
        }
        let p = match self.mode {
            Mode::Light => Palette::LIGHT,
            Mode::Dark => Palette::DARK,
            Mode::System => self.system,
        };
        if self.applied != Some(p) {
            p.apply(ctx);
            self.applied = Some(p);
        }
    }
    pub fn selector(&mut self, ui: &mut egui::Ui) -> bool {
        let old = self.mode;
        egui::ComboBox::from_id_salt("aur-theme")
            .width(96.0)
            .selected_text(self.mode.label())
            .show_ui(ui, |ui| {
                for mode in [Mode::Light, Mode::Dark, Mode::System] {
                    ui.selectable_value(&mut self.mode, mode, mode.label());
                }
            })
            .response
            .on_hover_text("Apariencia · Sistema sigue los colores de Caelestia");
        old != self.mode
    }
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
}
