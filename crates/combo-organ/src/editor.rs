//! Both organs' pages: drawbars or tabs, vibrato, reverberation and amplifier in Play, the values
//! to experiment with in Edit, the keyboard below.

use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use egui::Ui;
use instruments_gui::drawbars::{Handle, drawbars};
use instruments_gui::panels::{columns, heading, meters, pills, sections};
use instruments_gui::texts::describe_scrollbars;
use instruments_gui::{EditorHost, Frame, InstrumentEditor, UiString, UiText, eyebrow, keyboards};
use instruments_instrument::editor_notes::EditorNotes;

use crate::instrument::{ComboEngine, FIRST_BASS, FIRST_MIDI, Kind};
use crate::model::{BASS_KEYS, KEYS, Model};
use crate::params;

mod texts {
    instruments_gui::ui_texts! { "combo_organ";
        KEYBOARD, "keyboard", "Keyboard", "Press and glide over the keys to play notes. The keys are C3 to C7 on every MIDI channel.";
        BASS_KEYBOARD, "bass_keyboard", "Keyboard", "Press and glide over the keys to play notes. The lowest octave, C2 to B2, is the bass section with a sound of its own.";
    }
}

mod words {
    instruments_gui::ui_strings! { "combo_organ";
        MANUAL, "manual", "Manual";
        DRAWBARS, "drawbars", "Drawbars";
        VOICES, "voices", "Voices";
        BOOSTER, "booster", "Booster";
        VIBRATO, "vibrato", "Vibrato";
        EXPRESSION, "expression", "Expression";
        TONE, "tone", "Tone";
        REVERBERATION, "reverberation", "Reverberation";
        GUITAR_AMPLIFIER, "guitar_amplifier", "Guitar amplifier";
        OUTPUT, "output", "Output";
        GENERATOR, "generator", "Generator";
        CIRCUIT, "circuit", "Circuit";
        SPRINGS, "springs", "Springs";
        AMPLIFIER_CIRCUIT, "amplifier_circuit", "Amplifier circuit";
    }
}

/// The parameter groups with their headings.
const GROUPS: [(&str, UiString); 13] = [
    ("Drawbars", words::DRAWBARS),
    ("Voices", words::VOICES),
    ("Booster", words::BOOSTER),
    ("Vibrato", words::VIBRATO),
    ("Expression", words::EXPRESSION),
    ("Tone", words::TONE),
    ("Reverberation", words::REVERBERATION),
    ("Guitar amplifier", words::GUITAR_AMPLIFIER),
    ("Output", words::OUTPUT),
    ("Generator", words::GENERATOR),
    ("Circuit", words::CIRCUIT),
    ("Springs", words::SPRINGS),
    ("Amplifier circuit", words::AMPLIFIER_CIRCUIT),
];
// A group that one of the organs lacks does not show there.
const PLAY_LEFT: [&str; 4] = ["Vibrato", "Expression", "Tone", "Output"];
const PLAY_RIGHT: [&str; 2] = ["Reverberation", "Guitar amplifier"];
const EDIT_LEFT: [&str; 2] = ["Generator", "Circuit"];
const EDIT_RIGHT: [&str; 2] = ["Springs", "Amplifier circuit"];

/// Four footages and two colours.
const HANDLES: [Handle; 6] = {
    use Handle::{Black, White};
    [White, White, White, White, Black, Black]
};
/// The editor's strikes, as MIDI velocity: how fast the contacts close.
const VELOCITY: u8 = 90;

/// Every text of both organs' editors and parameters, for the catalogue.
pub fn text_pairs() -> impl Iterator<Item = (String, &'static str)> {
    params::text_pairs()
        .chain(texts::text_pairs())
        .chain(words::text_pairs())
}

/// What the audio thread shows the editor: the MIDI keys that are down.
#[derive(Default)]
pub struct EditorState([AtomicU64; 2]);

impl EditorState {
    /// Called on the audio thread once per block.
    pub fn publish<K: Kind>(&self, engine: &ComboEngine<K>) {
        self.publish_keys(engine.held_keys());
    }

    /// The MIDI keys that are down, as bits.
    pub fn publish_keys(&self, held: u128) {
        self.0[0].store(held as u64, Relaxed);
        self.0[1].store((held >> 64) as u64, Relaxed);
    }
}

pub struct ComboEditor<K: Kind> {
    state: Arc<EditorState>,
    notes: Arc<EditorNotes>,
    host: Arc<dyn EditorHost>,
    held: u128,
    /// The key the pointer holds.
    playing: Option<u8>,
    kind: PhantomData<K>,
}

