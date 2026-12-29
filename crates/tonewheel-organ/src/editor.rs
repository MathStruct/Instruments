//! The organ's pages: drawbars, switches and the rotary speaker in Play, the settings to
//! experiment with in Edit, three keyboards below.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use egui::Ui;
use instruments_gui::drawbars::{Handle, drawbars};
use instruments_gui::panels::{columns, heading, meters, sections};
use instruments_gui::texts::describe_scrollbars;
use instruments_gui::{EditorHost, Frame, InstrumentEditor, UiString, eyebrow, keyboards};
use instruments_instrument::editor_notes::EditorNotes;

use crate::TonewheelEngine;
use crate::keys::{FIRST_MIDI, Keyboard, decode};
use crate::params;

mod texts {
    instruments_gui::ui_texts! { "tonewheel_organ";
        KEYBOARDS, "keyboards", "Keyboards", "Press and glide over the keys to play notes. From top to bottom: upper manual, lower manual and pedals. MIDI channel 1 plays the upper manual, 2 the lower and 3 the pedals.";
    }
}

mod words {
    instruments_gui::ui_strings! { "tonewheel_organ";
        UPPER, "upper", "Upper";
        LOWER, "lower", "Lower";
        UPPER_MANUAL, "upper_manual", "Upper manual";
        LOWER_MANUAL, "lower_manual", "Lower manual";
        PEDALS, "pedals", "Pedals";
        PERCUSSION, "percussion", "Percussion";
        PRESET_KEYS, "preset_keys", "Preset keys";
        VIBRATO, "vibrato", "Vibrato";
        EXPRESSION, "expression", "Expression";
        ROTARY, "rotary", "Rotary speaker";
        OUTPUT, "output", "Output";
        GENERATOR, "generator", "Generator";
        CONTACTS, "contacts", "Contacts";
        CIRCUIT, "circuit", "Percussion circuit";
        AMPLIFIER, "amplifier", "Amplifier";
        CABINET, "cabinet", "Cabinet";
        SPEEDS, "speeds", "Horn {horn} Hz, drum {drum} Hz";
    }
}

/// The parameter groups with their headings.
const GROUPS: [(&str, UiString); 14] = [
    ("Preset keys", words::PRESET_KEYS),
    ("Upper manual", words::UPPER_MANUAL),
    ("Lower manual", words::LOWER_MANUAL),
    ("Pedals", words::PEDALS),
    ("Percussion", words::PERCUSSION),
    ("Vibrato", words::VIBRATO),
    ("Expression", words::EXPRESSION),
    ("Rotary speaker", words::ROTARY),
    ("Output", words::OUTPUT),
    ("Generator", words::GENERATOR),
    ("Contacts", words::CONTACTS),
    ("Percussion circuit", words::CIRCUIT),
    ("Amplifier", words::AMPLIFIER),
    ("Cabinet", words::CABINET),
];
/// Drawn as drawbars, on Play.
#[cfg(test)]
const BARS: [&str; 3] = ["Upper manual", "Lower manual", "Pedals"];
const PLAY_LEFT: [&str; 4] = ["Preset keys", "Percussion", "Vibrato", "Output"];
const PLAY_RIGHT: [&str; 2] = ["Rotary speaker", "Expression"];
const EDIT_LEFT: [&str; 2] = ["Generator", "Contacts"];
const EDIT_RIGHT: [&str; 3] = ["Amplifier", "Percussion circuit", "Cabinet"];

/// The colours of the nine drawbars: brown below the written pitch, white its octaves, black what
/// colours them.
const MANUAL: [Handle; 9] = {
    use Handle::{Black, Brown, White};
    [
        Brown, Brown, White, White, Black, White, Black, Black, White,
    ]
};
const PEDAL_BARS: [Handle; 2] = [Handle::Brown; 2];
/// The editor's strikes, as MIDI velocity: how fast the contacts close.
const VELOCITY: u8 = 90;

/// Every text of the organ's editor and parameters, for the catalogue.
pub fn text_pairs() -> impl Iterator<Item = (String, &'static str)> {
    params::text_pairs()
        .chain(texts::text_pairs())
        .chain(words::text_pairs())
}

