//! The pipe organ's editor on the remote.

use super::{Context, Keys, View};
use instruments_gui::InstrumentEditor;
use instruments_pipe_organ::{
    editor::{EditorState, PipeOrganEditor},
    keys::Division,
};
use instruments_remote_protocol::PianoInit;
use std::sync::Arc;

pub(crate) struct PipeOrganView {
    state: Arc<EditorState>,
    editor: PipeOrganEditor,
}

impl PipeOrganView {
    pub fn new(context: Context) -> Self {
        let state = Arc::new(EditorState::default());
        let editor = PipeOrganEditor::with_model(
            "Pipe Organ".into(),
            String::new(),
            state.clone(),
            context.notes,
            context.host,
        );
        Self { state, editor }
    }
}

impl View for PipeOrganView {
    fn editor(&self) -> &dyn InstrumentEditor {
        &self.editor
    }
    fn editor_mut(&mut self) -> &mut dyn InstrumentEditor {
        &mut self.editor
    }
    fn set_model(&mut self, title: String, attribution: String, _: Option<PianoInit>) {
        self.editor.update_model(title, attribution);
    }
    /// The organ reports its sounding pipes as voices.
    fn keys(&mut self, keys: &Keys) {
        let held = Division::ALL.map(|division| division.held_in(&keys.held));
        self.state.publish_remote(held, keys.active_voices);
    }
}
