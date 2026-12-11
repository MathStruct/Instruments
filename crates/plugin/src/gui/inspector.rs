//! The Edit tab's inspector (T-047, T-068): *Instrument*, *Note*, and *String* scopes
//! (`Instrument → Note → String`), a note list beside the rows (or a selector above them when
//! narrow), a *Modified* filter, a label search box, resets, and drafts that commit on Enter and
//! restore on Escape.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use clack_plugin::prelude::HostSharedHandle;
use egui::{RichText, Ui, vec2};
use instruments_params::{ParamCell, ParamDesc, note_name};
use instruments_piano::dsp::{NoteEdits, NoteField, StringEdits, StringField};

use super::palette::Palette;
use super::size::WidthClass;
use super::{EditorApp, control_sections, eyebrow, pill, slider};
use instruments_piano::params::{
    NOTE_HELP, STRING_HELP, SharedParams, instrument_index, note_desc, string_desc,
};

/// The parameter groups of the Instrument scope (D3).
pub(super) const INSTRUMENT_GROUPS: [&str; 2] = ["Strings", "Voicing"];
/// Width of the note list (D7).
pub(super) const LIST_WIDTH: f32 = 168.0;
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
}

/// What the inspector uses of the editor in one frame.
pub(super) struct Frame<'a> {
    pub params: &'a SharedParams,
    pub selected_string: &'a AtomicU8,
    pub string_counts: Option<&'a [u8; instruments_piano::model_file::KEYS]>,
    pub host: &'a Mutex<Option<HostSharedHandle<'static>>>,
    pub state_dirty: &'a AtomicBool,
    pub palette: Palette,
    pub class: WidthClass,
    /// Height for the note list, so that it scrolls on its own.
    pub list_height: f32,
}

