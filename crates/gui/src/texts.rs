//! English text shared by the instrument editors.

use crate::i18n::lookup_field;

use egui::{Response, Tooltip};
use instruments_params::ParamDesc;

#[derive(Clone, Copy, Debug)]
pub struct UiText {
    pub namespace: &'static str,
    pub key: &'static str,
    pub short: &'static str,
    pub description: &'static str,
}

impl UiText {
    pub fn short(&self) -> &'static str {
        lookup_field(self.namespace, self.key, "short", self.short)
    }

    pub fn description(&self) -> &'static str {
        lookup_field(self.namespace, self.key, "description", self.description)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct UiString {
    pub namespace: &'static str,
    pub key: &'static str,
    pub english: &'static str,
}

impl UiString {
    pub fn text(&self) -> &'static str {
        crate::i18n::lookup_key(self.namespace, self.key, self.english)
    }

    pub fn fill(&self, fields: &[(&str, &str)]) -> String {
        fill_template(self.text(), fields)
    }
}

/// Declare standalone strings and their catalogue entries.
#[macro_export]
macro_rules! ui_strings {
    ($namespace:literal; $($entry:ident, $key:literal, $english:literal;)*) => {
        $(
            pub const $entry: $crate::UiString = $crate::UiString {
                namespace: concat!("ui.", $namespace),
                key: $key,
                english: $english,
            };
        )*

        pub const STRINGS: &[$crate::UiString] = &[$($entry),*];

        pub fn text_pairs() -> impl Iterator<Item = (String, &'static str)> {
            STRINGS.iter().map(|text| (format!("{}.{}", text.namespace, text.key), text.english))
        }
    };
}

const UNITS: [(&str, &str); 6] = [
    ("unit.percent", "%"),
    ("unit.hz", "Hz"),
    ("unit.cents", "cents"),
    ("unit.db", "dB"),
    ("unit.db_per_oct", "dB/oct"),
    ("unit.times", "×"),
];

pub fn unit_key(unit: &str) -> Option<&'static str> {
    let unit = if unit == "x" { "×" } else { unit };
    UNITS
        .iter()
        .find(|(_, english)| *english == unit)
        .map(|(key, _)| *key)
}

fn translated_unit(unit: &'static str) -> &'static str {
    unit_key(unit).map_or(unit, |key| {
        crate::i18n::lookup(crate::i18n::current_language(), key, unit)
    })
}

pub fn value_label(namespace: &str, desc: &ParamDesc, index: usize) -> &'static str {
    lookup_field(
        namespace,
        desc.key,
        &format!("value.{index}"),
        desc.labels[index],
    )
}

/// Width budget for the text in a parameter combo box.
pub const VALUE_LABEL_WIDTH: f32 = 150.0;

pub fn format_value(namespace: &str, desc: &ParamDesc, value: f64) -> String {
    if !desc.labels.is_empty() {
        return value_label(namespace, desc, desc.clamp(value as f32) as usize).to_owned();
    }
    let mut text = String::new();
    desc.format(value, &mut text)
        .expect("formatting into a String");
    text.truncate(text.len() - desc.unit.len());
    text.push_str(translated_unit(desc.unit));
    text
}

pub fn parse_value(namespace: &str, desc: &ParamDesc, text: &str) -> Option<f64> {
    desc.parse(text).or_else(|| {
        let text = text.trim();
        if desc.labels.is_empty() {
            desc.parse(text.strip_suffix(translated_unit(desc.unit))?)
        } else {
            (0..desc.labels.len())
                .position(|index| value_label(namespace, desc, index) == text)
                .map(|index| index as f64)
        }
    })
}

/// Look up the editor label using the same namespace as ParamDesc::text_pairs.
pub fn param_short(namespace: &str, desc: &ParamDesc) -> &'static str {
    lookup_field(namespace, desc.key, "short", desc.short)
}

/// Declare a crate's controls and its English catalogue from the same entries.
#[macro_export]
macro_rules! ui_texts {
    ($namespace:literal; $($entry:ident, $key:literal, $short:literal, $description:literal;)*) => {
        $(
            pub const $entry: $crate::UiText = $crate::UiText {
                namespace: concat!("ui.", $namespace),
                key: $key,
                short: $short,
                description: $description,
            };
        )*

        pub const TEXTS: &[$crate::UiText] = &[$($entry),*];

        pub fn text_pairs() -> impl Iterator<Item = (String, &'static str)> {
            TEXTS.iter().flat_map(|text| [
                (format!(concat!("ui.", $namespace, ".{}.short"), text.key), text.short),
                (format!(concat!("ui.", $namespace, ".{}.description"), text.key), text.description),
            ])
        }
    };
}

pub fn text_pairs() -> impl Iterator<Item = (String, &'static str)> {
    controls::text_pairs()
        .chain(crate::midi::text_pairs())
        .chain(crate::models::text_pairs())
        .chain(crate::tunings::text_pairs())
        .chain(UNITS.into_iter().map(|(key, text)| (key.to_owned(), text)))
}

pub use controls::*;

