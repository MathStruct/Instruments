use egui::{Color32, RichText, Ui};
use instruments_params::{ParamDesc, ParamTable, Scale, Theme};

use crate::palette::{PILL, Palette};
use crate::slider;
use crate::texts::{format_value, param_short, parse_value, value_label};
use crate::{EditorHost, ParamAccess, describe, describe_param, texts};

pub(crate) const SLIDER_WIDTH: f32 = 125.0;
const VALUE_WIDTH: f32 = 80.0;

pub fn configure(ctx: &egui::Context) {
    crate::i18n::install_fonts(ctx);
    ctx.set_visuals_of(egui::Theme::Light, Palette::LIGHT.visuals());
    ctx.set_visuals_of(egui::Theme::Dark, Palette::DARK.visuals());
    ctx.all_styles_mut(|style| {
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
        style.spacing.item_spacing = egui::vec2(8.0, 4.0);
        style.spacing.slider_width = SLIDER_WIDTH;
    });
}

/// The controls of `groups`, in that order, each group with its parameters in table order.
pub fn control_sections(
    table: ParamTable,
    groups: &'static [&'static str],
) -> impl Iterator<
    Item = (
        &'static str,
        impl Iterator<Item = (usize, &'static ParamDesc)>,
    ),
> {
    groups.iter().copied().filter_map(move |group| {
        let mut controls = table
            .entries()
            .iter()
            .enumerate()
            .filter(move |(_, desc)| desc.group == group)
            .peekable();
        controls.peek()?;
        Some((group, controls))
    })
}

#[allow(clippy::too_many_arguments)]
pub fn control_section(
    params: &dyn ParamAccess,
    ui: &mut Ui,
    group: &'static str,
    heading: &str,
    controls: impl Iterator<Item = (usize, &'static ParamDesc)>,
    host: &dyn EditorHost,
    palette: Palette,
    enabled: &dyn Fn(usize) -> bool,
) {
    ui.push_id(group, |ui| {
        ui.add_space(2.0);
        ui.label(eyebrow(heading, palette));
        for (index, desc) in controls {
            ui.push_id(desc.id, |ui| {
                control(ui, params, index, enabled, host, palette)
            });
        }
    });
}

pub fn control(
    ui: &mut Ui,
    params: &dyn ParamAccess,
    index: usize,
    enabled: &dyn Fn(usize) -> bool,
    host: &dyn EditorHost,
    palette: Palette,
) {
    control_with_detail(ui, params, index, enabled, host, palette, None);
}

pub fn control_with_detail(
    ui: &mut Ui,
    params: &dyn ParamAccess,
    index: usize,
    enabled: &dyn Fn(usize) -> bool,
    host: &dyn EditorHost,
    palette: Palette,
    model_detail: Option<&str>,
) {
    let reason = params
        .param_disabled_reason(index)
        .filter(|s| !s.trim().is_empty());
    ui.add_enabled_ui(enabled(index) && reason.is_none(), |ui| {
        let desc = &params.table().entries()[index];
        let original = params.value(index);
        let mut value = original;
        // An entry taken from a list counts even if it is the one shown: a pedal may have moved
        // what the parameter sets.
        let mut chosen = false;
        let midi = host.midi();
        let mapping = midi.and_then(|midi| midi.mapping(desc.id));
        let detail = midi.and_then(|midi| crate::midi::detail(midi, desc.id, mapping));
        let learning = midi.is_some_and(|midi| midi.learning() == Some(desc.id));
        let detail =
            reason
                .as_deref()
                .map(crate::models::reason)
                .or_else(|| match (detail, model_detail) {
                    (Some(midi), Some(model)) => Some(format!("{model}\n{midi}")),
                    (midi, model) => midi.or_else(|| model.map(str::to_owned)),
                });
        let describe_control =
            |response| texts::describe_param_detail(response, "param", desc, detail.as_deref());
        let highlight = |ui: &Ui, response: &egui::Response| {
            if learning {
                ui.painter().rect_stroke(
                    response.rect.expand(1.0),
                    4.0,
                    egui::Stroke::new(1.5, ui.visuals().selection.stroke.color),
                    egui::StrokeKind::Outside,
                );
            }
        };
        // Desktop Play uses two columns that can each be narrower than 380 points.
        let stacked = ui.available_width() < 380.0
            && crate::size::WidthClass::of(ui.ctx().content_rect().width()).is_narrow();
        let draw_field = |ui: &mut Ui, value: &mut f32, id| {
            let field = ui
                .add_sized(
                    [VALUE_WIDTH, 18.0],
                    egui::DragValue::new(value)
                        .range(desc.min..=desc.max)
                        .speed((desc.max - desc.min) / ui.spacing().slider_width)
                        .fixed_decimals(desc.decimals)
                        .update_while_editing(false)
                        .custom_formatter(|value, _| format_value("param", desc, value))
                        .custom_parser(|text| parse_value("param", desc, text)),
                )
                .labelled_by(id);
            describe_control(field)
        };
        let draw_label = |ui: &mut Ui| {
            let label = ui
                .allocate_ui_with_layout(
                    egui::vec2(106.0, 18.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(106.0);
                        ui.label(param_short("param", desc))
                    },
                )
                .inner;
            if mapping.is_some() {
                ui.painter().circle_filled(
                    label.rect.right_center() + egui::vec2(4.0, 0.0),
                    2.0,
                    palette.ink,
                );
            }
            describe_control(label)
        };
        // Stacked: label and number share the first line, the slider or list has the second to
        // itself. Two plain rows, since a wrapped row grows past the width it is given.
        let draw_row = |ui: &mut Ui| {
            let mut field = None;
            let label = if stacked && desc.labels.is_empty() {
                ui.horizontal(|ui| {
                    let label = draw_label(ui);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        field = Some(draw_field(ui, &mut value, label.id));
                    });
                    label
                })
                .inner
            } else {
                draw_label(ui)
            };
            if !desc.labels.is_empty() {
                let mut selected = original as usize;
                let selected_text = value_label("param", desc, selected);
                let combo = egui::ComboBox::from_id_salt(desc.id)
                    .width(if stacked { ui.available_width() } else { 165.0 })
                    .selected_text(selected_text);
                let combo = if stacked { combo.truncate() } else { combo };
                let combo = texts::show_combo(ui, combo, |ui| {
                    for index in 0..desc.labels.len() {
                        let option = value_label("param", desc, index);
                        let entry = ui.selectable_value(&mut selected, index, option);
                        chosen |= entry.clicked();
                        describe_param(entry, "param", desc);
                    }
                });
                highlight(ui, &combo.response);
                describe_control(combo.response.labelled_by(label.id));
                value = selected as f32;
                return false;
            }
            if stacked {
                ui.spacing_mut().slider_width = ui.available_width();
                ui.spacing_mut().interact_size.y = 34.;
            }
            let rail = slider::show(
                ui,
                &mut value,
                desc.min..=desc.max,
                desc.scale == Scale::Log,
                palette,
            )
            .labelled_by(label.id);
            highlight(ui, &rail);
            let rail = describe_control(rail);
            // The rail has drag sense. Check the pointer's double-click over this rail, leaving
            // the numeric field free for text entry.
            let reset = rail.enabled()
                && rail.contains_pointer()
                && ui.input(|input| {
                    input
                        .pointer
                        .button_double_clicked(egui::PointerButton::Primary)
                });
            let field = field.unwrap_or_else(|| draw_field(ui, &mut value, label.id));
            if reset {
                value = desc.default;
            }
            rail.is_pointer_button_down_on() || field.dragged()
        };
        let row = if stacked {
            ui.vertical(draw_row)
        } else {
            ui.horizontal(draw_row)
        };
        if let Some(midi) = midi {
            crate::midi::menu(&row.response, desc, midi, mapping);
        }
        let dragging = row.inner;
        let mut gesture_changed = dragging && params.set_gesture(index, true);
        if chosen || value != original {
            params.set(index, value);
        }
        if !dragging {
            gesture_changed = params.set_gesture(index, false);
        }
        if chosen || value != original || gesture_changed {
            host.request_flush();
        }
    });
}
/// A small uppercase label in the monospace face, spaced out, as the website's section labels.
pub fn eyebrow(text: &str, palette: Palette) -> RichText {
    RichText::new(text.to_uppercase())
        .monospace()
        .size(10.5)
        .extra_letter_spacing(1.2)
        .color(palette.secondary)
}

