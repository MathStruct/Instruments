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

/// How far a black key reaches over the white key before it, in white keys.
const OVERHANG: f32 = 0.31;

/// Whether the pointer holds something down in the area of `response`. A browser that cancels a
/// touch (a call, a system gesture) does not let go of the button; the touch is then over all the
/// same, until the next press.
pub fn is_held_down(ui: &Ui, response: &egui::Response) -> bool {
    use egui::{Event, PointerButton::Primary, TouchPhase};
    let id = response.id.with("cancelled");
    let mut cancelled = ui.data(|d| d.get_temp(id).unwrap_or(false));
    let down = ui.input(|i| {
        for event in &i.events {
            match event {
                Event::Touch {
                    phase: TouchPhase::Cancel,
                    ..
                } => cancelled = true,
                Event::Touch {
                    phase: TouchPhase::Start,
                    ..
                }
                | Event::PointerButton {
                    button: Primary,
                    pressed: true,
                    ..
                } => cancelled = false,
                _ => {}
            }
        }
        i.pointer.button_down(Primary)
    });
    cancelled &= down;
    ui.data_mut(|d| d.insert_temp(id, cancelled));
    down && !cancelled && response.is_pointer_button_down_on()
}

impl Keyboard<'_> {
    /// Its width in white keys. A black key at either end stands out.
    fn width(&self) -> f32 {
        let end = self.first + self.keys;
        let last = if self.keys > 0 && is_black(end - 1) {
            OVERHANG
        } else {
            0.0
        };
        self.lead() + whites(self.first, end) + last
    }

    fn lead(&self) -> f32 {
        if is_black(self.first) { OVERHANG } else { 0.0 }
    }

    /// The rectangle of `key`, counted from 0, on a keyboard whose left top corner is `origin`.
    fn rect(&self, origin: Pos2, white: f32, key: u8) -> Rect {
        let before = self.lead() + whites(self.first, self.first + key);
        let (x, width, height) = if is_black(self.first + key) {
            (before - OVERHANG, 2.0 * OVERHANG, 0.6)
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
        .map(Keyboard::width)
        .fold(0.0, f32::max)
        .max(2.0 * OVERHANG);
    let white = (area.width() - LABEL_WIDTH) / widest;
    let origin = |row: usize| area.min + vec2(LABEL_WIDTH, row as f32 * (KEY_HEIGHT + GAP));
    let pressed = is_held_down(ui, &response);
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

    /// eframe on the web reports a cancelled touch without letting go of the button.
    #[test]
    fn a_cancelled_touch_lets_go_until_the_next_press() {
        use egui::{Event, PointerButton, RawInput, TouchDeviceId, TouchId, TouchPhase};
        let ctx = egui::Context::default();
        let row = Keyboard {
            name: "",
            first: 60,
            keys: 12,
            code: 7,
        };
        let pos = Pos2::new(LABEL_WIDTH + 30.0, 30.0);
        let frame = |events: Vec<Event>| {
            let mut playing = None;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 200.0))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        let text = UiText {
                            namespace: "",
                            key: "",
                            short: "",
                            description: "",
                        };
                        playing = keyboards(ui, &[row], |_| false, &text, Palette::DARK);
                    });
            });
            output.textures_delta.clear();
            playing
        };
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let cancel = Event::Touch {
            device_id: TouchDeviceId(0),
            id: TouchId(0),
            phase: TouchPhase::Cancel,
            pos,
            force: None,
        };
        frame(vec![Event::PointerMoved(pos)]);
        let pressed = frame(vec![button(true)]);
        assert!(pressed.is_some());
        assert_eq!(frame(vec![]), pressed);
        assert_eq!(frame(vec![cancel]), None);
        assert_eq!(frame(vec![]), None);
        frame(vec![button(false)]);
        assert_eq!(frame(vec![button(true)]), pressed);
    }

    #[test]
    fn a_black_key_at_either_end_lies_inside_the_keyboard() {
        for (first, keys) in [
            (61, 1),
            (61, 3),
            (60, 2),
            (126, 2),
            (125, 3),
            (36, 61),
            (0, 128),
        ] {
            let row = Keyboard {
                name: "",
                first,
                keys,
                code: 0,
            };
            for key in 0..keys {
                let rect = row.rect(Pos2::ZERO, 1.0, key);
                assert!(
                    rect.left() >= -1e-4 && rect.right() <= row.width() + 1e-4,
                    "{first} + {key}: {rect:?} of {}",
                    row.width()
                );
            }
        }
    }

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