/// What the audio thread shows the editor.
#[derive(Default)]
pub struct EditorState {
    held: [AtomicU64; 3],
    /// Speeds of horn and drum in hertz, as the two halves of one word, so that they belong together.
    speeds: AtomicU64,
}

impl EditorState {
    /// Called on the audio thread once per block.
    pub fn publish(&self, engine: &TonewheelEngine) {
        for keyboard in Keyboard::ALL {
            self.held[keyboard as usize].store(engine.held_keys(keyboard), Relaxed);
        }
        self.set_speeds(engine.rotary_speeds().map(|hz| hz as f32));
    }

    /// The held keys of each [`Keyboard`] and the rotor speeds from a remote's telemetry. Without
    /// speeds the editor leaves them out.
    pub fn publish_remote(&self, held: [u64; 3], speeds: Option<[f32; 2]>) {
        for (stored, held) in self.held.iter().zip(held) {
            stored.store(held, Relaxed);
        }
        self.set_speeds(speeds.unwrap_or([f32::NAN; 2]));
    }

    fn speeds(&self) -> [f32; 2] {
        let both = self.speeds.load(Relaxed);
        [both >> 32, both].map(|hz| f32::from_bits(hz as u32))
    }

    fn set_speeds(&self, hz: [f32; 2]) {
        let [horn, drum] = hz.map(|hz| u64::from(hz.to_bits()));
        self.speeds.store(horn << 32 | drum, Relaxed);
    }
}

pub struct TonewheelEditor {
    state: Arc<EditorState>,
    notes: Arc<EditorNotes>,
    host: Arc<dyn EditorHost>,
    held: [u64; 3],
    speeds: [f32; 2],
    /// The key code the pointer holds.
    playing: Option<u8>,
}

impl TonewheelEditor {
    pub fn new(
        state: Arc<EditorState>,
        notes: Arc<EditorNotes>,
        host: Arc<dyn EditorHost>,
    ) -> Self {
        Self {
            state,
            notes,
            host,
            held: [0; 3],
            speeds: [0.0; 2],
            playing: None,
        }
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
}

fn bars(ui: &mut Ui, group: &str, first: usize, handles: &[Handle], frame: &Frame<'_>) {
    ui.add_space(2.0);
    ui.label(eyebrow(heading(&GROUPS, group), frame.palette));
    drawbars(ui, frame.params, first, handles, frame.host, frame.palette);
}

impl InstrumentEditor for TonewheelEditor {
    fn title(&self) -> &str {
        "Tonewheel Organ"
    }

    fn details(&self) -> &str {
        "Computed from published measurements and circuit data; the sources are in NOTICE. This project is not affiliated with any maker of organs or speakers."
    }

    fn update(&mut self) -> bool {
        let speeds = self.speeds;
        self.held = self.state.held.each_ref().map(|bits| bits.load(Relaxed));
        self.speeds = self.state.speeds();
        self.held != [0; 3] || self.speeds.map(f32::to_bits) != speeds.map(f32::to_bits)
    }

    fn dock_height(&self) -> f32 {
        keyboards::height(3) + 16.0
    }

    fn dock(&mut self, ui: &mut Ui, frame: Frame<'_>) {
        let names = [words::UPPER, words::LOWER, words::PEDALS];
        let mut rows = Keyboard::ALL.into_iter().zip(names).map(|(k, name)| {
            // Every keyboard has at least one key.
            let code = k.code(0).unwrap_or_default();
            keyboards::Keyboard {
                name: name.text(),
                first: FIRST_MIDI,
                keys: k.keys() as u8,
                code,
            }
        });
        let rows: [_; 3] = std::array::from_fn(|_| rows.next().expect("three keyboards"));
        let held = self.held;
        let is_held = |code| {
            decode(code).is_some_and(|(keyboard, key)| held[keyboard as usize] >> key & 1 != 0)
        };
        let playing = keyboards::keyboards(ui, &rows, is_held, &texts::KEYBOARDS, frame.palette);
        self.play_key(playing);
    }

