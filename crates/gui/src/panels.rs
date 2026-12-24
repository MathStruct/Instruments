//! Arrangements that several instruments' pages have in common.

use egui::{Ui, vec2};

use crate::meter::Channel;
use crate::{Frame, UiString, control_section, control_sections, eyebrow, switch_pill};

/// Two columns, or one on a narrow editor.
pub fn columns<T>(
    ui: &mut Ui,
    narrow: bool,
    state: &mut T,
    left: impl FnOnce(&mut Ui, &mut T),
    right: impl FnOnce(&mut Ui, &mut T),
) {
    if narrow {
        left(ui, state);
        right(ui, state);
        return;
    }
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        let width = (ui.available_width() - 24.0) / 2.0;
        let column = |ui: &mut Ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.x = 8.0;
        };
        ui.vertical(|ui| {
            column(ui);
            left(ui, state);
        });
        ui.vertical(|ui| {
            column(ui);
            right(ui, state);
        });
    });
}

/// The heading of a parameter group; `words` holds one for each.
pub fn heading(words: &[(&str, UiString)], group: &str) -> &'static str {
    words
        .iter()
        .find(|(name, _)| *name == group)
        .map_or("", |(_, word)| word.text())
}

/// The groups' controls below each other, each group under its heading.
pub fn sections(
    ui: &mut Ui,
    groups: &'static [&'static str],
    words: &[(&str, UiString)],
    frame: &Frame<'_>,
) {
    for (group, controls) in control_sections(frame.params.table(), groups) {
        let enabled = |index| frame.params.param_disabled_reason(index).is_none();
        control_section(
            frame.params,
            ui,
            group,
            heading(words, group),
            controls,
            frame.host,
            frame.palette,
            &enabled,
        );
    }
}

/// The switches `indices` as pills in lines, under a heading.
pub fn pills(ui: &mut Ui, heading: &str, indices: impl Iterator<Item = usize>, frame: &Frame<'_>) {
    ui.add_space(2.0);
    ui.label(eyebrow(heading, frame.palette));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        for index in indices {
            switch_pill(ui, frame.params, index, frame.host, frame.palette);
        }
    });
}

/// Both output meters beside each other.
pub fn meters(ui: &mut Ui, frame: &mut Frame<'_>) {
    let width = ((ui.available_width() - 12.0) / 2.0).clamp(80.0, 260.0);
    ui.horizontal(|ui| {
        let channels = [Channel::Left, Channel::Right];
        for (meter, channel) in frame.meters.iter_mut().zip(channels) {
            ui.allocate_ui_with_layout(
                vec2(width, 28.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| meter.show(ui, channel, frame.palette),
            );
        }
    });
}
