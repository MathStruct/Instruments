//! The *Electric Piano*'s pages, a first version (E-013): the level in Play, the tuning in Edit,
//! the model's own keys below. The shell chooses the model.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use egui::Ui;
use instruments_gui::panels::{meters, sections};
use instruments_gui::texts::describe_scrollbars;
use instruments_gui::{EditorHost, Frame, InstrumentEditor, UiString, keyboards};
use instruments_instrument::editor_notes::EditorNotes;

use crate::model_file::BarModel;
use crate::{ElectricPiano, ElectricPianoEngine, model, params};

mod texts {
    instruments_gui::ui_texts! { "electric_piano";
        KEYBOARD, "keyboard", "Keyboard", "Press and glide over the keys to play notes. The Tine Piano has the keys E1 to E7, the Reed Piano A1 to C7.";
    }
}

mod words {
    instruments_gui::ui_strings! { "electric_piano";
        KEYS, "keys", "Keys";
        OUTPUT, "output", "Output";
        TUNING, "tuning", "Tuning";
    }
}

/// The parameter groups with their headings.
const GROUPS: [(&str, UiString); 2] = [("Output", words::OUTPUT), ("Tuning", words::TUNING)];
const PLAY: [&str; 1] = ["Output"];
const EDIT: [&str; 1] = ["Tuning"];
/// The editor's strikes, as MIDI velocity.
const VELOCITY: u8 = 90;

/// Every text of the editor and the parameters, for the catalogue.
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
    pub fn publish(&self, engine: &ElectricPianoEngine) {
        self.publish_keys(engine.held_keys());
    }

    /// The MIDI keys that are down, as bits.
    pub fn publish_keys(&self, held: u128) {
        self.0[0].store(held as u64, Relaxed);
        self.0[1].store((held >> 64) as u64, Relaxed);
    }
}

pub struct ElectricPianoEditor {
    title: String,
    details: String,
    /// Lowest MIDI key and number of keys of the model.
    keys: (u8, u8),
    /// Where the editor sits beside the instrument: that, and the model shown now.
    local: Option<(Arc<ElectricPiano>, Arc<BarModel>)>,
    state: Arc<EditorState>,
    notes: Arc<EditorNotes>,
    host: Arc<dyn EditorHost>,
    held: u128,
    /// The key the pointer holds.
    playing: Option<u8>,
}

fn keys_of(model: &BarModel) -> (u8, u8) {
    let keys = model.manifest.keys;
    (keys.first_midi, keys.count as u8)
}

impl ElectricPianoEditor {
    pub fn new(
        piano: &Arc<ElectricPiano>,
        state: Arc<EditorState>,
        notes: Arc<EditorNotes>,
        host: Arc<dyn EditorHost>,
    ) -> Self {
        let model = piano.model();
        let mut editor = Self::remote(state, notes, host);
        editor.update_model(piano.title(), model::attribution(&model));
        editor.set_keys(keys_of(&model));
        editor.local = Some((Arc::clone(piano), model));
        editor
    }

    /// The editor without an instrument at hand, which is told what plays.
    pub fn remote(
        state: Arc<EditorState>,
        notes: Arc<EditorNotes>,
        host: Arc<dyn EditorHost>,
    ) -> Self {
        Self {
            title: ElectricPiano::TITLE.into(),
            details: String::new(),
            keys: (28, 73),
            local: None,
            state,
            notes,
            host,
            held: 0,
            playing: None,
        }
    }

    pub fn update_model(&mut self, title: String, details: String) {
        self.title = title;
        self.details = details;
    }

