use egui::{Color32, RichText, Ui};
use instruments_params::{ParamCell, Scale, Theme};

use crate::palette::{PILL, Palette};
use crate::slider;
use crate::texts::{format_value, param_short, parse_value, value_label};
use crate::{EditorHost, describe, describe_param, texts};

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
pub fn control_sections<'a>(
    cells: &'a [ParamCell],
    groups: &'static [&'static str],
) -> impl Iterator<Item = (&'static str, impl Iterator<Item = &'a ParamCell>)> {
    groups.iter().copied().filter_map(|group| {
        let mut controls = cells
            .iter()
            .filter(move |cell| cell.desc().group == group)
            .peekable();
        controls.peek()?;
        Some((group, controls))
    })
}

pub fn control_section<'a>(
    ui: &mut Ui,
    group: &'static str,
    heading: &str,
    controls: impl Iterator<Item = &'a ParamCell>,
    host: &dyn EditorHost,
    palette: Palette,
    enabled: &dyn Fn(&ParamCell) -> bool,
) {
    ui.push_id(group, |ui| {
        ui.add_space(2.0);
        ui.label(eyebrow(heading, palette));
        for param in controls {
            ui.push_id(param.desc().id, |ui| {
                ui.add_enabled_ui(enabled(param), |ui| control(ui, param, host, palette));
            });
        }
    });
}

pub fn control(ui: &mut Ui, param: &ParamCell, host: &dyn EditorHost, palette: Palette) {
    let desc = param.desc();
    let original = param.value();
    let mut value = original;
    let midi = host.midi();
    let mapping = midi.and_then(|midi| midi.mapping(desc.id));
    let detail = midi.and_then(|midi| crate::midi::detail(midi, desc.id, mapping));
    let learning = midi.is_some_and(|midi| midi.learning() == Some(desc.id));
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
    let row = ui.horizontal(|ui| {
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
        let label = describe_control(label);
        if !desc.labels.is_empty() {
            let mut selected = original as usize;
            let selected_text = value_label("param", desc, selected);
            let combo = egui::ComboBox::from_id_salt(desc.id)
                .width(165.0)
                .selected_text(selected_text);
            let combo = texts::show_combo(ui, combo, |ui| {
                for index in 0..desc.labels.len() {
                    let option = value_label("param", desc, index);
                    describe_param(
                        ui.selectable_value(&mut selected, index, option),
                        "param",
                        desc,
                    );
                }
            });
            highlight(ui, &combo.response);
            describe_control(combo.response.labelled_by(label.id));
            value = selected as f32;
            return false;
        }
        let range = desc.min..=desc.max;
        let rail = slider::show(
            ui,
            &mut value,
            range.clone(),
            desc.scale == Scale::Log,
            palette,
        )
        .labelled_by(label.id);
        highlight(ui, &rail);
        let rail = describe_control(rail);
        // The rail has drag sense. Check the pointer's double-click over this rail, leaving
        // the numeric field free for text entry.
        let reset = rail.contains_pointer()
            && ui.input(|input| {
                input
                    .pointer
                    .button_double_clicked(egui::PointerButton::Primary)
            });
        let field = ui
            .add_sized(
                [VALUE_WIDTH, 18.0],
                egui::DragValue::new(&mut value)
                    .range(range)
                    .speed((desc.max - desc.min) / ui.spacing().slider_width)
                    .fixed_decimals(desc.decimals)
                    .update_while_editing(false)
                    .custom_formatter(|value, _| format_value("param", desc, value))
                    .custom_parser(|text| parse_value("param", desc, text)),
            )
            .labelled_by(label.id);
        let field = describe_control(field);
        if reset {
            value = desc.default;
        }
        rail.is_pointer_button_down_on() || field.dragged()
    });
    if let Some(midi) = midi {
        crate::midi::menu(&row.response, desc, midi, mapping);
    }
    let dragging = row.inner;
    if value != original {
        param.set_from_gui(value);
    }
    let gesture_changed = param.set_gesture(dragging);
    if value != original || gesture_changed {
        host.request_flush();
    }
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
            .min_size(egui::vec2(52.0, 24.0)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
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

pub fn finish_gestures(cells: &[ParamCell], host: &dyn EditorHost) {
    let mut changed = false;
    for param in cells {
        changed |= param.set_gesture(false);
    }
    if changed {
        host.request_flush();
    }
}