mod controls {
    ui_texts! { "gui";
        HORIZONTAL_SCROLL, "horizontal_scroll", "Scroll sideways", "Drag the scrollbar to see content to the left or right.";
        VERTICAL_SCROLL, "vertical_scroll", "Scroll vertically", "Drag the scrollbar to see content above or below.";
        THEME, "theme", "Theme", "Switches the editor between the light and dark themes.";
        LEFT_METER, "left_meter", "L", "Shows the left output peak and held peak from -60 to +6 dB.";
        RIGHT_METER, "right_meter", "R", "Shows the right output peak and held peak from -60 to +6 dB.";
        LEFT_CLIP, "left_clip", "CLIP", "Clears the left channel's clipping indicator, which lights when the peak exceeds 0 dB.";
        RIGHT_CLIP, "right_clip", "CLIP", "Clears the right channel's clipping indicator, which lights when the peak exceeds 0 dB.";
    }
}

/// Attach a control's description to its response.
pub fn describe(response: Response, text: &UiText) -> Response {
    describe_text(response, text.description())
}

/// Attach a parameter or inspector field's description.
pub fn describe_param(response: Response, namespace: &str, desc: &ParamDesc) -> Response {
    describe_param_detail(response, namespace, desc, None)
}

pub fn describe_param_detail(
    response: Response,
    namespace: &str,
    desc: &ParamDesc,
    detail: Option<&str>,
) -> Response {
    let description = lookup_field(namespace, desc.key, "description", desc.description);
    if let Some(detail) = detail {
        describe_text(response, format!("{description}\n\n{detail}"))
    } else {
        describe_text(response, description)
    }
}

/// Substitute the data in a complete catalogue template. Inserted values are used verbatim.
pub fn describe_template(response: Response, text: &UiText, name: &str) -> Response {
    describe_template_fields(response, text, &[("name", name)])
}

/// Substitute named fields without interpreting braces in the inserted values.
pub fn describe_template_fields(
    response: Response,
    text: &UiText,
    fields: &[(&str, &str)],
) -> Response {
    describe_text(response, fill_template(text.description(), fields))
}

fn fill_template(mut rest: &str, fields: &[(&str, &str)]) -> String {
    let mut formatted = String::new();
    while let Some((before, placeholder)) = rest.split_once('{') {
        let Some((key, after)) = placeholder.split_once('}') else {
            break;
        };
        formatted.push_str(before);
        if let Some((_, value)) = fields.iter().find(|(name, _)| *name == key) {
            formatted.push_str(value);
        }
        rest = after;
    }
    formatted.push_str(rest);
    formatted
}

pub(crate) fn describe_text(response: Response, description: impl AsRef<str>) -> Response {
    if response.ctx.has_accesskit_node(response.id) {
        response.ctx.accesskit_node_builder(response.id, |node| {
            node.set_description(description.as_ref());
        });
    }
    let tooltip = if response.has_focus()
        && response.interact_rect.is_positive()
        && keyboard_navigating(&response.ctx)
    {
        Tooltip::for_widget(&response)
    } else if response.enabled() {
        Tooltip::for_enabled(&response)
    } else {
        Tooltip::for_disabled(&response)
    };
    tooltip.show(|ui| {
        ui.set_max_width(ui.spacing().tooltip_width);
        ui.label(description.as_ref());
    });
    response
}

/// Whether the last focus move came from the keyboard (Tab; arrows also move a text cursor)
/// rather than a pointer press. Only then does a focused control show its description: a field clicked into
/// keeps focus while typing, and a stuck tooltip would hide hover tooltips in its layer.
fn keyboard_navigating(ctx: &egui::Context) -> bool {
    let (pointer, key) = ctx.input(|input| {
        let key = input.events.iter().any(|event| {
            matches!(
                event,
                egui::Event::Key {
                    key: egui::Key::Tab,
                    pressed: true,
                    ..
                }
            )
        });
        (input.pointer.any_pressed(), key)
    });
    let id = egui::Id::unique("instruments_gui::keyboard_navigating");
    ctx.data_mut(|data| {
        let state = data.get_temp_mut_or(id, false);
        if pointer {
            *state = false;
        } else if key {
            *state = true;
        }
        *state
    })
}

/// Add descriptions to the scrollbars egui created inside a ScrollArea.
pub fn describe_scrollbars<R>(ui: &egui::Ui, area: &egui::scroll_area::ScrollAreaOutput<R>) {
    describe_scrollbar(ui, area.id, 0, &HORIZONTAL_SCROLL);
    describe_scrollbar(ui, area.id, 1, &VERTICAL_SCROLL);
}

/// Show an egui combo box and describe the scrollbar of its popup when present.
pub fn show_combo<R>(
    ui: &mut egui::Ui,
    combo: egui::ComboBox<'_>,
    menu: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    let mut popup_scroll_area = None;
    let shown = combo.show_ui(ui, |ui| {
        // ComboBox uses a ScrollArea with the default salt for its menu.
        popup_scroll_area = ui
            .stack()
            .iter()
            .find(|stack| stack.kind() == Some(egui::UiKind::ScrollArea))
            .and_then(|stack| stack.parent.as_ref())
            .map(|parent| parent.scope_id.with(egui::IdSalt::new("scroll_area")));
        menu(ui)
    });
    if let Some(id) = popup_scroll_area {
        describe_scrollbar(ui, id, 1, &VERTICAL_SCROLL);
    }
    shown
}

fn describe_scrollbar(ui: &egui::Ui, id: egui::Id, axis: usize, text: &UiText) {
    // In egui 0.37 the scroll area registers each scrollbar as its id salted by the axis.
    if let Some(response) = ui.ctx().read_response(id.with(axis))
        && response.interact_rect.is_positive()
    {
        describe(response, text);
    }
}
