//! The organ's panels: drawstops and couplers in Play, voicing in Edit, three keyboards below.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

use egui::{Pos2, Rect, Sense, Stroke, StrokeKind, Ui, vec2};
use instruments_gui::texts::describe_scrollbars;
use instruments_gui::{
    EditorHost, Frame, InstrumentEditor, control_section, control_sections, describe, eyebrow,
    meter::{Channel, Meter},
    palette::Palette,
    size::WidthClass,
    switch_pill,
    tunings::{MtsStatus, TuningBackend, TuningsPanel},
};
use instruments_instrument::{editor_notes::EditorNotes, tunings::ScalaView};
use instruments_params::TuningFiles;

use crate::PipeOrganEngine;
use crate::keys::{Division, FIRST_MIDI};
use crate::params::{COUPLERS, FIRST_COUPLER, FIRST_STOP, MTS, STOPS};
use crate::tuning::Tuning;

mod texts {
    instruments_gui::ui_texts! { "pipe_organ";
        KEYBOARDS, "keyboards", "Keyboards", "Press and glide over the keys to play notes. From top to bottom: Swell, Great and Pedal. MIDI channel 1 plays the Great, 2 the Swell and 3 the Pedal.";
    }
}

mod words {
    instruments_gui::ui_strings! { "pipe_organ";
        GREAT, "great", "Great";
        SWELL, "swell", "Swell";
        PEDAL, "pedal", "Pedal";
        COUPLERS, "couplers", "Couplers";
        EXPRESSION, "expression", "Expression";
        OUTPUT, "output", "Output";
        WIND, "wind", "Wind";
        PIPES, "pipes", "Pipes";
        TUNING, "tuning", "Tuning";
        ROOM, "room", "Room";
        PIPES_SOUNDING, "pipes_sounding", "{count} pipes sounding";
    }
}

const PLAY_GROUPS: [&str; 2] = ["Expression", "Output"];
const EDIT_LEFT: [&str; 2] = ["Wind", "Pipes"];
const EDIT_RIGHT: [&str; 2] = ["Tuning", "Room"];
/// From top to bottom, as on the console.
const KEYBOARDS: [Division; 3] = [Division::Swell, Division::Great, Division::Pedal];
const KEY_HEIGHT: f32 = 32.0;
const KEYBOARD_GAP: f32 = 6.0;
const LABEL_WIDTH: f32 = 76.0;
/// White keys of a manual, C2 to G6. The pedal's keys are as wide.
const WHITE_KEYS: f32 = 33.0;
/// The editor's strikes, as normalised MIDI velocity: the organ's touch only shapes the attack.
const VELOCITY: u8 = 90;

/// Every text of the organ's editor and parameters, for the catalogue.
pub fn text_pairs() -> impl Iterator<Item = (String, &'static str)> {
    crate::params::text_pairs()
        .chain(texts::text_pairs())
        .chain(words::text_pairs())
}

fn heading(group: &str) -> &'static str {
    match group {
        "Great" => words::GREAT,
        "Swell" => words::SWELL,
        "Pedal" => words::PEDAL,
        "Expression" => words::EXPRESSION,
        "Output" => words::OUTPUT,
        "Wind" => words::WIND,
        "Pipes" => words::PIPES,
        "Tuning" => words::TUNING,
        _ => words::ROOM,
    }
    .text()
}

/// What the audio thread shows the editor.
#[derive(Default)]
pub struct EditorState {
    held: [AtomicU64; 3],
    pipes: AtomicU32,
}

impl EditorState {
    /// Called on the audio thread once per block.
    pub fn publish(&self, engine: &PipeOrganEngine) {
        for division in Division::ALL {
            self.held[division as usize].store(engine.held_keys(division), Relaxed);
        }
        self.pipes.store(engine.sounding_pipes() as u32, Relaxed);
    }

    /// The same from a remote's telemetry: the held keys of each [`Division`].
    pub fn publish_remote(&self, held: [u64; 3], pipes: u32) {
        for (stored, held) in self.held.iter().zip(held) {
            stored.store(held, Relaxed);
        }
        self.pipes.store(pipes, Relaxed);
    }
}

impl TuningBackend for Tuning {
    fn mts_status(&self) -> MtsStatus {
        self.master_name()
            .map_or_else(MtsStatus::default, |scale_name| MtsStatus {
                has_master: true,
                scale_name,
            })
    }
    fn scala_view(&self) -> ScalaView {
        self.view()
    }
    fn install_scala(&self, files: Option<TuningFiles>) -> Result<(), String> {
        self.install(files)
    }
}

