//! The editor's slider: a thin rail, ink up to the knob, an ink knob ringed by the page colour.
//! egui's own slider paints rail and knob in one colour, which cannot give a black knob on a
//! light rail. Clicking or dragging anywhere on the rail sets the value; arrow keys step 1 %
//! of the travel (Shift: 0.1 %) when it has keyboard focus.

use std::ops::RangeInclusive;

use egui::{Key, Rect, Response, Sense, Stroke, Ui, WidgetInfo, pos2, vec2};

use super::palette::Palette;

const HEIGHT: f32 = 20.0;
const RAIL: f32 = 3.0;
const KNOB: f32 = 6.5;

/// Position along the rail (0..=1) of `value`; logarithmic when `log` (requires min > 0).
pub fn position(value: f32, range: &RangeInclusive<f32>, log: bool) -> f32 {
    let (min, max) = (*range.start(), *range.end());
    let t = if log {
        (value / min).ln() / (max / min).ln()
    } else {
        (value - min) / (max - min)
    };
    t.clamp(0.0, 1.0)
}

/// The value at position `t` (0..=1) along the rail.
pub fn value_at(t: f32, range: &RangeInclusive<f32>, log: bool) -> f32 {
    let (min, max) = (*range.start(), *range.end());
    let t = t.clamp(0.0, 1.0);
    let value = if log {
        min * (max / min).powf(t)
    } else {
        min + t * (max - min)
    };
    value.clamp(min, max)
}

pub fn show(
    ui: &mut Ui,
    value: &mut f32,
    range: RangeInclusive<f32>,
    log: bool,
    palette: Palette,
) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(
        vec2(
            ui.spacing().slider_width,
            HEIGHT.max(ui.spacing().interact_size.y),
        ),
        Sense::click_and_drag(),
    );
    let travel = rect.shrink2(vec2(KNOB, 0.0)).x_range();
    if let Some(pointer) = response.interact_pointer_pos()
        && (response.dragged() || response.clicked() || response.is_pointer_button_down_on())
    {
        let t = (pointer.x - travel.min) / travel.span();
        let new = value_at(t, &range, log);
        if new != *value {
            *value = new;
            response.mark_changed();
        }
    }
    if response.has_focus() {
        let (left, right, shift) = ui.input(|i| {
            (
                i.num_presses(Key::ArrowLeft) + i.num_presses(Key::ArrowDown),
                i.num_presses(Key::ArrowRight) + i.num_presses(Key::ArrowUp),
                i.modifiers.shift,
            )
        });
        let steps = right as f32 - left as f32;
        if steps != 0.0 {
            let step = if shift { 0.001 } else { 0.01 };
            let new = value_at(position(*value, &range, log) + steps * step, &range, log);
            if new != *value {
                *value = new;
                response.mark_changed();
            }
        }
    }
    let shown = *value;
    response.widget_info(|| WidgetInfo::slider(true, shown as f64, ""));

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let x = travel.min + position(*value, &range, log) * travel.span();
        let y = rect.center().y;
        let rail = Rect::from_min_max(
            pos2(travel.min, y - RAIL / 2.0),
            pos2(travel.max, y + RAIL / 2.0),
        );
        painter.rect_filled(rail, RAIL / 2.0, palette.sunken);
        painter.rect_filled(
            Rect::from_min_max(rail.min, pos2(x, rail.max.y)),
            RAIL / 2.0,
            palette.ink,
        );
        let grow = if response.hovered() || response.dragged() {
            1.0
        } else {
            0.0
        };
        painter.circle(
            pos2(x, y),
            KNOB + grow,
            palette.ink,
            Stroke::new(2.0, palette.surface),
        );
        if response.has_focus() {
            painter.circle_stroke(pos2(x, y), KNOB + 3.5, Stroke::new(1.0, palette.ink));
        }
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_and_values_invert_on_linear_and_log_scales() {
        for (range, log) in [
            (0.0f32..=4.0, false),
            (415.0..=466.0, false),
            (0.25..=4.0, true),
        ] {
            for t in [0.0f32, 0.1, 0.5, 0.9, 1.0] {
                let v = value_at(t, &range, log);
                assert!(range.contains(&v));
                assert!((position(v, &range, log) - t).abs() < 1e-4, "{range:?} {t}");
            }
            assert_eq!(value_at(-1.0, &range, log), *range.start());
            assert_eq!(value_at(2.0, &range, log), *range.end());
        }
        // Log midpoint is the geometric mean.
        assert!((value_at(0.5, &(0.25..=4.0), true) - 1.0).abs() < 1e-5);
    }
}
