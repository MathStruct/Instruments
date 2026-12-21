//! The Edit tab's inspector (T-047, T-068): *Instrument*, *Note*, and *String* scopes
//! (`Instrument → Note → String`), a note list beside the rows (or a selector above them when
//! narrow), a *Modified* filter, a label search box, resets, and drafts that commit on Enter and
//! restore on Escape.

pub(super) mod physical;
use physical::Absolute;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::dsp::{NoteEdits, NoteField, StringEdits, StringField};
use egui::{RichText, Ui, vec2};
use instruments_params::{ParamDesc, note_name};

use super::{group_heading, texts};
use crate::params::{instrument_index, note_desc, string_desc};
use instruments_gui::palette::Palette;
use instruments_gui::size::WidthClass;
use instruments_gui::texts::{
    describe_param_detail, describe_scrollbars, format_value, param_short, parse_value,
};
use instruments_gui::{
    EditorHost, control_sections, control_with_detail, describe, describe_template, eyebrow, pill,
    slider,
};

/// The parameter groups of the Instrument scope (D3).
pub(super) const INSTRUMENT_GROUPS: [&str; 2] = ["Strings", "Voicing"];
/// Width of the note list (D7).
pub(super) const LIST_WIDTH: f32 = 168.0;
pub(super) const LIST_ROW_WIDTH: f32 = LIST_WIDTH - 12.0;
const ROW_HEIGHT: f32 = 18.0;
/// The value field: wide enough for `-1.50 dB/oct`.
const VALUE_WIDTH: f32 = 96.0;
/// The row label: wide enough for *Hammer contact*.
const LABEL_WIDTH: f32 = 112.0;
const LOWEST: u8 = 21;
const HIGHEST: u8 = 108;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scope {
    Instrument,
    Note,
    String,
}

/// Text typed into a row's field and not yet committed.
struct Draft {
    text: String,
    invalid: bool,
}

/// The inspector's state in an open editor; the edits themselves live in the worker's mailbox.
pub(super) struct Inspector {
    pub(super) scope: Scope,
    pub(super) modified_only: bool,
    confirm_reset_all: bool,
    search: String,
    string_drafts: HashMap<(u8, u8, StringField), Draft>,
    drafts: HashMap<(u8, NoteField), Draft>,
    /// The selection the note list last scrolled to.
    listed: Option<u8>,
    /// A text field had the focus at the end of the last frame the note popup was drawn.
    text_focused_before: bool,
}

/// What the inspector uses of the editor in one frame.
pub(super) struct Frame<'a> {
    pub physical: Option<&'a crate::dsp::readouts::PhysicalValues>,
    pub pulse_disabled_reason: Option<String>,
    pub params: &'a dyn instruments_gui::ParamAccess,
    pub backend: &'a dyn super::PianoBackend,
    pub selected_string: &'a AtomicU8,
    pub string_counts: Option<&'a [u8; crate::model_file::KEYS]>,
    pub host: &'a dyn EditorHost,
    pub palette: Palette,
    pub class: WidthClass,
    /// Height for the note list, so that it scrolls on its own.
    pub list_height: f32,
}

pub(super) enum PopupAction {
    Close,
    OpenInspector,
}

impl Inspector {
    pub(super) fn new(scope: u8) -> Self {
        Self {
            scope: match scope {
                0 => Scope::Instrument,
                2 => Scope::String,
                _ => Scope::Note,
            },
            search: String::new(),
            string_drafts: HashMap::new(),
            modified_only: false,
            confirm_reset_all: false,
            drafts: HashMap::new(),
            listed: None,
            text_focused_before: false,
        }
    }
}

/// The note the rows edit: *C4 · MIDI 60*.
fn target_name(ui: &mut Ui, palette: Palette, note: u8) {
    ui.label(
        RichText::new(
            texts::NOTE_HEADER.fill(&[("note", &note_name(note)), ("midi", &note.to_string())]),
        )
        .strong()
        .color(palette.ink),
    );
}

fn edit_count(count: u32) -> String {
    match count {
        0 => String::new(),
        1 => texts::EDITS_ONE.text().into(),
        n => texts::EDITS_MANY.fill(&[("count", &n.to_string())]),
    }
}