    fn play(&mut self, ui: &mut Ui, mut frame: Frame<'_>) {
        let area = egui::ScrollArea::vertical().id_salt("play").show(ui, |ui| {
            let narrow = frame.class.is_narrow();
            let frame = &mut frame;
            columns(
                ui,
                narrow,
                frame,
                |ui, frame| {
                    bars(ui, "Upper manual", params::UPPER, &MANUAL, frame);
                    bars(ui, "Pedals", params::PEDALS, &PEDAL_BARS, frame);
                    sections(ui, &PLAY_LEFT, &GROUPS, frame);
                },
                |ui, frame| {
                    bars(ui, "Lower manual", params::LOWER, &MANUAL, frame);
                    sections(ui, &PLAY_RIGHT, &GROUPS, frame);
                },
            );
            ui.separator();
            meters(ui, frame);
            if self.speeds.iter().any(|hz| hz.is_nan()) {
                return;
            }
            let [horn, drum] = self.speeds.map(|hz| format!("{hz:.1}"));
            let speeds = words::SPEEDS.fill(&[("horn", &horn), ("drum", &drum)]);
            ui.label(
                egui::RichText::new(speeds)
                    .size(12.0)
                    .color(frame.palette.secondary),
            );
        });
        describe_scrollbars(ui, &area);
    }

    fn edit(&mut self, ui: &mut Ui, mut frame: Frame<'_>) {
        let area = egui::ScrollArea::vertical().id_salt("edit").show(ui, |ui| {
            columns(
                ui,
                frame.class.is_narrow(),
                &mut frame,
                |ui, frame| sections(ui, &EDIT_LEFT, &GROUPS, frame),
                |ui, frame| sections(ui, &EDIT_RIGHT, &GROUPS, frame),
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
    fn every_parameter_is_on_one_page_under_a_heading() {
        let shown: Vec<&str> = BARS
            .into_iter()
            .chain(PLAY_LEFT)
            .chain(PLAY_RIGHT)
            .chain(EDIT_LEFT)
            .chain(EDIT_RIGHT)
            .collect();
        for desc in params::PARAMETERS.entries() {
            let count = shown.iter().filter(|group| **group == desc.group).count();
            assert_eq!(count, 1, "{}", desc.name);
            assert_eq!(heading(&GROUPS, desc.group), desc.group);
        }
    }

    /// Both pages draw at every width, and a press on a key plays it until the release.
    #[test]
    fn pages_draw_and_a_key_plays() {
        let notes = Arc::new(EditorNotes::default());
        let mut cursor = notes.cursor();
        let store = instruments_params::ParamStore::new(params::PARAMETERS);
        let host = Arc::new(instruments_gui::testing::SilentHost);
        let mut editor = TonewheelEditor::new(Arc::default(), Arc::clone(&notes), host);
        let mut changes = Vec::new();
        instruments_gui::testing::exercise(&mut editor, &store, || {
            notes.drain(&mut cursor, |change| changes.push(change));
        });
        notes.drain(&mut cursor, |change| changes.push(change));
        let [down, up] = changes[..] else {
            panic!("{changes:?}");
        };
        assert_eq!(
            (down.strike, down.held, up.held),
            (Some(VELOCITY), true, false)
        );
        assert_eq!(decode(down.key).unwrap().0, Keyboard::Pedals);
        assert_eq!(down.key, up.key);
    }

    /// The pedal may have turned the rotors away from what the list shows.
    #[test]
    fn choosing_the_speed_that_is_shown_is_a_command_too() {
        let store = instruments_params::ParamStore::new(params::PARAMETERS);
        let host = Arc::new(instruments_gui::testing::SilentHost);
        let mut editor = TonewheelEditor::new(Arc::default(), Arc::default(), host);
        let ctx = egui::Context::default();
        instruments_gui::configure(&ctx);
        let cell = &store.cells()[params::ROTARY_SPEED];
        for chosen in [false, true] {
            // Opens the list, then takes the entry in it.
            assert!(!cell.needs_gui_flush());
            instruments_gui::testing::click(
                &ctx,
                &mut editor,
                &store,
                instruments_gui::Tab::Play,
                1200.0,
                "Slow",
            );
            assert_eq!(cell.needs_gui_flush(), chosen);
        }
        assert_eq!(cell.value(), 0.0);
    }
}