impl Default for Inspector {
    fn default() -> Self {
        Self {
            scope: match crate::testing::editor_scope() {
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
        }
    }
}

/// The note the rows edit: *C4 · MIDI 60*.
fn target_name(ui: &mut Ui, palette: Palette, note: u8) {
    ui.label(
        RichText::new(format!("{} · MIDI {note}", note_name(note)))
            .strong()
            .color(palette.ink),
    );
}

fn edit_count(count: u32) -> String {
    match count {
        0 => String::new(),
        1 => "1 edit".into(),
        n => format!("{n} edits"),
    }
}

/// `value` formatted with the field's unit.
fn format(cell_or_desc: &instruments_params::ParamDesc, value: f32) -> String {
    let mut text = String::new();
    cell_or_desc
        .format(f64::from(value), &mut text)
        .expect("formatting into a String");
    text
}

/// The instrument-scope parameters `modified_only` keeps: those away from their default.
fn is_modified(cell: &ParamCell) -> bool {
    cell.value() != cell.desc().default
}

impl Inspector {
    /// Draws the inspector; returns a note the user selected in it, if any.
    pub(super) fn show(&mut self, ui: &mut Ui, frame: &Frame, selected: u8) -> Option<u8> {
        let palette = frame.palette;
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(eyebrow("Inspector", palette));
            ui.add_space(4.0);
            for (scope, label) in [
                (Scope::Instrument, "Instrument"),
                (Scope::Note, "Note"),
                (Scope::String, "String"),
            ] {
                if pill(ui, label, self.scope == scope, palette).clicked() {
                    if self.scope != scope {
                        self.confirm_reset_all = false;
                        self.listed = None;
                    }
                    self.scope = scope;
                }
            }
            ui.add_space(8.0);
            if pill(ui, "Modified", self.modified_only, palette)
                .on_hover_text("Show only edited values (and, in Note and String, edited notes)")
                .clicked()
            {
                self.modified_only = !self.modified_only;
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Search...")
                    .desired_width(110.0),
            );
            if !self.search.is_empty() && ui.small_button("×").clicked() {
                self.search.clear();
            }
        });
        ui.add_space(4.0);
        match self.scope {
            Scope::Instrument => {
                self.instrument(ui, frame);
                None
            }
            Scope::String => self.string(ui, frame, selected),
            Scope::Note => self.note(ui, frame, selected),
        }
    }

    fn matches(&self, desc: &ParamDesc) -> bool {
        let term = self.search.to_lowercase();
        [desc.name, desc.group]
            .iter()
            .any(|text| text.to_lowercase().contains(&term))
    }

    fn instrument(&mut self, ui: &mut Ui, frame: &Frame) {
        let cells = frame.params.store.cells();
        let modified_only = self.modified_only;
        let mut shown = false;
        for (group, controls) in control_sections(cells, &INSTRUMENT_GROUPS) {
            let mut controls = controls
                .filter(|cell| self.matches(cell.desc()) && (!modified_only || is_modified(cell)))
                .peekable();
            if controls.peek().is_none() {
                continue;
            }
            shown = true;
            EditorApp::control_section(ui, group, controls, frame.host, frame.palette, &|_| true);
        }
        if !shown {
            ui.label(
                RichText::new(if self.search.is_empty() {
                    "No instrument value differs from its default."
                } else {
                    "No matching instrument controls."
                })
                .color(frame.palette.secondary),
            );
        }
    }

    fn note(&mut self, ui: &mut Ui, frame: &Frame, selected: u8) -> Option<u8> {
        let mut edits = frame.params.recompute.note_edits();
        let before = edits.clone();
        let counts = |n| before.count(n);
        let picked = self.with_note_list(ui, frame, selected, &counts, |inspector, ui| {
            inspector.target(
                ui,
                frame,
                &mut edits,
                selected,
                frame.class != WidthClass::Narrow,
            );
            inspector.rows(ui, frame, &mut edits, selected);
        });
        if edits != before {
            frame.params.recompute.set_note_edits(&edits);
            frame.changed();
        }
        picked
    }

    fn with_note_list(
        &mut self,
        ui: &mut Ui,
        frame: &Frame,
        selected: u8,
        count: &dyn Fn(u8) -> u32,
        controls: impl FnOnce(&mut Self, &mut Ui),
    ) -> Option<u8> {
        if frame.class == WidthClass::Narrow {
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
            ui.label(
                RichText::new(
                    "String edits require a physical model; this model uses fitted modal components.",
                )
                .color(frame.palette.secondary),
            );
            return None;
        };
        let note = note.clamp(LOWEST, HIGHEST);
        let n =
            counts[usize::from(note - LOWEST)].clamp(1, instruments_piano::dsp::MAX_STRINGS as u8);
        let mut string = frame.selected_string.load(Ordering::Relaxed).min(n - 1);
        let mut edits = frame.params.recompute.string_edits();
        let before = edits.clone();
        let parents = frame.params.recompute.note_edits();
        let picked = self.with_note_list(
            ui,
            frame,
            note,
            &|m| before.count_note(m),
            |inspector, ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(format!(
                        "{} · MIDI {note} · String {} of {n}",
                        note_name(note),
                        string + 1
                    ));
                    for s in 0..n {
                        let response = pill(ui, &(s + 1).to_string(), s == string, frame.palette);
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
                    if ui
                        .add_enabled(
                            edits.count(note, string) > 0,
                            egui::Button::new("Reset string").corner_radius(super::PILL),
                        )
                        .on_hover_text("Remove every edit of this string")
                        .clicked()
                    {
                        edits.clear_string(note, string);
                        inspector
                            .string_drafts
                            .retain(|&(m, s, _), _| (m, s) != (note, string));
                    }
                    if n > 1
                        && ui
                            .add_enabled(
                                edits.count_note(note) > 0,
                                egui::Button::new("Reset note's strings")
                                    .corner_radius(super::PILL),
                            )
                            .on_hover_text("Remove the string edits of every string on this note")
                            .clicked()
                    {
                        edits.clear_note(note);
                        inspector.string_drafts.retain(|&(m, _, _), _| m != note);
                    }
                    if inspector.confirm_reset_all {
                        ui.label("Reset all strings?");
                        if ui.button("Yes").clicked() {
                            edits = StringEdits::default();
                            inspector.string_drafts.clear();
                            inspector.confirm_reset_all = false;
                        }
                        if ui.button("No").clicked() {
                            inspector.confirm_reset_all = false;
                        }
                    } else if ui
                        .add_enabled(
                            !edits.is_empty(),
                            egui::Button::new("Reset all strings").corner_radius(super::PILL),
                        )
                        .on_hover_text("Remove the string edits of every note (asks first)")
                        .clicked()
                    {
                        inspector.confirm_reset_all = true;
                    }
                });
                let mut last_group = None;
                for field in StringField::ALL {
                    let desc = string_desc(field);
                    let mut value = edits.get(note, string, field);
                    if !inspector.matches(desc) || (inspector.modified_only && value.is_none()) {
                        continue;
                    }
                    if last_group != Some(desc.group) {
                        ui.label(eyebrow(desc.group, frame.palette));
                        last_group = Some(desc.group);
                    }
                    ui.push_id((note, "string_field", string, field as usize), |ui| {
                        field_controls(
                            ui,
                            frame.palette,
                            desc,
                            STRING_HELP[field as usize],
                            &mut inspector.string_drafts,
                            (note, string, field),
                            &mut value,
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
                            "This string has no edits."
                        } else {
                            "No matching fields."
                        })
                        .color(frame.palette.secondary),
                    );
                }
            },
        );
        if before != edits {
            frame.params.recompute.set_string_edits(&edits);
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
            if pill(ui, "«", false, frame.palette)
                .on_hover_text("Previous note")
                .clicked()
                && at > 0
            {
                picked = Some(notes[at - 1]);
            }
            target_name(ui, frame.palette, selected);
            if self.scope == Scope::String {
                ui.label(edit_count(count(selected)));
            }
            if pill(ui, "»", false, frame.palette)
                .on_hover_text("Next note")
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
    fn list(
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
        area.show_rows(ui, ROW_HEIGHT, notes.len(), |ui, range| {
            for &note in &notes[range] {
                let count = count(note);
                let edited = edit_count(count);
                let text = format!("{:<4}{:>4}  {:<8}", note_name(note), note, edited);
                let on = note == selected;
                let (fill, colour) = if on {
                    (palette.ink, palette.surface)
                } else {
                    (egui::Color32::TRANSPARENT, palette.ink)
                };
                let button =
                    egui::Button::new(RichText::new(text).monospace().size(12.0).color(colour))
                        .fill(fill)
                        .stroke(egui::Stroke::NONE)
                        .corner_radius(super::PILL);
                if ui
                    .add_sized(vec2(LIST_WIDTH - 12.0, ROW_HEIGHT), button)
                    .clicked()
                {
                    picked = Some(note);
                }
            }
        });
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
            let count = edits.count(selected);
            if ui
                .add_enabled(
                    count > 0,
                    egui::Button::new("Reset note").corner_radius(super::PILL),
                )
                .on_hover_text("Remove every edit of this note")
                .clicked()
            {
                edits.clear_note(selected);
                self.drafts.retain(|(note, _), _| *note != selected);
            }
            if self.confirm_reset_all {
                ui.label("Reset all notes?");
                if ui.button("Yes").clicked() {
                    *edits = NoteEdits::default();
                    self.drafts.clear();
                    self.confirm_reset_all = false;
                }
                if ui.button("No").clicked() {
                    self.confirm_reset_all = false;
                }
            } else if ui
                .add_enabled(
                    !edits.is_empty(),
                    egui::Button::new("Reset all notes").corner_radius(super::PILL),
                )
                .on_hover_text("Remove the edits of every note (asks first)")
                .clicked()
            {
                self.confirm_reset_all = true;
            }
        });
        ui.add_space(2.0);
    }

    fn rows(&mut self, ui: &mut Ui, frame: &Frame, edits: &mut NoteEdits, note: u8) {
        let mut shown = false;
        for field in NoteField::ALL {
            if !self.matches(note_desc(field))
                || (self.modified_only && edits.get(note, field).is_none())
            {
                continue;
            }
            shown = true;
            ui.push_id(("note_field", field as usize), |ui| {
                self.row(ui, frame, edits, note, field);
            });
        }
        if !shown {
            ui.label(
                RichText::new(if self.search.is_empty() {
                    "This note has no edits."
                } else {
                    "No matching fields."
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
        field_controls(
            ui,
            palette,
            desc,
            NOTE_HELP[field as usize],
            &mut self.drafts,
            key,
            &mut current,
        );
        match current {
            Some(v) => {
                edits.set(note, field, v);
            }
            None => edits.clear(note, field),
        }
        let (scope, source) = self.source(frame, edits, note, field);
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
        let scope = if overridden { "Note" } else { "Instrument" };
        let text = match instrument_index(field) {
            None => {
                let inherited = if field == NoteField::Tune {
                    "the tuning"
                } else {
                    "Gain"
                };
                if overridden {
                    format!("on top of {inherited}")
                } else {
                    format!("inherits {inherited}")
                }
            }
            Some(index) => {
                let cell = &frame.params.store.cells()[index];
                let instrument = cell.value();
                let effective = field.compose(instrument, edits.value(note, field));
                if overridden {
                    format!(
                        "effective {} with {} {}",
                        format(desc, effective),
                        cell.desc().name,
                        format(cell.desc(), instrument)
                    )
                } else {
                    format!(
                        "inherits {} from {}",
                        format(desc, effective),
                        cell.desc().name
                    )
                }
            }
        };
        (scope, text)
    }
}

fn field_controls<K: std::hash::Hash + Eq + Copy>(
    ui: &mut Ui,
    palette: Palette,
    desc: &ParamDesc,
    help: &str,
    drafts: &mut HashMap<K, Draft>,
    key: K,
    current: &mut Option<f32>,
) {
    let overridden = current.is_some();
    ui.horizontal(|ui| {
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
                    ui.label(desc.name)
                },
            )
            .inner
            .on_hover_text(help);
        let mut value = current.unwrap_or(desc.default);
        let rail = slider::show(
            ui,
            &mut value,
            desc.min..=desc.max,
            desc.scale == instruments_params::Scale::Log,
            palette,
        )
        .labelled_by(label.id);
        if rail.changed() {
            *current = Some(desc.clamp(value));
            drafts.remove(&key);
        }
        let mut text = drafts.get(&key).map_or_else(
            || format(desc, current.unwrap_or(desc.default)),
            |d| d.text.clone(),
        );
        let response = ui
            .add_sized(
                [VALUE_WIDTH, 18.0],
                egui::TextEdit::singleline(&mut text).id_salt("value"),
            )
            .labelled_by(label.id);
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
                match desc.parse(&draft.text) {
                    Some(parsed) => {
                        *current = Some(parsed as f32);
                        drafts.remove(&key);
                    }
                    None => draft.invalid = true,
                }
            }
        }
        if overridden
            && ui
                .add(egui::Button::new("Reset").corner_radius(super::PILL))
                .on_hover_text("Remove this edit; inherit again")
                .clicked()
        {
            *current = None;
            drafts.remove(&key);
        }
    });
    if drafts.get(&key).is_some_and(|d| d.invalid) {
        ui.horizontal(|ui| {
            ui.add_space(8.0 + ui.spacing().item_spacing.x);
            ui.label(
                RichText::new(format!(
                    "Not a number: type a value from {} to {}; Escape restores.",
                    format(desc, desc.min),
                    format(desc, desc.max)
                ))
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
        self.state_dirty.store(true, Ordering::Release);
        if let Some(host) = self.host.lock().unwrap().as_ref() {
            host.request_callback();
        }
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
            ("String", "on top of the fitted model".into())
        } else {
            ("Model", "model baseline".into())
        };
    };
    let parent = parents.get(note, parent_field);
    let scope = if value.is_some() {
        "String"
    } else if parent.is_some() {
        "Note"
    } else {
        "Instrument"
    };
    let desc = string_desc(field);
    let text = if let Some(index) = instrument_index(parent_field) {
        let inst = &frame.params.store.cells()[index];
        let base = parent_field.compose(inst.value(), parent.unwrap_or(parent_field.neutral()));
        let parent_name = format!("Note {}", note_desc(parent_field).name);
        let inst_name = inst.desc().name;
        match value {
            Some(v) => {
                let eff = format(desc, field.compose(base, v));
                let source = parent.map_or_else(String::new, |p| {
                    format!("{parent_name} {} and ", format(desc, p))
                });
                format!(
                    "effective {eff} with {source}{inst_name} {}",
                    format(inst.desc(), inst.value())
                )
            }
            None => format!(
                "inherits {} from {}",
                format(desc, base),
                if parent.is_some() {
                    &parent_name
                } else {
                    inst_name
                }
            ),
        }
    } else {
        match (value, parent) {
            (Some(v), Some(p)) => format!(
                "effective {:+.1} cents (Note Tune {p:+.1} cents, on top of the tuning)",
                field.compose(p, v)
            ),
            (Some(v), None) => format!("effective {v:+.1} cents on top of the tuning"),
            (None, Some(p)) => format!("inherits {p:+.1} cents from Note Tune"),
            (None, None) => "inherits the tuning".into(),
        }
    };
    (scope, text)
}
