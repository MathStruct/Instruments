//! A row of drawbars: pulled towards the player, that is down, a bar gets louder in steps.

use egui::{Align2, FontId, Key, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};

use crate::palette::Palette;
use crate::texts::{describe_param_detail, param_short};
use crate::{EditorHost, ParamAccess};

const LABEL: f32 = 16.0;
const TRAVEL: f32 = 72.0;
const HANDLE: f32 = 20.0;
const WIDEST: f32 = 46.0;
/// Height of a row.
pub const HEIGHT: f32 = LABEL + TRAVEL + HANDLE;

/// Colour of a handle, which on these organs tells the player what the bar does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    White,
    Black,
    Brown,
}

/// The step a handle has when its middle is at `y`, for a bar whose top is at `top`.
fn step_at(y: f32, top: f32, steps: f32) -> f32 {
    ((y - top - LABEL - HANDLE / 2.0) / TRAVEL * steps)
        .round()
        .clamp(0.0, steps)
}

/// Shows parameters `first..` as drawbars, one per handle. Their range starts at 0.
pub fn drawbars(
    ui: &mut Ui,
    params: &dyn ParamAccess,
    first: usize,
    handles: &[Handle],
    host: &dyn EditorHost,
    palette: Palette,
) {
    let width = (ui.available_width() / handles.len() as f32).min(WIDEST);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (i, &handle) in handles.iter().enumerate() {
            drawbar(ui, params, first + i, handle, width, host, palette);
        }
    });
}

fn drawbar(
    ui: &mut Ui,
    params: &dyn ParamAccess,
    index: usize,
    handle: Handle,
    width: f32,
    host: &dyn EditorHost,
    palette: Palette,
) {
    let desc = &params.table().entries()[index];
    let original = params.value(index);
    let mut value = original;
    let midi = host.midi();
    let mapping = midi.and_then(|midi| midi.mapping(desc.id));
    let detail = midi.and_then(|midi| crate::midi::detail(midi, desc.id, mapping));
    let (rect, response) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click_and_drag());
    let primary = response.is_pointer_button_down_on()
        && ui.input(|i| i.pointer.button_down(egui::PointerButton::Primary));
    if primary && let Some(at) = response.interact_pointer_pos() {
        value = step_at(at.y, rect.top(), desc.max);
    }
    if response.has_focus() {
        let (up, down) = ui.input(|i| (i.num_presses(Key::ArrowUp), i.num_presses(Key::ArrowDown)));
        value = (value + down as f32 - up as f32).clamp(desc.min, desc.max);
    }
    let label = param_short("param", desc);
    response.widget_info(|| WidgetInfo::slider(true, f64::from(value), label));

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let x = rect.center().x;
        let top = rect.top() + LABEL;
        let y = top + value / desc.max * TRAVEL;
        painter.text(
            pos2(x, rect.top()),
            Align2::CENTER_TOP,
            label,
            FontId::proportional(11.0),
            palette.secondary,
        );
        let slot = Rect::from_min_max(pos2(x - 2.0, top), pos2(x + 2.0, rect.bottom()));
        painter.rect_filled(slot, 2.0, palette.sunken);
        painter.rect_filled(
            Rect::from_min_max(slot.min, pos2(slot.max.x, y)),
            2.0,
            palette.ink,
        );
        let cap = Rect::from_min_size(pos2(x - (width - 6.0) / 2.0, y), vec2(width - 6.0, HANDLE));
        let (fill, text) = match handle {
            Handle::White => (palette.surface, palette.ink),
            Handle::Black => (palette.ink, palette.surface),
            Handle::Brown => (palette.secondary, palette.surface),
        };
        let edge = if response.hovered() || primary {
            palette.ink
        } else {
            palette.strong
        };
        painter.rect(cap, 3.0, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
        painter.text(
            cap.center(),
            Align2::CENTER_CENTER,
            value as u32,
            FontId::proportional(12.0),
            text,
        );
        let learning = midi.is_some_and(|midi| midi.learning() == Some(desc.id));
        if response.has_focus() || learning || mapping.is_some() {
            painter.rect_stroke(
                cap.expand(2.0),
                4.0,
                Stroke::new(1.0, palette.secondary),
                StrokeKind::Outside,
            );
        }
    }
    if let Some(midi) = midi {
        crate::midi::menu(&response, desc, midi, mapping);
    }
    describe_param_detail(response, "param", desc, detail.as_deref());

    let mut changed = primary && params.set_gesture(index, true);
    if value != original {
        params.set(index, value);
        changed = true;
    }
    if !primary {
        changed |= params.set_gesture(index, false);
    }
    if changed {
        host.request_flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handle_stays_where_the_pointer_holds_it() {
        for step in 0..=8 {
            let middle = 100.0 + LABEL + step as f32 / 8.0 * TRAVEL + HANDLE / 2.0;
            assert_eq!(step_at(middle, 100.0, 8.0), step as f32);
        }
        assert_eq!(step_at(0.0, 100.0, 8.0), 0.0);
        assert_eq!(step_at(999.0, 100.0, 8.0), 8.0);
    }
}