/// A pill button; selected pills are solid ink with inverse text, like the website's primary button.
pub fn pill(ui: &mut Ui, label: &str, selected: bool, palette: Palette) -> egui::Response {
    let (fill, text, stroke) = if selected {
        (palette.ink, palette.surface, palette.ink)
    } else {
        (Color32::TRANSPARENT, palette.ink, palette.strong)
    };
    ui.add(
        egui::Button::new(RichText::new(label).color(text))
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, stroke))
            .corner_radius(PILL)
            .min_size(egui::vec2(
                if ui.spacing().button_padding.x <= 2. {
                    36.
                } else {
                    52.
                },
                24.0,
            )),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// An on/off parameter as a pill, solid while on, with the MIDI menu of the other controls.
pub fn switch_pill(
    ui: &mut Ui,
    params: &dyn ParamAccess,
    index: usize,
    host: &dyn EditorHost,
    palette: Palette,
) -> egui::Response {
    let desc = &params.table().entries()[index];
    let on = params.value(index) >= 0.5;
    let midi = host.midi();
    let mapping = midi.and_then(|midi| midi.mapping(desc.id));
    let detail = midi.and_then(|midi| crate::midi::detail(midi, desc.id, mapping));
    let mut response = pill(ui, param_short("param", desc), on, palette);
    if response.clicked() {
        params.set(index, if on { 0.0 } else { 1.0 });
        host.request_flush();
        response.mark_changed();
    }
    if mapping.is_some() || midi.is_some_and(|midi| midi.learning() == Some(desc.id)) {
        ui.painter().rect_stroke(
            response.rect.expand(2.0),
            PILL,
            egui::Stroke::new(1.0, palette.secondary),
            egui::StrokeKind::Outside,
        );
    }
    if let Some(midi) = midi {
        crate::midi::menu(&response, desc, midi, mapping);
    }
    texts::describe_param_detail(response, "param", desc, detail.as_deref())
}