impl<K: Kind> ComboEditor<K> {
    pub fn new(
        state: Arc<EditorState>,
        notes: Arc<EditorNotes>,
        host: Arc<dyn EditorHost>,
    ) -> Self {
        Self {
            state,
            notes,
            host,
            held: 0,
            playing: None,
            kind: PhantomData,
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

    /// The registration: drawbars, or tabs in two groups.
    fn registration(ui: &mut Ui, frame: &Frame<'_>) {
        let table = K::PARAMETERS;
        match K::MODEL {
            Model::Drawbars => {
                ui.add_space(2.0);
                ui.label(eyebrow(words::DRAWBARS.text(), frame.palette));
                let first = params::index(table, 10);
                drawbars(ui, frame.params, first, &HANDLES, frame.host, frame.palette);
            }
            Model::Tabs => {
                for group in ["Voices", "Booster"] {
                    let of_group = (0..table.entries().len())
                        .filter(|&index| table.entries()[index].group == group);
                    pills(ui, heading(&GROUPS, group), of_group, frame);
                }
            }
        }
    }
}

impl<K: Kind> InstrumentEditor for ComboEditor<K> {
    fn title(&self) -> &str {
        K::NAME
    }

    fn details(&self) -> &str {
        "Computed from the circuit diagrams of the 1960s and published measurements. This project is not affiliated with any maker of organs or amplifiers."
    }

    fn update(&mut self) -> bool {
        let [low, high] = self.state.0.each_ref().map(|bits| bits.load(Relaxed));
        self.held = u128::from(low) | u128::from(high) << 64;
        self.held != 0
    }

    fn dock_height(&self) -> f32 {
        keyboards::height(1) + 16.0
    }

    fn dock(&mut self, ui: &mut Ui, frame: Frame<'_>) {
        let (first, extra, text): (_, _, &UiText) = match K::MODEL {
            Model::Drawbars => (FIRST_MIDI, 0, &texts::KEYBOARD),
            Model::Tabs => (FIRST_BASS, BASS_KEYS, &texts::BASS_KEYBOARD),
        };
        let row = keyboards::Keyboard {
            name: words::MANUAL.text(),
            first,
            keys: (KEYS + extra) as u8,
            code: first,
        };
        let held = self.held;
        let is_held = |code| held >> code & 1 != 0;
        let playing = keyboards::keyboards(ui, &[row], is_held, text, frame.palette);
        self.play_key(playing);
    }

    fn play(&mut self, ui: &mut Ui, mut frame: Frame<'_>) {
        let area = egui::ScrollArea::vertical().id_salt("play").show(ui, |ui| {
            columns(
                ui,
                frame.class.is_narrow(),
                &mut frame,
                |ui, frame| {
                    Self::registration(ui, frame);
                    sections(ui, &PLAY_LEFT, &GROUPS, frame);
                },
                |ui, frame| sections(ui, &PLAY_RIGHT, &GROUPS, frame),
            );
            ui.separator();
            meters(ui, &mut frame);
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
    use crate::instrument::{Drawbars, Tabs};

    #[test]
    fn every_parameter_is_on_one_page_under_a_heading() {
        let shown: Vec<&str> = ["Drawbars", "Voices", "Booster"]
            .into_iter()
            .chain(PLAY_LEFT)
            .chain(PLAY_RIGHT)
            .chain(EDIT_LEFT)
            .chain(EDIT_RIGHT)
            .collect();
        for table in [params::DRAWBAR_PARAMETERS, params::TAB_PARAMETERS] {
            for desc in table.entries() {
                let count = shown.iter().filter(|group| **group == desc.group).count();
                assert_eq!(count, 1, "{}", desc.name);
                assert_eq!(heading(&GROUPS, desc.group), desc.group);
            }
        }
    }

    fn draws_and_plays<K: Kind>() {
        let notes = Arc::new(EditorNotes::default());
        let mut cursor = notes.cursor();
        let store = instruments_params::ParamStore::new(K::PARAMETERS);
        let host = Arc::new(instruments_gui::testing::SilentHost);
        let mut editor = ComboEditor::<K>::new(Arc::default(), Arc::clone(&notes), host);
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
        assert_eq!(down.key, up.key);
    }

    /// Both pages draw at every width, and a press on a key plays it until the release.
    #[test]
    fn pages_draw_and_a_key_plays() {
        draws_and_plays::<Drawbars>();
        draws_and_plays::<Tabs>();
    }
}
