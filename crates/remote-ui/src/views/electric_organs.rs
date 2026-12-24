//! The editors of the tonewheel organ and the two combo organs on the remote.

use super::{Context, Keys, View};
use instruments_combo_organ::{
    editor::{ComboEditor, EditorState as ComboState},
    instrument::Kind,
};
use instruments_gui::InstrumentEditor;
use instruments_remote_protocol::PianoInit;
use instruments_tonewheel_organ::{
    Keyboard,
    editor::{EditorState as TonewheelState, TonewheelEditor},
};
use std::sync::Arc;

pub(crate) struct TonewheelView {
    state: Arc<TonewheelState>,
    editor: TonewheelEditor,
}

impl TonewheelView {
    pub fn new(context: Context) -> Self {
        let state = Arc::new(TonewheelState::default());
        let editor = TonewheelEditor::new(state.clone(), context.notes, context.host);
        Self { state, editor }
    }
}

impl View for TonewheelView {
    fn editor(&self) -> &dyn InstrumentEditor {
        &self.editor
    }
    fn editor_mut(&mut self) -> &mut dyn InstrumentEditor {
        &mut self.editor
    }
    /// The organ has no model files: its editor knows its title.
    fn set_model(&mut self, _: String, _: String, _: Option<PianoInit>) {}
    fn keys(&mut self, keys: &Keys) {
        let held = Keyboard::ALL.map(|keyboard| keyboard.held_in(&keys.held));
        self.state.publish_remote(held, keys.rotor_hz);
    }
}

pub(crate) struct ComboView<K: Kind> {
    state: Arc<ComboState>,
    editor: ComboEditor<K>,
}

impl<K: Kind> ComboView<K> {
    pub fn new(context: Context) -> Self {
        let state = Arc::new(ComboState::default());
        let editor = ComboEditor::new(state.clone(), context.notes, context.host);
        Self { state, editor }
    }
}

impl<K: Kind> View for ComboView<K> {
    fn editor(&self) -> &dyn InstrumentEditor {
        &self.editor
    }
    fn editor_mut(&mut self) -> &mut dyn InstrumentEditor {
        &mut self.editor
    }
    fn set_model(&mut self, _: String, _: String, _: Option<PianoInit>) {}
    /// Its key codes are MIDI keys.
    fn keys(&mut self, keys: &Keys) {
        let held = u128::from(keys.held[0]) | u128::from(keys.held[1]) << 64;
        self.state.publish_keys(held);
    }
}