/// The website's theme switch: a round button with a sun (light) or a moon (dark).
pub fn theme_toggle(ui: &mut Ui, shown: Theme, palette: Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, texts::THEME.short()));
    let response = describe(response, &texts::THEME);
    let painter = ui.painter_at(rect.expand(2.0));
    let border = if response.hovered() || response.has_focus() {
        palette.ink
    } else {
        palette.strong
    };
    painter.circle_stroke(rect.center(), 12.5, egui::Stroke::new(1.0, border));
    // The icons are the website's 24-unit SVGs drawn at 15 points.
    let unit = 15.0 / 24.0;
    let at = |x: f32, y: f32| rect.center() + egui::vec2((x - 12.0) * unit, (y - 12.0) * unit);
    let stroke = egui::Stroke::new(1.25, palette.ink);
    if shown == Theme::Dark {
        // Moon: "M20 14.5 A8 8 0 0 1 9.5 4 A8 8 0 1 0 20 14.5 Z".
        let mut points = arc_points([12.64, 11.36], 8.0, [9.5, 4.0], [20.0, 14.5], true);
        points.extend(arc_points(
            [16.86, 7.14],
            8.0,
            [20.0, 14.5],
            [9.5, 4.0],
            false,
        ));
        let points = points.into_iter().map(|[x, y]| at(x, y)).collect();
        painter.add(egui::Shape::closed_line(points, stroke));
    } else {
        painter.circle_stroke(at(12.0, 12.0), 4.2 * unit, stroke);
        for (x0, y0, x1, y1) in [
            (12.0, 2.5, 12.0, 4.5),
            (12.0, 19.5, 12.0, 21.5),
            (2.5, 12.0, 4.5, 12.0),
            (19.5, 12.0, 21.5, 12.0),
            (5.3, 5.3, 6.7, 6.7),
            (17.3, 17.3, 18.7, 18.7),
            (5.3, 18.7, 6.7, 17.3),
            (17.3, 6.7, 18.7, 5.3),
        ] {
            painter.line_segment([at(x0, y0), at(x1, y1)], stroke);
        }
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Points on the circle around `centre` from `from` to `to`, the long way round if `long`.
fn arc_points(
    centre: [f32; 2],
    radius: f32,
    from: [f32; 2],
    to: [f32; 2],
    long: bool,
) -> Vec<[f32; 2]> {
    use std::f32::consts::TAU;
    let angle = |[x, y]: [f32; 2]| (y - centre[1]).atan2(x - centre[0]);
    let (a0, a1) = (angle(from), angle(to));
    let mut sweep = (a1 - a0).rem_euclid(TAU); // counter-clockwise in screen terms: +y down
    if (sweep > TAU / 2.0) != long {
        sweep -= TAU;
    }
    (0..=24)
        .map(|i| {
            let a = a0 + sweep * i as f32 / 24.0;
            [centre[0] + radius * a.cos(), centre[1] + radius * a.sin()]
        })
        .collect()
}

pub fn finish_gestures(params: &dyn ParamAccess, host: &dyn EditorHost) {
    if params.finish_gestures() {
        host.request_flush();
    }
}