    /// The model's lowest MIDI key and number of keys. A key that the pointer holds is let go.
    pub fn set_keys(&mut self, keys: (u8, u8)) {
        if keys != self.keys && keys.1 > 0 && u16::from(keys.0) + u16::from(keys.1) <= 128 {
            self.play_key(None);
            self.keys = keys;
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

impl InstrumentEditor for ElectricPianoEditor {
    fn title(&self) -> &str {
        &self.title
    }

    fn details(&self) -> &str {
        &self.details
    }

    fn update(&mut self) -> bool {
        if let Some((piano, shown)) = &mut self.local {
            let model = piano.model();
            if !Arc::ptr_eq(shown, &model) {
                let (title, keys) = (piano.title(), keys_of(&model));
                let details = model::attribution(&model);
                *shown = model;
                self.update_model(title, details);
                self.set_keys(keys);
            }
        }
        let [low, high] = self.state.0.each_ref().map(|bits| bits.load(Relaxed));
        self.held = u128::from(low) | u128::from(high) << 64;
        self.held != 0
    }

    fn dock_height(&self) -> f32 {
        keyboards::height(1) + 16.0
    }

    fn dock(&mut self, ui: &mut Ui, frame: Frame<'_>) {
        let (first, keys) = self.keys;
        let row = keyboards::Keyboard {
            name: words::KEYS.text(),
            first,
            keys,
            code: first,
        };
        let held = self.held;
        let is_held = |code| held >> code & 1 != 0;
        let playing = keyboards::keyboards(ui, &[row], is_held, &texts::KEYBOARD, frame.palette);
        self.play_key(playing);
    }

    fn play(&mut self, ui: &mut Ui, mut frame: Frame<'_>) {
        let area = egui::ScrollArea::vertical().id_salt("play").show(ui, |ui| {
            sections(ui, &PLAY, &GROUPS, &frame);
            ui.separator();
            meters(ui, &mut frame);
        });
        describe_scrollbars(ui, &area);
    }

    fn edit(&mut self, ui: &mut Ui, frame: Frame<'_>) {
        let area = egui::ScrollArea::vertical().id_salt("edit").show(ui, |ui| {
            sections(ui, &EDIT, &GROUPS, &frame);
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
    use instruments_gui::panels::heading;
    use instruments_instrument::Instrument;

    #[test]
    fn every_parameter_is_on_one_page_under_a_heading() {
        for desc in params::PARAMETERS.entries() {
            let shown = PLAY.iter().chain(&EDIT);
            assert_eq!(shown.filter(|group| **group == desc.group).count(), 1);
            assert_eq!(heading(&GROUPS, desc.group), desc.group);
        }
    }

    /// Both pages draw at every width, and a press on a key plays it until the release.
    #[test]
    fn pages_draw_and_a_key_plays() {
        let piano = Arc::new(ElectricPiano::new().unwrap());
        let notes = Arc::new(EditorNotes::default());
        let mut cursor = notes.cursor();
        let host = Arc::new(instruments_gui::testing::SilentHost);
        let mut editor = ElectricPianoEditor::new(&piano, Arc::default(), Arc::clone(&notes), host);
        let mut changes = Vec::new();
        instruments_gui::testing::exercise(&mut editor, piano.store(), || {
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

    /// Title, details and keyboard follow the model, and a key held by the pointer is let go.
    #[test]
    fn the_editor_follows_the_model() {
        let piano = Arc::new(ElectricPiano::new().unwrap());
        let notes = Arc::new(EditorNotes::default());
        let mut cursor = notes.cursor();
        let host = Arc::new(instruments_gui::testing::SilentHost);
        let mut editor = ElectricPianoEditor::new(&piano, Arc::default(), Arc::clone(&notes), host);
        assert_eq!(editor.title(), "Electric Piano · Bright Tine Piano");
        assert_eq!(editor.keys, (28, 73));
        editor.play_key(Some(28));
        let reeds = &ElectricPiano::embedded_models()[2];
        piano.set_loaded_model(piano.load_model(reeds).unwrap());
        editor.update();
        assert_eq!(editor.title(), "Electric Piano · Reed Piano");
        assert!(editor.details().contains("reed-piano-published"));
        assert_eq!(editor.keys, (33, 64));
        let mut held = Vec::new();
        notes.drain(&mut cursor, |change| held.push(change.held));
        assert_eq!(held.last(), Some(&false));
        // a remote's server may say anything
        editor.set_keys((100, 100));
        editor.set_keys((0, 0));
        assert_eq!(editor.keys, (33, 64));
    }
}