pub struct PipeOrganEditor {
    /// The tuning files, where the organ is at hand; a remote has none.
    tuning: Option<(Arc<Tuning>, TuningsPanel)>,
    title: String,
    details: String,
    state: Arc<EditorState>,
    notes: Arc<EditorNotes>,
    host: Arc<dyn EditorHost>,
    held: [u64; 3],
    pipes: u32,
    /// The key code the pointer holds.
    playing: Option<u8>,
}

fn is_black(key: usize) -> bool {
    matches!((usize::from(FIRST_MIDI) + key) % 12, 1 | 3 | 6 | 8 | 10)
}

/// The rectangle of a 0-based `key` on a keyboard whose left top corner is `origin`.
fn key_rect(origin: Pos2, white: f32, key: usize) -> Rect {
    let before = (0..key).filter(|&k| !is_black(k)).count() as f32;
    let (x, width, height) = if is_black(key) {
        (before - 0.31, 0.62, 0.6)
    } else {
        (before, 1.0, 1.0)
    };
    Rect::from_min_size(
        origin + vec2(x * white, 0.0),
        vec2(width * white, height * KEY_HEIGHT),
    )
}

fn key_at(origin: Pos2, white: f32, division: Division, pos: Pos2) -> Option<usize> {
    let hit = |black: bool| {
        (0..division.keys())
            .find(|&k| is_black(k) == black && key_rect(origin, white, k).contains(pos))
    };
    hit(true).or_else(|| hit(false))
}

impl PipeOrganEditor {
    pub fn new(
        organ: &crate::PipeOrgan,
        state: Arc<EditorState>,
        notes: Arc<EditorNotes>,
        host: Arc<dyn EditorHost>,
    ) -> Self {
        let manifest = &organ.model().manifest;
        let mut editor = Self::with_model(
            format!("Pipe Organ · {} {}", manifest.name, manifest.model_version),
            crate::model::attribution(organ.model()),
            state,
            notes,
            host,
        );
        let panel = TuningsPanel::scan(instruments_instrument::tunings::directory());
        editor.tuning = Some((Arc::clone(organ.tuning()), panel));
        editor
    }

    /// The editor without an instrument at hand, for the remote.
    pub fn with_model(
        title: String,
        details: String,
        state: Arc<EditorState>,
        notes: Arc<EditorNotes>,
        host: Arc<dyn EditorHost>,
    ) -> Self {
        Self {
            tuning: None,
            title,
            details,
            state,
            notes,
            host,
            held: [0; 3],
            pipes: 0,
            playing: None,
        }
    }

    pub fn update_model(&mut self, title: String, details: String) {
        self.title = title;
        self.details = details;
    }

    fn play_key(&mut self, code: Option<u8>) {
        if self.playing == code {
            return;
        }
        if let Some(old) = std::mem::replace(&mut self.playing, code) {
            self.notes.release(old);
        }
        if let Some(new) = code {
            self.notes.press(new, VELOCITY);
        }
        self.host.request_process();
    }

    fn stops(ui: &mut Ui, division: Division, frame: &Frame<'_>) {
        ui.add_space(2.0);
        ui.label(eyebrow(heading(division.name()), frame.palette));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            for (i, _) in STOPS
                .iter()
                .enumerate()
                .filter(|(_, s)| s.division == division)
            {
                switch_pill(ui, frame.params, FIRST_STOP + i, frame.host, frame.palette);
            }
        });
    }

    fn sections(ui: &mut Ui, groups: &'static [&'static str], frame: &Frame<'_>) {
        for (group, controls) in control_sections(frame.params.table(), groups) {
            let enabled = |index| frame.params.param_disabled_reason(index).is_none();
            control_section(
                frame.params,
                ui,
                group,
                heading(group),
                controls,
                frame.host,
                frame.palette,
                &enabled,
            );
        }
    }

    fn meters(ui: &mut Ui, meters: &mut [Meter; 2], palette: Palette) {
        let width = ((ui.available_width() - 12.0) / 2.0).clamp(80.0, 260.0);
        ui.horizontal(|ui| {
            for (meter, channel) in meters.iter_mut().zip([Channel::Left, Channel::Right]) {
                ui.allocate_ui_with_layout(
                    vec2(width, 28.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| meter.show(ui, channel, palette),
                );
            }
        });
    }
}