impl Inspector {
    /// Draws the inspector; returns a note the user selected in it, if any.
    pub(super) fn show(&mut self, ui: &mut Ui, frame: &Frame, selected: u8) -> Option<u8> {
        let palette = frame.palette;
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(eyebrow(texts::INSPECTOR.text(), palette));
            ui.add_space(4.0);
            for (scope, label) in [
                (Scope::Instrument, &texts::INSTRUMENT),
                (Scope::Note, &texts::NOTE),
                (Scope::String, &texts::STRING),
            ] {
                if describe(pill(ui, label.short(), self.scope == scope, palette), label).clicked()
                {
                    if self.scope != scope {
                        self.confirm_reset_all = false;
                        self.listed = None;
                    }
                    self.scope = scope;
                }
            }
            ui.add_space(8.0);
            if describe(
                pill(ui, texts::MODIFIED.short(), self.modified_only, palette),
                &texts::MODIFIED,
            )
            .clicked()
            {
                self.modified_only = !self.modified_only;
            }
            describe(
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text(texts::SEARCH.short())
                        .desired_width(110.0),
                ),
                &texts::SEARCH,
            );
            if !self.search.is_empty()
                && describe(
                    ui.small_button(texts::CLEAR_SEARCH.short()),
                    &texts::CLEAR_SEARCH,
                )
                .clicked()
            {
                self.search.clear();
            }
        });
        ui.add_space(4.0);
        match self.scope {
            Scope::Instrument => {
                self.instrument(ui, frame, selected);
                None
            }
            Scope::String => self.string(ui, frame, selected),
            Scope::Note => self.note(ui, frame, selected),
        }
    }

    fn matches(&self, namespace: &str, desc: &ParamDesc) -> bool {
        let term = self.search.to_lowercase();
        [
            param_short(namespace, desc),
            desc.name,
            desc.group,
            group_heading(desc.group),
        ]
        .iter()
        .any(|text| text.to_lowercase().contains(&term))
    }

    fn instrument(&mut self, ui: &mut Ui, frame: &Frame, note: u8) {
        let modified_only = self.modified_only;
        let mut shown = false;
        for (group, controls) in control_sections(frame.params.table(), &INSTRUMENT_GROUPS) {
            let mut controls = controls
                .filter(|&(index, desc)| {
                    self.matches("param", desc)
                        && (!modified_only || frame.params.value(index) != desc.default)
                })
                .peekable();
            if controls.peek().is_none() {
                continue;
            }
            shown = true;
            ui.push_id(group, |ui| {
                ui.add_space(2.0);
                ui.label(eyebrow(group_heading(group), frame.palette));
                for (index, desc) in controls {
                    ui.push_id(desc.id, |ui| {
                        control_with_detail(
                            ui,
                            frame.params,
                            index,
                            &|_| true,
                            frame.host,
                            frame.palette,
                            physical::hover(frame.string_counts.is_some(), index),
                        );
                        if let Some(result) = frame
                            .physical
                            .and_then(|values| physical::effect(values, index))
                        {
                            source_line(ui, frame.palette, &note_name(note), result);
                        }
                    });
                }
            });
        }
        if !shown {
            ui.label(
                RichText::new(if self.search.is_empty() {
                    texts::NO_INSTRUMENT_EDITS.text()
                } else {
                    texts::NO_INSTRUMENT_MATCHES.text()
                })
                .color(frame.palette.secondary),
            );
        }
        if let Some(values) = frame.physical {
            physical::show_instrument(ui, frame.palette, &values.instrument);
        }
    }

    fn note(&mut self, ui: &mut Ui, frame: &Frame, selected: u8) -> Option<u8> {
        let mut edits = frame.backend.note_edits();
        let before = edits.clone();
        let counts = |n| before.count(n);
        let picked = self.with_note_list(ui, frame, selected, &counts, |inspector, ui| {
            inspector.target(ui, frame, &mut edits, selected, !frame.class.is_narrow());
            inspector.rows(ui, frame, &mut edits, selected);
            if let Some(values) = frame.physical {
                physical::show_note(ui, frame.palette, &values.key);
            }
        });
        Self::commit_note_edits(frame, &before, &edits);
        picked
    }

    pub(super) fn note_popup(
        &mut self,
        ui: &Ui,
        frame: &Frame,
        note: u8,
        key: egui::Rect,
    ) -> Option<PopupAction> {
        let ctx = ui.ctx();
        let bounds = ctx.content_rect().shrink(8.0);
        let width = bounds.width().min(416.0);
        let anchor = key.center_top() - vec2(0.0, 4.0);
        let height = anchor.y - bounds.top();
        let mut edits = frame.backend.note_edits();
        let before = edits.clone();
        let area = egui::Area::new(egui::Id::unique("note_settings"))
            .order(egui::Order::Foreground)
            .sense(egui::Sense::hover())
            .pivot(egui::Align2::CENTER_BOTTOM)
            .fixed_pos(anchor)
            .constrain_to(bounds)
            .default_width(width)
            .fade_in(false)
            .show(ctx, |ui| {
                let panel = egui::Frame::popup(ui.style()).inner_margin(8);
                panel
                    .show(ui, |ui| {
                        ui.set_width(width - panel.total_margin().sum().x);
                        target_name(ui, frame.palette, note);
                        // Keep the actions visible in low windows; only the fields scroll.
                        let reserved = panel.total_margin().sum().y
                            + ui.spacing().interact_size.y * 2.0
                            + ui.spacing().item_spacing.y * 3.0;
                        let area = egui::ScrollArea::vertical()
                            .max_height((height - reserved).max(0.0))
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for field in NoteField::ALL
                                    .into_iter()
                                    .take_while(|field| !Absolute::is_physical(*field))
                                {
                                    self.row(ui, frame, &mut edits, note, field);
                                }
                            });
                        describe_scrollbars(ui, &area);
                        ui.horizontal(|ui| {
                            self.reset_note(ui, &mut edits, note);
                            let open = describe(
                                ui.button(texts::OPEN_INSPECTOR.short()),
                                &texts::OPEN_INSPECTOR,
                            )
                            .clicked();
                            let close =
                                describe(ui.button(texts::CLOSE_NOTE.short()), &texts::CLOSE_NOTE)
                                    .clicked();
                            if open {
                                Some(PopupAction::OpenInspector)
                            } else if close {
                                Some(PopupAction::Close)
                            } else {
                                None
                            }
                        })
                        .inner
                    })
                    .inner
            });
        Self::commit_note_edits(frame, &before, &edits);
        // An Escape that a text field took (to restore its draft) does not close the popup too;
        // egui drops the focus on Escape before this frame, so look at the last frame's.
        let escape =
            ctx.input(|input| input.key_pressed(egui::Key::Escape)) && !self.text_focused_before;
        self.text_focused_before = ctx.text_edit_focused();
        if escape {
            Some(PopupAction::Close)
        } else {
            area.inner
        }
    }

    fn commit_note_edits(frame: &Frame, before: &NoteEdits, edits: &NoteEdits) {
        if edits != before {
            frame.backend.set_note_edits(edits);
            frame.changed();
        }
    }

    fn with_note_list(
        &mut self,
        ui: &mut Ui,
        frame: &Frame,
        selected: u8,
        count: &dyn Fn(u8) -> u32,
        controls: impl FnOnce(&mut Self, &mut Ui),
    ) -> Option<u8> {
        if frame.class.is_narrow() {
            let picked = self.selector(ui, frame, count, selected);
            controls(self, ui);
            picked
        } else {
            ui.horizontal_top(|ui| {
                let picked = ui
                    .vertical(|ui| {
                        ui.set_width(LIST_WIDTH);
                        self.list(ui, frame, count, selected)
                    })
                    .inner;
                ui.add_space(12.0);
                ui.vertical(|ui| controls(self, ui));
                picked
            })
            .inner
        }
    }

    fn string(&mut self, ui: &mut Ui, frame: &Frame, note: u8) -> Option<u8> {
        let Some(counts) = frame.string_counts else {
            ui.label(RichText::new(texts::PHYSICAL_REQUIRED.text()).color(frame.palette.secondary));
            return None;
        };
        let note = note.clamp(LOWEST, HIGHEST);
        let n = counts[usize::from(note - LOWEST)].clamp(1, crate::dsp::MAX_STRINGS as u8);
        let mut string = frame.selected_string.load(Ordering::Relaxed).min(n - 1);
        let mut edits = frame.backend.string_edits();
        let before = edits.clone();
        let parents = frame.backend.note_edits();
        let picked = self.with_note_list(
            ui,
            frame,
            note,
            &|m| before.count_note(m),
            |inspector, ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(texts::STRING_HEADER.fill(&[
                        ("note", &note_name(note)),
                        ("midi", &note.to_string()),
                        ("string", &(string + 1).to_string()),
                        ("total", &n.to_string()),
                    ]));
                    for s in 0..n {
                        let number = (s + 1).to_string();
                        let response = describe_template(
                            pill(ui, &number, s == string, frame.palette),
                            &texts::STRING_PICK,
                            &number,
                        );
                        if edits.count(note, s) > 0 {
                            ui.painter().circle_filled(
                                response.rect.right_top() + vec2(-3.0, 3.0),
                                2.0,
                                frame.palette.ink,
                            );
                        }
                        if response.clicked() {
                            string = s;
                        }
                    }
                });
                frame.selected_string.store(string, Ordering::Relaxed);
                ui.horizontal_wrapped(|ui| {
                    if describe(
                        ui.add_enabled(
                            edits.count(note, string) > 0,
                            egui::Button::new(texts::RESET_STRING.short())
                                .corner_radius(instruments_gui::palette::PILL),
                        ),
                        &texts::RESET_STRING,
                    )
                    .clicked()
                    {
                        edits.clear_string(note, string);
                        inspector
                            .string_drafts
                            .retain(|&(m, s, _), _| (m, s) != (note, string));
                    }
                    if n > 1
                        && describe(
                            ui.add_enabled(
                                edits.count_note(note) > 0,
                                egui::Button::new(texts::RESET_NOTE_STRINGS.short())
                                    .corner_radius(instruments_gui::palette::PILL),
                            ),
                            &texts::RESET_NOTE_STRINGS,
                        )
                        .clicked()
                    {
                        edits.clear_note(note);
                        inspector.string_drafts.retain(|&(m, _, _), _| m != note);
                    }
                    if inspector.confirm_reset_all {
                        ui.label(texts::ASK_RESET_STRINGS.text());
                        if describe(
                            ui.button(texts::CONFIRM_STRINGS.short()),
                            &texts::CONFIRM_STRINGS,
                        )
                        .clicked()
                        {
                            edits = StringEdits::default();
                            inspector.string_drafts.clear();
                            inspector.confirm_reset_all = false;
                        }
                        if describe(ui.button(texts::CANCEL_RESET.short()), &texts::CANCEL_RESET)
                            .clicked()
                        {
                            inspector.confirm_reset_all = false;
                        }
                    } else if describe(
                        ui.add_enabled(
                            !edits.is_empty(),
                            egui::Button::new(texts::RESET_ALL_STRINGS.short())
                                .corner_radius(instruments_gui::palette::PILL),
                        ),
                        &texts::RESET_ALL_STRINGS,
                    )
                    .clicked()
                    {
                        inspector.confirm_reset_all = true;
                    }
                });
                let mut last_group = None;
                for field in StringField::ALL {
                    let desc = string_desc(field);
                    let mut value = edits.get(note, string, field);
                    if !inspector.matches("string", desc)
                        || (inspector.modified_only && value.is_none())
                    {
                        continue;
                    }
                    if last_group != Some(desc.group) {
                        ui.label(eyebrow(group_heading(desc.group), frame.palette));
                        last_group = Some(desc.group);
                    }
                    ui.push_id((note, "string_field", string, field as usize), |ui| {
                        field_controls(
                            ui,
                            frame.palette,
                            "string",
                            desc,
                            &mut inspector.string_drafts,
                            (note, string, field),
                            &mut value,
                            &ValueDisplay::Relative(None),
                        );
                        match value {
                            Some(v) => {
                                edits.set(note, string, field, v);
                            }
                            None => edits.clear(note, string, field),
                        }
                        let (scope, source) = string_source(frame, &parents, note, field, value);
                        source_line(ui, frame.palette, scope, source);
                        ui.add_space(2.0);
                    });
                }
                if last_group.is_none() {
                    ui.label(
                        RichText::new(if inspector.search.is_empty() {
                            texts::NO_STRING_EDITS.text()
                        } else {
                            texts::NO_FIELDS.text()
                        })
                        .color(frame.palette.secondary),
                    );
                }
                if let Some(values) = frame.physical
                    && let Some(values) = values
                        .key
                        .strings
                        .iter()
                        .find(|value| value.index == string)
                {
                    physical::show_string(ui, frame.palette, values);
                }
            },
        );
        if before != edits {
            frame.backend.set_string_edits(&edits);
            frame.changed();
        }
        picked
    }

    /// The narrow layout's selector: previous and next note around the target.
    fn selector(
        &mut self,
        ui: &mut Ui,
        frame: &Frame,
        count: &dyn Fn(u8) -> u32,
        selected: u8,
    ) -> Option<u8> {
        let notes = self.notes(count, selected);
        let at = notes.iter().position(|&n| n == selected).unwrap_or(0);
        let mut picked = None;
        ui.horizontal(|ui| {
            if describe(
                pill(ui, texts::PREVIOUS_NOTE.short(), false, frame.palette),
                &texts::PREVIOUS_NOTE,
            )
            .clicked()
                && at > 0
            {
                picked = Some(notes[at - 1]);
            }
            target_name(ui, frame.palette, selected);
            if self.scope == Scope::String {
                ui.label(edit_count(count(selected)));
            }
            if describe(
                pill(ui, texts::NEXT_NOTE.short(), false, frame.palette),
                &texts::NEXT_NOTE,
            )
            .clicked()
                && at + 1 < notes.len()
            {
                picked = Some(notes[at + 1]);
            }
        });
        picked
    }

    /// The notes the list offers: all 88, or the edited ones (and the selection) when filtered.
    fn notes(&self, count: &dyn Fn(u8) -> u32, selected: u8) -> Vec<u8> {
        (LOWEST..=HIGHEST)
            .filter(|&n| !self.modified_only || count(n) > 0 || n == selected)
            .collect()
    }

    /// The note list (D7): name, MIDI number and how many fields are edited, per row.
    pub(super) fn list(
        &mut self,
        ui: &mut Ui,
        frame: &Frame,
        count: &dyn Fn(u8) -> u32,
        selected: u8,
    ) -> Option<u8> {
        let palette = frame.palette;
        let notes = self.notes(count, selected);
        let spacing = ui.spacing().item_spacing.y;
        let height = frame.list_height.max(4.0 * (ROW_HEIGHT + spacing));
        let mut area = egui::ScrollArea::vertical()
            .id_salt("note_list")
            .max_height(height)
            .auto_shrink([false, true]);
        if self.listed != Some(selected) {
            self.listed = Some(selected);
            if let Some(index) = notes.iter().position(|&n| n == selected) {
                let row = ROW_HEIGHT + spacing;
                area = area.vertical_scroll_offset(
                    (index as f32 * row - height / 2.0 + row / 2.0).max(0.0),
                );
            }
        }
        let mut picked = None;
        let area = area.show_rows(ui, ROW_HEIGHT, notes.len(), |ui, range| {
            for &note in &notes[range] {
                let count = count(note);
                let edited = edit_count(count);
                let text = format!("{:<4}{:>4}  {edited}", note_name(note), note);
                let on = note == selected;
                let (fill, colour) = if on {
                    (palette.ink, palette.surface)
                } else {
                    (egui::Color32::TRANSPARENT, palette.ink)
                };
                let button =
                    egui::Button::new(RichText::new(text).monospace().size(12.0).color(colour))
                        .truncate()
                        .fill(fill)
                        .stroke(egui::Stroke::NONE)
                        .corner_radius(instruments_gui::palette::PILL);
                if describe_template(
                    ui.add_sized(vec2(LIST_ROW_WIDTH, ROW_HEIGHT), button),
                    &texts::NOTE_ROW,
                    &note_name(note),
                )
                .clicked()
                {
                    picked = Some(note);
                }
            }
        });
        describe_scrollbars(ui, &area);
        picked
    }

    /// The target line: which note the rows edit (unless the selector shows it), and the
    /// resets (D8).
    fn target(
        &mut self,
        ui: &mut Ui,
        frame: &Frame,
        edits: &mut NoteEdits,
        selected: u8,
        name: bool,
    ) {
        ui.horizontal(|ui| {
            if name {
                target_name(ui, frame.palette, selected);
                ui.add_space(8.0);
            }
            self.reset_note(ui, edits, selected);
            if self.confirm_reset_all {
                ui.label(texts::ASK_RESET_NOTES.text());
                if describe(
                    ui.button(texts::CONFIRM_NOTES.short()),
                    &texts::CONFIRM_NOTES,
                )
                .clicked()
                {
                    *edits = NoteEdits::default();
                    self.drafts.clear();
                    self.confirm_reset_all = false;
                }
                if describe(ui.button(texts::CANCEL_RESET.short()), &texts::CANCEL_RESET).clicked()
                {
                    self.confirm_reset_all = false;
                }
            } else if describe(
                ui.add_enabled(
                    !edits.is_empty(),
                    egui::Button::new(texts::RESET_ALL_NOTES.short())
                        .corner_radius(instruments_gui::palette::PILL),
                ),
                &texts::RESET_ALL_NOTES,
            )
            .clicked()
            {
                self.confirm_reset_all = true;
            }
        });
        ui.add_space(2.0);
    }

    fn reset_note(&mut self, ui: &mut Ui, edits: &mut NoteEdits, note: u8) {
        if describe(
            ui.add_enabled(
                edits.count(note) > 0,
                egui::Button::new(texts::RESET_NOTE.short())
                    .corner_radius(instruments_gui::palette::PILL),
            ),
            &texts::RESET_NOTE,
        )
        .clicked()
        {
            edits.clear_note(note);
            self.drafts
                .retain(|(edited_note, _), _| *edited_note != note);
        }
    }

    fn rows(&mut self, ui: &mut Ui, frame: &Frame, edits: &mut NoteEdits, note: u8) {
        let mut shown = false;
        for field in NoteField::ALL {
            if !self.matches("note", note_desc(field))
                || (self.modified_only && edits.get(note, field).is_none())
            {
                continue;
            }
            shown = true;
            self.row(ui, frame, edits, note, field);
        }
        if !shown {
            ui.label(
                RichText::new(if self.search.is_empty() {
                    texts::NO_NOTE_EDITS.text()
                } else {
                    texts::NO_FIELDS.text()
                })
                .color(frame.palette.secondary),
            );
        }
    }

    /// One field: mark, label, slider, value field, reset; below it the scope and the effective
    /// value with its source (D2), and a message while the typed text is not a number (D9).
    fn row(
        &mut self,
        ui: &mut Ui,
        frame: &Frame,
        edits: &mut NoteEdits,
        note: u8,
        field: NoteField,
    ) {
        let palette = frame.palette;
        let desc = note_desc(field);
        let key = (note, field);
        let mut current = edits.get(note, field);
        let pulse_reason = matches!(
            field,
            NoteField::Brightness
                | NoteField::Contact
                | NoteField::HammerMass
                | NoteField::FeltStiffness
                | NoteField::FeltExponent
        )
        .then(|| {
            frame
                .pulse_disabled_reason
                .as_deref()
                .map(instruments_gui::models::reason)
        })
        .flatten();
        let absolute = frame
            .physical
            .and_then(|values| Absolute::for_values(field, values));
        let display = if let Some(reason) = pulse_reason {
            self.drafts.remove(&key);
            ValueDisplay::Unavailable(std::borrow::Cow::Owned(reason))
        } else {
            match absolute {
                Some(absolute) => ValueDisplay::Absolute(absolute),
                None if Absolute::is_physical(field) => {
                    self.drafts.remove(&key);
                    let reason = if field == NoteField::HammerWidth
                        && frame
                            .physical
                            .is_some_and(|values| values.baseline.is_some())
                    {
                        std::borrow::Cow::Borrowed(texts::ZERO_MODEL_WIDTH.text())
                    } else if frame.string_counts.is_some() {
                        std::borrow::Cow::Owned(instruments_gui::models::reason(
                            "ui.gui.models_loading",
                        ))
                    } else {
                        std::borrow::Cow::Borrowed(texts::NEEDS_PHYSICAL.text())
                    };
                    ValueDisplay::Unavailable(reason)
                }
                None => ValueDisplay::Relative(
                    instrument_index(field)
                        .and_then(|index| physical::hover(frame.string_counts.is_some(), index)),
                ),
            }
        };
        ui.push_id(("note_field", key), |ui| {
            ui.add_enabled_ui(!matches!(display, ValueDisplay::Unavailable(_)), |ui| {
                field_controls(
                    ui,
                    palette,
                    "note",
                    desc,
                    &mut self.drafts,
                    key,
                    &mut current,
                    &display,
                );
            });
        });
        if matches!(display, ValueDisplay::Unavailable(_)) {
            return;
        }
        match current {
            Some(v) => {
                edits.set(note, field, v);
            }
            None => edits.clear(note, field),
        }
        let (scope, source) = if let Some(absolute) = absolute {
            let scope = if current.is_some() {
                texts::NOTE.short()
            } else if absolute.voiced_from_other_controls() {
                if absolute.power != 1.0
                    || edits.value(note, NoteField::Brightness) != NoteField::Brightness.neutral()
                    || edits.value(note, NoteField::Contact) != NoteField::Contact.neutral()
                {
                    texts::NOTE.short()
                } else {
                    texts::INSTRUMENT.short()
                }
            } else {
                texts::MODEL_SCOPE.text()
            };
            (scope, absolute.source(current.unwrap_or(desc.default)))
        } else {
            self.source(frame, edits, note, field)
        };
        source_line(ui, palette, scope, source);
        ui.add_space(2.0);
    }

    /// The row's scope tag and where its effective value comes from (D2).
    fn source(
        &self,
        frame: &Frame,
        edits: &NoteEdits,
        note: u8,
        field: NoteField,
    ) -> (&'static str, String) {
        let desc = note_desc(field);
        let overridden = edits.get(note, field).is_some();
        let scope = if overridden {
            texts::NOTE.short()
        } else {
            texts::INSTRUMENT.short()
        };
        let text = match instrument_index(field) {
            None if field == NoteField::Tune => {
                let template = if overridden {
                    texts::ON_TOP_OF_TUNING
                } else {
                    texts::INHERITS_TUNING
                };
                template.text().into()
            }
            None => {
                let template = if overridden {
                    texts::ON_TOP_OF_GAIN
                } else {
                    texts::INHERITS_GAIN
                };
                template.fill(&[(
                    "name",
                    param_short("param", &crate::params::DESCRIPTIONS[crate::params::GAIN]),
                )])
            }
            Some(index) => {
                let cell = &frame.params.table().entries()[index];
                let instrument = frame.params.value(index);
                let effective = format_value(
                    "note",
                    desc,
                    f64::from(field.compose(instrument, edits.value(note, field))),
                );
                let name = param_short("param", cell);
                if overridden {
                    texts::EFFECTIVE.fill(&[
                        ("effective", &effective),
                        ("name", name),
                        ("value", &format_value("param", cell, f64::from(instrument))),
                    ])
                } else {
                    texts::INHERITS.fill(&[("value", &effective), ("name", name)])
                }
            }
        };
        (scope, text)
    }
}

