//! Símbolo de Layer: un ecualizador de cuadritos que gana uno al crecer la biblioteca.
use eframe::egui::{self, vec2, Color32, Pos2, Rect};

/// Cuadritos con los que empieza una biblioteca vacía.
const BASE: usize = 3;
/// Canciones necesarias para cada cuadrito nuevo.
const MILESTONES: [usize; 6] = [1, 10, 25, 50, 100, 250];
/// (columna, fila desde abajo), en el orden en que se encienden.
const CELLS: [(usize, usize); 9] = [
    (0, 0),
    (1, 0),
    (2, 0),
    (1, 1),
    (2, 1),
    (0, 1),
    (1, 2),
    (2, 2),
    (1, 3),
];
const COLUMNS: f32 = 3.;
const ROWS: f32 = 4.;
/// Separación entre cuadritos respecto a su lado.
const GAP: f32 = 0.24;

/// Cuadritos encendidos.
pub fn lit(songs: usize) -> usize {
    BASE + MILESTONES.iter().filter(|n| songs >= **n).count()
}

fn count(n: usize) -> String {
    format!("{n} {}", if n == 1 { "canción" } else { "canciones" })
}

/// Explica el símbolo: cuántas canciones hay y cuántas faltan.
pub fn progress(songs: usize) -> String {
    match MILESTONES.iter().find(|n| **n > songs) {
        Some(next) => format!(
            "{} · con {} más ganas otro cuadrito",
            count(songs),
            next - songs
        ),
        None => format!("{} · símbolo completo", count(songs)),
    }
}

fn cell_rect(area: Rect, cell: (usize, usize)) -> Rect {
    let side = area.height() / (ROWS + GAP * (ROWS - 1.));
    let step = side * (1. + GAP);
    let width = side * COLUMNS + side * GAP * (COLUMNS - 1.);
    let left = area.center().x - width / 2.;
    Rect::from_min_size(
        egui::pos2(
            left + cell.0 as f32 * step,
            area.bottom() - side - cell.1 as f32 * step,
        ),
        vec2(side, side),
    )
}

fn shade(accent: Color32, row: usize) -> Color32 {
    accent.lerp_to_gamma(Color32::BLACK, (3 - row) as f32 * 0.07)
}

/// `level` puede ser fraccionario: el último cuadrito aparece creciendo.
pub fn paint(
    painter: &egui::Painter,
    center: Pos2,
    height: f32,
    level: f32,
    accent: Color32,
    empty: Color32,
) {
    let area = Rect::from_center_size(center, vec2(height, height));
    for (i, cell) in CELLS.iter().enumerate() {
        let rect = cell_rect(area, *cell);
        let round = rect.width() * 0.26;
        painter.rect_filled(rect, round, empty);
        let grown = (level - i as f32).clamp(0., 1.);
        if grown > 0. {
            painter.rect_filled(
                Rect::from_center_size(rect.center(), rect.size() * grown),
                round * grown,
                shade(accent, cell.1),
            );
        }
    }
}

/// El mismo símbolo como icono de la ventana.
pub fn icon(level: usize) -> egui::IconData {
    const SIDE: usize = 64;
    let area = Rect::from_min_size(Pos2::ZERO, vec2(SIDE as f32, SIDE as f32));
    let inner = area.shrink(8.);
    let cells = CELLS.map(|cell| cell_rect(inner, cell));
    let inside = |rect: Rect, round: f32, p: Pos2| {
        let core = rect.shrink(round);
        (p - core.clamp(p)).length() <= round
    };
    let mut rgba = Vec::with_capacity(SIDE * SIDE * 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let p = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
            let color = if let Some(i) = cells.iter().position(|r| inside(*r, 2.5, p)) {
                if i < level {
                    shade(Color32::from_rgb(255, 233, 61), CELLS[i].1)
                } else {
                    Color32::from_rgb(62, 62, 68)
                }
            } else if inside(area, 14., p) {
                Color32::from_rgb(24, 24, 28)
            } else {
                Color32::TRANSPARENT
            };
            rgba.extend(color.to_array());
        }
    }
    egui::IconData {
        rgba,
        width: SIDE as u32,
        height: SIDE as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_symbol_grows_with_the_library_and_never_overflows() {
        assert_eq!(MILESTONES.len() + BASE, CELLS.len());
        assert_eq!([0, 1, 9, 10, 249, 250].map(lit), [3, 4, 4, 5, 8, 9]);
        assert_eq!(lit(100_000), CELLS.len());
        assert_eq!(progress(1), "1 canción · con 9 más ganas otro cuadrito");
        assert!(progress(500).contains("completo"));
    }

    #[test]
    fn every_level_draws_a_different_icon() {
        let icons: Vec<_> = (1..=CELLS.len()).map(|n| icon(n).rgba).collect();
        assert!(icons.iter().all(|i| i.len() == 64 * 64 * 4));
        assert!(icons.windows(2).all(|pair| pair[0] != pair[1]));
    }
}