/// Two columns, or one on a narrow editor.
fn columns(
    ui: &mut Ui,
    class: WidthClass,
    left: impl FnOnce(&mut Ui),
    right: impl FnOnce(&mut Ui),
) {
    if class.is_narrow() {
        left(ui);
        right(ui);
        return;
    }
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        let width = (ui.available_width() - 24.0) / 2.0;
        for column in [Box::new(left) as Box<dyn FnOnce(&mut Ui)>, Box::new(right)] {
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.x = 8.0;
                column(ui);
            });
        }
    });
}

impl InstrumentEditor for PipeOrganEditor {
    fn title(&self) -> &str {
        &self.title
    }

    fn details(&self) -> &str {
        &self.details
    }

    fn update(&mut self) -> bool {
        self.held = self.state.held.each_ref().map(|bits| bits.load(Relaxed));
        self.pipes = self.state.pipes.load(Relaxed);
        self.pipes > 0 || self.held != [0; 3]
    }

    fn dock_height(&self) -> f32 {
        3.0 * KEY_HEIGHT + 2.0 * KEYBOARD_GAP + 16.0
    }

    fn dock(&mut self, ui: &mut Ui, frame: Frame<'_>) {
        let palette = frame.palette;
        let size = vec2(ui.available_width(), 3.0 * KEY_HEIGHT + 2.0 * KEYBOARD_GAP);
        let (response, painter) = ui.allocate_painter(size, Sense::click_and_drag());
        let response = describe(response, &texts::KEYBOARDS);
        let area = response.rect;
        let white = (area.width() - LABEL_WIDTH) / WHITE_KEYS;
        let origin =
            |row: usize| area.min + vec2(LABEL_WIDTH, row as f32 * (KEY_HEIGHT + KEYBOARD_GAP));
        let pressed = response.is_pointer_button_down_on()
            && ui.input(|i| i.pointer.button_down(egui::PointerButton::Primary));
        let code = pressed
            .then(|| response.interact_pointer_pos())
            .flatten()
            .and_then(|pos| {
                KEYBOARDS.iter().enumerate().find_map(|(row, &division)| {
                    division.code(key_at(origin(row), white, division, pos)?)
                })
            });
        self.play_key(code);
        for (row, division) in KEYBOARDS.into_iter().enumerate() {
            let origin = origin(row);
            painter.text(
                Pos2::new(area.left(), origin.y + KEY_HEIGHT / 2.0),
                egui::Align2::LEFT_CENTER,
                heading(division.name()),
                egui::FontId::proportional(12.0),
                palette.secondary,
            );
            let held = self.held[division as usize];
            for black in [false, true] {
                for key in (0..division.keys()).filter(|&k| is_black(k) == black) {
                    let rect = key_rect(origin, white, key);
                    let down = held >> key & 1 != 0 || self.playing == division.code(key);
                    let fill = match (down, black) {
                        (true, _) => palette.secondary,
                        (false, true) => palette.ink,
                        (false, false) => palette.surface,
                    };
                    painter.rect(
                        rect,
                        1.0,
                        fill,
                        Stroke::new(1.0, palette.strong),
                        StrokeKind::Inside,
                    );
                }
            }
        }
    }