#[derive(Clone)]
enum ValueDisplay {
    Relative(Option<&'static str>),
    Absolute(Absolute),
    Unavailable(std::borrow::Cow<'static, str>),
}

#[allow(clippy::too_many_arguments)]
fn field_controls<K: std::hash::Hash + Eq + Copy>(
    ui: &mut Ui,
    palette: Palette,
    namespace: &str,
    desc: &ParamDesc,
    drafts: &mut HashMap<K, Draft>,
    key: K,
    current: &mut Option<f32>,
    display: &ValueDisplay,
) {
    let format = |value| match display {
        ValueDisplay::Absolute(absolute) => absolute.format(f64::from(value)),
        ValueDisplay::Relative(_) => format_value(namespace, desc, f64::from(value)),
        ValueDisplay::Unavailable(_) => "—".into(),
    };
    let describe_field = |response| {
        describe_param_detail(
            response,
            namespace,
            desc,
            match display {
                ValueDisplay::Unavailable(reason) => Some(reason.as_ref()),
                ValueDisplay::Relative(detail) => *detail,
                _ => None,
            },
        )
    };
    let overridden = current.is_some();
    let stacked = ui.available_width() < 380.;
    let draw_slider =
        |ui: &mut Ui, id, current: &mut Option<f32>, drafts: &mut HashMap<K, Draft>| {
            let mut value = current.unwrap_or(desc.default);
            let rail = slider::show(
                ui,
                &mut value,
                desc.min..=desc.max,
                desc.scale == instruments_params::Scale::Log,
                palette,
            )
            .labelled_by(id);
            let rail = describe_field(rail);
            if rail.changed() {
                *current = Some(desc.clamp(value));
                drafts.remove(&key);
            }
        };
    let label_id = ui
        .horizontal(|ui| {
            // the override mark: a dot before the label (geometry, not colour)
            let (mark, _) = ui.allocate_exact_size(vec2(8.0, 18.0), egui::Sense::hover());
            if overridden {
                ui.painter().circle_filled(mark.center(), 3.0, palette.ink);
            }
            let label = ui
                .allocate_ui_with_layout(
                    vec2(LABEL_WIDTH, 18.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(LABEL_WIDTH);
                        ui.label(param_short(namespace, desc))
                    },
                )
                .inner;
            let label = describe_field(label);
            if !stacked {
                draw_slider(ui, label.id, current, drafts);
            }
            let mut text = drafts.get(&key).map_or_else(
                || format(current.unwrap_or(desc.default)),
                |d| d.text.clone(),
            );
            let response = ui
                .add_sized(
                    [VALUE_WIDTH, 18.0],
                    egui::TextEdit::singleline(&mut text).id_salt("value"),
                )
                .labelled_by(label.id);
            let response = describe_field(response);
            if response.changed() {
                drafts.insert(
                    key,
                    Draft {
                        text,
                        invalid: false,
                    },
                );
            }
            if response.lost_focus() {
                if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                    drafts.remove(&key);
                } else if let Some(draft) = drafts.get_mut(&key) {
                    match match display {
                        ValueDisplay::Absolute(absolute) => absolute.parse(&draft.text),
                        ValueDisplay::Relative(_) => parse_value(namespace, desc, &draft.text),
                        ValueDisplay::Unavailable(_) => None,
                    } {
                        Some(parsed) => {
                            *current = Some(desc.clamp(parsed as f32));
                            drafts.remove(&key);
                        }
                        None => draft.invalid = true,
                    }
                }
            }
            if overridden
                && describe(
                    ui.add(
                        egui::Button::new(texts::RESET_FIELD.short())
                            .corner_radius(instruments_gui::palette::PILL),
                    ),
                    &texts::RESET_FIELD,
                )
                .clicked()
            {
                *current = None;
                drafts.remove(&key);
            }
            label.id
        })
        .inner;
    if stacked {
        ui.scope(|ui| {
            ui.spacing_mut().slider_width = ui.available_width();
            ui.spacing_mut().interact_size.y = 34.;
            draw_slider(ui, label_id, current, drafts);
        });
    }

    if drafts.get(&key).is_some_and(|d| d.invalid) {
        ui.horizontal(|ui| {
            ui.add_space(8.0 + ui.spacing().item_spacing.x);
            ui.label(
                RichText::new(
                    texts::INVALID_NUMBER
                        .fill(&[("min", &format(desc.min)), ("max", &format(desc.max))]),
                )
                .size(12.0)
                .color(palette.ink),
            );
        });
    }
}

fn source_line(ui: &mut Ui, palette: Palette, scope: &str, source: String) {
    ui.horizontal(|ui| {
        ui.add_space(8.0 + ui.spacing().item_spacing.x);
        ui.label(eyebrow(scope, palette));
        ui.label(RichText::new(source).size(12.0).color(palette.secondary));
    });
}

impl Frame<'_> {
    fn changed(&self) {
        self.host.mark_dirty();
    }
}

