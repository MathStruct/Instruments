//! Instruments shipped in the CLAP bundle.

use std::{ffi::CStr, sync::Arc};

use clack_plugin::{entry::prelude::*, prelude::PluginError};
use instruments_combo_organ::{
    editor::{ComboEditor, EditorState as ComboState},
    instrument::{Combo, DrawbarCombo, Kind, TabCombo},
};
use instruments_electric_piano::{
    ElectricPiano,
    editor::{EditorState as ElectricPianoState, ElectricPianoEditor},
};
use instruments_gui::{EditorHost, InstrumentEditor};
use instruments_piano::{
    Piano,
    editor::{EditorState, PianoEditor},
    params::SharedParams,
};
use instruments_pipe_organ::{
    PipeOrgan,
    editor::{EditorState as OrganState, PipeOrganEditor},
};
use instruments_tonewheel_organ::{
    Tonewheel,
    editor::{EditorState as TonewheelState, TonewheelEditor},
};

use crate::{
    InstrumentShared,
    gui::{Editor, testing},
};

pub mod model {
    use clack_plugin::prelude::PluginError;
    pub use instruments_piano::model::attribution;
    use instruments_piano::model_file::PianoModelV8;
    pub fn model() -> Result<&'static PianoModelV8, PluginError> {
        instruments_piano::model::model().map_err(PluginError::Message)
    }
}

use crate::entry::{Factories, Registration};

/// Stable CLAP id of the piano.
pub const PLUGIN_ID: &str = "org.mathstruct.instruments.piano";
pub const PLUGIN_NAME: &str = "Instruments Piano";

pub struct InstrumentsEntry(Factories);

/// Kept for host tests that exercise the shipped piano.
#[doc(hidden)]
pub type PianoEntry = InstrumentsEntry;

impl Entry for InstrumentsEntry {
    fn new(_bundle_path: Option<&CStr>) -> Result<Self, EntryLoadError> {
        Ok(Self(Factories::new([
            Registration::of::<Piano>(),
            Registration::of::<PipeOrgan>(),
            Registration::of::<Tonewheel>(),
            Registration::of::<DrawbarCombo>(),
            Registration::of::<TabCombo>(),
            Registration::of::<ElectricPiano>(),
        ])))
    }

    fn declare_factories<'a>(&'a self, builder: &mut EntryFactories<'a>) {
        self.0.declare(builder);
    }
}

clack_plugin::clack_export_entry!(InstrumentsEntry);

impl Editor for Piano {
    const HAS_EDITOR: bool = true;

    type EditorState = EditorState;

    fn new_for_plugin() -> Result<Self, PluginError> {
        let model = testing::active_model()?;
        Ok(Self::with_external(
            model,
            SharedParams::default(),
            testing::external_tuning,
        ))
    }

    fn connected(shared: &InstrumentShared<Self>) {
        testing::created_requests(&shared.instrument.params().recompute);
        testing::created_shared(
            &shared.model_manager,
            &shared.pending_import,
            &shared.import_feedback,
        );
    }

    fn editor_state(&self) -> EditorState {
        EditorState::new(&self.model())
    }

    fn publish_editor_state(state: &EditorState, engine: &Self::Engine) {
        state.publish(engine);
    }

    fn create_editor(
        shared: &InstrumentShared<Self>,
        host: Arc<dyn EditorHost>,
    ) -> Box<dyn InstrumentEditor> {
        let (_, zoom) = testing::editor_start();
        Box::new(PianoEditor::new(
            &shared.instrument,
            Arc::clone(&shared.editor_state),
            Arc::clone(&shared.editor_notes),
            host,
            zoom,
            testing::editor_scope(),
        ))
    }
}

impl Editor for PipeOrgan {
    const HAS_EDITOR: bool = true;

    type EditorState = OrganState;

    fn editor_state(&self) -> OrganState {
        OrganState::default()
    }

    fn publish_editor_state(state: &OrganState, engine: &Self::Engine) {
        state.publish(engine);
    }

    fn create_editor(
        shared: &InstrumentShared<Self>,
        host: Arc<dyn EditorHost>,
    ) -> Box<dyn InstrumentEditor> {
        Box::new(PipeOrganEditor::new(
            &shared.instrument,
            Arc::clone(&shared.editor_state),
            Arc::clone(&shared.editor_notes),
            host,
        ))
    }
}

impl Editor for Tonewheel {
    const HAS_EDITOR: bool = true;

    type EditorState = TonewheelState;

    fn editor_state(&self) -> TonewheelState {
        TonewheelState::default()
    }

    fn publish_editor_state(state: &TonewheelState, engine: &Self::Engine) {
        state.publish(engine);
    }

    fn create_editor(
        shared: &InstrumentShared<Self>,
        host: Arc<dyn EditorHost>,
    ) -> Box<dyn InstrumentEditor> {
        Box::new(TonewheelEditor::new(
            Arc::clone(&shared.editor_state),
            Arc::clone(&shared.editor_notes),
            host,
        ))
    }
}

impl Editor for ElectricPiano {
    const HAS_EDITOR: bool = true;

    type EditorState = ElectricPianoState;

    fn editor_state(&self) -> ElectricPianoState {
        ElectricPianoState::default()
    }

    fn publish_editor_state(state: &ElectricPianoState, engine: &Self::Engine) {
        state.publish(engine);
    }

    fn create_editor(
        shared: &InstrumentShared<Self>,
        host: Arc<dyn EditorHost>,
    ) -> Box<dyn InstrumentEditor> {
        Box::new(ElectricPianoEditor::new(
            &shared.instrument,
            Arc::clone(&shared.editor_state),
            Arc::clone(&shared.editor_notes),
            host,
        ))
    }
}

impl<K: Kind> Editor for Combo<K> {
    const HAS_EDITOR: bool = true;

    type EditorState = ComboState;

    fn editor_state(&self) -> ComboState {
        ComboState::default()
    }

    fn publish_editor_state(state: &ComboState, engine: &Self::Engine) {
        state.publish(engine);
    }

    fn create_editor(
        shared: &InstrumentShared<Self>,
        host: Arc<dyn EditorHost>,
    ) -> Box<dyn InstrumentEditor> {
        Box::new(ComboEditor::<K>::new(
            Arc::clone(&shared.editor_state),
            Arc::clone(&shared.editor_notes),
            host,
        ))
    }
}