    fn play(&mut self, ui: &mut Ui, frame: Frame<'_>) {
        let area = egui::ScrollArea::vertical().id_salt("play").show(ui, |ui| {
            columns(
                ui,
                frame.class,
                |ui| {
                    Self::stops(ui, Division::Great, &frame);
                    Self::stops(ui, Division::Pedal, &frame);
                },
                |ui| {
                    Self::stops(ui, Division::Swell, &frame);
                    ui.add_space(2.0);
                    ui.label(eyebrow(words::COUPLERS.text(), frame.palette));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        for i in 0..COUPLERS {
                            let index = FIRST_COUPLER + i;
                            switch_pill(ui, frame.params, index, frame.host, frame.palette);
                        }
                    });
                },
            );
            ui.separator();
            let count = self.pipes.to_string();
            let Frame { class, palette, .. } = frame;
            columns(
                ui,
                class,
                |ui| Self::sections(ui, &PLAY_GROUPS[..1], &frame),
                |ui| Self::sections(ui, &PLAY_GROUPS[1..], &frame),
            );
            Self::meters(ui, frame.meters, palette);
            ui.label(
                egui::RichText::new(words::PIPES_SOUNDING.fill(&[("count", &count)]))
                    .size(12.0)
                    .color(palette.secondary),
            );
        });
        describe_scrollbars(ui, &area);
    }

    fn edit(&mut self, ui: &mut Ui, frame: Frame<'_>) {
        let tuning = &mut self.tuning;
        let area = egui::ScrollArea::vertical().id_salt("edit").show(ui, |ui| {
            columns(
                ui,
                frame.class,
                |ui| Self::sections(ui, &EDIT_LEFT, &frame),
                |ui| {
                    Self::sections(ui, &EDIT_RIGHT[..1], &frame);
                    if let Some((tuning, panel)) = tuning {
                        let follows_mts = frame.params.value(MTS) >= 0.5;
                        panel.show(ui, tuning.as_ref(), follows_mts, frame.host, frame.palette);
                    }
                    Self::sections(ui, &EDIT_RIGHT[1..], &frame);
                },
            );
        });
        describe_scrollbars(ui, &area);
    }

    fn view_changed(&mut self) {
        self.release_notes();
    }

    fn release_notes(&mut self) {
        self.play_key(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_found_where_it_is_drawn() {
        let origin = Pos2::new(48.0, 10.0);
        for division in Division::ALL {
            let mut whites = 0;
            for key in 0..division.keys() {
                whites += usize::from(!is_black(key));
                let rect = key_rect(origin, 18.0, key);
                let front = Pos2::new(rect.center().x, rect.bottom() - 1.0);
                assert_eq!(key_at(origin, 18.0, division, front), Some(key));
            }
            assert!(whites as f32 <= WHITE_KEYS);
        }
        assert_eq!(
            key_at(origin, 18.0, Division::Pedal, Pos2::new(600.0, 20.0)),
            None
        );
    }

    #[test]
    fn every_parameter_is_on_one_page() {
        let shown: Vec<&str> = ["Great", "Swell", "Pedal", "Couplers"]
            .into_iter()
            .chain(PLAY_GROUPS)
            .chain(EDIT_LEFT)
            .chain(EDIT_RIGHT)
            .collect();
        for desc in crate::params::PARAMETERS.entries() {
            assert_eq!(
                shown.iter().filter(|g| **g == desc.group).count(),
                1,
                "{}",
                desc.name
            );
        }
    }

    #[test]
    fn a_tuning_file_is_loaded_and_unloaded_in_the_editor() {
        use instruments_gui::testing::{SilentHost, click, page_texts};
        use instruments_instrument::Instrument;

        let dir = std::env::temp_dir().join(format!("organ-tunings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("five.scl"),
            "Five\n5\n240.\n480.\n720.\n960.\n2/1\n",
        )
        .unwrap();
        std::fs::write(dir.join("broken.scl"), "Broken\n3\n100.\n").unwrap();
        let organ = crate::PipeOrgan::with_master(Arc::new(
            instruments_tuning::MtsClient::with_library(None),
        ))
        .unwrap();
        let mut editor =
            PipeOrganEditor::new(&organ, Arc::default(), Arc::default(), Arc::new(SilentHost));
        editor.tuning.as_mut().unwrap().1 = TuningsPanel::scan(Some(dir.clone()));
        let ctx = egui::Context::default();
        instruments_gui::configure(&ctx);
        instruments_gui::i18n::set_language(instruments_gui::i18n::Language::English);

        for width in [480.0, 720.0, 1200.0] {
            let mut choose = |from: &str, to: &str| {
                for label in [from, to] {
                    click(
                        &ctx,
                        &mut editor,
                        organ.store(),
                        instruments_gui::Tab::Edit,
                        width,
                        label,
                    );
                }
            };
            choose("None", "five.scl");
            assert_eq!(organ.tuning().view().description, "Five");
            assert!(
                organ
                    .param_disabled_reason(crate::params::TEMPERAMENT)
                    .is_some()
            );
            // a file with a mistake changes nothing and says so
            choose("five.scl", "broken.scl");
            assert_eq!(organ.tuning().view().description, "Five");
            choose("five.scl", "None");
            assert_eq!(organ.tuning().files(), None);
            let shown = page_texts(
                &ctx,
                &mut editor,
                organ.store(),
                instruments_gui::Tab::Edit,
                width,
            );
            for (text, rect) in shown {
                assert!(rect.right() <= width, "{text:?} at {rect:?} of {width}");
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