fn string_source(
    frame: &Frame,
    parents: &NoteEdits,
    note: u8,
    field: StringField,
    value: Option<f32>,
) -> (&'static str, String) {
    let Some(parent_field) = field.note_counterpart() else {
        return if value.is_some() {
            (texts::STRING.short(), texts::MODEL_OVERRIDE.text().into())
        } else {
            (
                texts::MODEL_SCOPE.text(),
                texts::MODEL_BASELINE.text().into(),
            )
        };
    };
    let parent = parents.get(note, parent_field);
    let scope = if value.is_some() {
        texts::STRING.short()
    } else if parent.is_some() {
        texts::NOTE.short()
    } else {
        texts::INSTRUMENT.short()
    };
    let desc = string_desc(field);
    let parent_desc = note_desc(parent_field);
    let parent_name = param_short("note", parent_desc);
    let string_value = |value| format_value("string", desc, f64::from(value));
    let note_value = |value| format_value("note", parent_desc, f64::from(value));
    let text = if let Some(index) = instrument_index(parent_field) {
        let inst = &frame.params.table().entries()[index];
        let base = parent_field.compose(
            frame.params.value(index),
            parent.unwrap_or(parent_field.neutral()),
        );
        let inst_name = param_short("param", inst);
        let inst_value = format_value("param", inst, f64::from(frame.params.value(index)));
        match (value, parent) {
            (Some(v), Some(p)) => texts::EFFECTIVE_WITH_NOTE.fill(&[
                ("effective", &string_value(field.compose(base, v))),
                ("note_name", parent_name),
                ("note_value", &note_value(p)),
                ("name", inst_name),
                ("value", &inst_value),
            ]),
            (Some(v), None) => texts::EFFECTIVE.fill(&[
                ("effective", &string_value(field.compose(base, v))),
                ("name", inst_name),
                ("value", &inst_value),
            ]),
            (None, Some(_)) => {
                texts::INHERITS_NOTE.fill(&[("value", &string_value(base)), ("name", parent_name)])
            }
            (None, None) => {
                texts::INHERITS.fill(&[("value", &string_value(base)), ("name", inst_name)])
            }
        }
    } else {
        // Detune adds a signed offset to the tuning, including any per-note offset.
        let signed = |value: f32, format: &dyn Fn(f32) -> String| {
            let text = format(value);
            if value.is_sign_negative() {
                text
            } else {
                format!("+{text}")
            }
        };
        match (value, parent) {
            (Some(v), Some(p)) => texts::EFFECTIVE_TUNING_WITH_NOTE.fill(&[
                ("effective", &signed(field.compose(p, v), &string_value)),
                ("name", parent_name),
                ("value", &signed(p, &note_value)),
            ]),
            (Some(v), None) => {
                texts::EFFECTIVE_TUNING.fill(&[("effective", &signed(v, &string_value))])
            }
            (None, Some(p)) => texts::INHERITS_NOTE
                .fill(&[("value", &signed(p, &note_value)), ("name", parent_name)]),
            (None, None) => texts::INHERITS_TUNING.text().into(),
        }
    };
    (scope, text)
}

