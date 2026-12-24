//! Several keyboards above each other, as on an organ's console.

use egui::{Align2, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, vec2};

use crate::palette::Palette;
use crate::{UiText, describe};

const KEY_HEIGHT: f32 = 32.0;
const GAP: f32 = 6.0;
const LABEL_WIDTH: f32 = 76.0;

/// One keyboard. `code` is what its lowest key is called; the others count up from it.
#[derive(Clone, Copy, Debug)]
pub struct Keyboard<'a> {
    pub name: &'a str,
    /// The lowest key as a MIDI number, for the pattern of black and white keys.
    pub first: u8,
    pub keys: u8,
    pub code: u8,
}

fn is_black(midi: u8) -> bool {
    matches!(midi % 12, 1 | 3 | 6 | 8 | 10)
}

fn whites(from: u8, to: u8) -> f32 {
    (from..to).filter(|&midi| !is_black(midi)).count() as f32
}

impl Keyboard<'_> {
    /// The rectangle of `key`, counted from 0, on a keyboard whose left top corner is `origin`.
    fn rect(&self, origin: Pos2, white: f32, key: u8) -> Rect {
        let before = whites(self.first, self.first + key);
        let (x, width, height) = if is_black(self.first + key) {
            (before - 0.31, 0.62, 0.6)
        } else {
            (before, 1.0, 1.0)
        };
        Rect::from_min_size(
            origin + vec2(x * white, 0.0),
            vec2(width * white, height * KEY_HEIGHT),
        )
    }

    /// The code of the key at `pos`; black keys lie on top.
    fn key_at(&self, origin: Pos2, white: f32, pos: Pos2) -> Option<u8> {
        let hit = |black: bool| {
            (0..self.keys).find(|&key| {
                is_black(self.first + key) == black && self.rect(origin, white, key).contains(pos)
            })
        };
        hit(true).or_else(|| hit(false)).map(|key| self.code + key)
    }
}

/// Height of `rows` keyboards.
pub fn height(rows: usize) -> f32 {
    rows as f32 * (KEY_HEIGHT + GAP) - GAP
}

/// Draws the keyboards from top to bottom and returns the code of the key under the pressed
/// pointer. `held` tells which keys sound for other reasons.
pub fn keyboards(
    ui: &mut Ui,
    rows: &[Keyboard<'_>],
    held: impl Fn(u8) -> bool,
    text: &UiText,
    palette: Palette,
) -> Option<u8> {
    let size = vec2(ui.available_width(), height(rows.len()));
    let (response, painter) = ui.allocate_painter(size, Sense::click_and_drag());
    let response = describe(response, text);
    let area = response.rect;
    let widest = rows
        .iter()
        .map(|row| whites(row.first, row.first + row.keys))
        .fold(1.0, f32::max);
    let white = (area.width() - LABEL_WIDTH) / widest;
    let origin = |row: usize| area.min + vec2(LABEL_WIDTH, row as f32 * (KEY_HEIGHT + GAP));
    let pressed = response.is_pointer_button_down_on()
        && ui.input(|i| i.pointer.button_down(egui::PointerButton::Primary));
    let playing = pressed
        .then(|| response.interact_pointer_pos())
        .flatten()
        .and_then(|pos| {
            rows.iter()
                .enumerate()
                .find_map(|(i, row)| row.key_at(origin(i), white, pos))
        });
    for (i, row) in rows.iter().enumerate() {
        let origin = origin(i);
        painter.text(
            Pos2::new(area.left(), origin.y + KEY_HEIGHT / 2.0),
            Align2::LEFT_CENTER,
            row.name,
            FontId::proportional(12.0),
            palette.secondary,
        );
        for black in [false, true] {
            for key in (0..row.keys).filter(|&key| is_black(row.first + key) == black) {
                let code = row.code + key;
                let fill = match (held(code) || playing == Some(code), black) {
                    (true, _) => palette.secondary,
                    (false, true) => palette.ink,
                    (false, false) => palette.surface,
                };
                painter.rect(
                    row.rect(origin, white, key),
                    1.0,
                    fill,
                    Stroke::new(1.0, palette.strong),
                    StrokeKind::Inside,
                );
            }
        }
    }
    playing
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_found_where_it_is_drawn() {
        let origin = Pos2::new(48.0, 10.0);
        for (first, keys, code) in [(36, 61, 128), (36, 25, 192), (48, 49, 48), (41, 12, 0)] {
            let row = Keyboard {
                name: "",
                first,
                keys,
                code,
            };
            for key in 0..keys {
                let rect = row.rect(origin, 18.0, key);
                let front = Pos2::new(rect.center().x, rect.bottom() - 1.0);
                assert_eq!(row.key_at(origin, 18.0, front), Some(code + key));
            }
            assert_eq!(row.key_at(origin, 18.0, Pos2::new(900.0, 20.0)), None);
        }
    }
}
