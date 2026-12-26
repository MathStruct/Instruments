//! The *Electric Piano*'s editor on the remote.

use super::{Context, Keys, View};
use instruments_electric_piano::editor::{EditorState, ElectricPianoEditor};
use instruments_gui::InstrumentEditor;
use instruments_remote_protocol::{ModelEntryWire, PianoInit};
use std::sync::Arc;

pub(crate) struct ElectricPianoView {
    state: Arc<EditorState>,
    editor: ElectricPianoEditor,
}

impl ElectricPianoView {
    pub fn new(context: Context) -> Self {
        let state = Arc::new(EditorState::default());
        let editor = ElectricPianoEditor::remote(state.clone(), context.notes, context.host);
        Self { state, editor }
    }
}

impl View for ElectricPianoView {
    fn editor(&self) -> &dyn InstrumentEditor {
        &self.editor
    }
    fn editor_mut(&mut self) -> &mut dyn InstrumentEditor {
        &mut self.editor
    }
    fn set_model(&mut self, title: String, attribution: String, _: Option<PianoInit>) {
        self.editor.update_model(title, attribution);
    }
    fn model_entry(&mut self, model: &ModelEntryWire) {
        if let Some(keys) = model.capabilities.key_range {
            self.editor.set_keys(keys);
        }
    }
    /// Its key codes are MIDI keys.
    fn keys(&mut self, keys: &Keys) {
        let held = u128::from(keys.held[0]) | u128::from(keys.held[1]) << 64;
        self.state.publish_keys(held);
    }
}