#[cfg(test)]
mod physical_tests {
    use super::*;

    #[test]
    fn absolute_fields_convert_to_portable_edits() {
        for (field, base, input, stored, shown) in [
            (NoteField::HammerMass, 8.4, "9 g", 9.0 / 8.4, "9.0 g"),
            (NoteField::FeltExponent, 2.5, "3", 0.5, "3.00"),
            (
                NoteField::StrikePosition,
                0.122,
                "0.15",
                0.15 / 0.122,
                "0.150",
            ),
            (NoteField::HammerWidth, 0.01, "0.02", 2.0, "0.020"),
            (
                NoteField::FeltStiffness,
                2.0,
                "4 N/mm^p",
                2.0,
                "4.00 N/mm^p",
            ),
            (NoteField::FeltStiffness, 2.0, "4 N/mmᵖ", 2.0, "4.00 N/mm^p"),
            (
                NoteField::FeltStiffness,
                1480.0,
                "1480 N/mm^p",
                1.0,
                "1480 N/mm^p",
            ),
        ] {
            let value = Absolute {
                field,
                base,
                raw_base: base,
                power: 1.0,
            };
            let parsed = value.parse(input).unwrap();
            assert!((parsed - stored).abs() < 1e-6);
            assert_eq!(value.format(parsed), shown);
        }
        // Non-unit power (when FeltExponent is edited) round-trips through parse/format.
        let powered = Absolute {
            field: NoteField::FeltStiffness,
            base: 200.0,
            raw_base: 100.0,
            power: 4.5 / 3.5,
        };
        let target = 350.0;
        let stored = powered.parse(&format!("{target} N/mm^p")).unwrap();
        assert!((200.0 * stored.powf(powered.power) - target).abs() < 1e-9);
        assert_eq!(powered.format(stored), "350 N/mm^p");
    }
}
