//! The piano's editor on the remote, with its note, string and tuning state.

use super::{Context, Keys, View, midi_from_a0};
use crate::mirror::Queue;
use instruments_gui::InstrumentEditor;
use instruments_gui::tunings::{MtsStatus, TuningBackend};
use instruments_instrument::tunings::ScalaView;
use instruments_params::{NoteRecord, StringRecord, TuningFiles};
use instruments_piano::{
    dsp::{NoteEdits, StringEdits},
    editor::{EditorState, PianoBackend, PianoEditor},
    model_file::KEYS,
    params::*,
};
use instruments_remote_protocol::{
    ClientMessage as C, NoteEditWire, PianoInit, ServerMessage as S, StringEditWire,
};
use std::sync::{Arc, Mutex};

pub(crate) struct PianoView {
    context: Context,
    pub(crate) backend: Arc<RemotePianoBackend>,
    state: Arc<EditorState>,
    editor: PianoEditor,
}

impl PianoView {
    pub fn new(context: Context) -> Self {
        let backend = Arc::new(RemotePianoBackend::new(context.outgoing.clone()));
        let state = Arc::new(EditorState::new_local([false; KEYS]));
        let editor = Self::build(&context, &backend, &state, "Piano".into(), String::new());
        Self {
            context,
            backend,
            state,
            editor,
        }
    }

    fn build(
        context: &Context,
        backend: &Arc<RemotePianoBackend>,
        state: &Arc<EditorState>,
        title: String,
        attribution: String,
    ) -> PianoEditor {
        PianoEditor::with_backend(
            backend.clone(),
            state.clone(),
            context.notes.clone(),
            context.host.clone(),
            title,
            attribution,
            None,
            0,
            0,
        )
    }
}

impl View for PianoView {
    fn editor(&self) -> &dyn InstrumentEditor {
        &self.editor
    }
    fn editor_mut(&mut self) -> &mut dyn InstrumentEditor {
        &mut self.editor
    }
    fn connect(&mut self, title: String, attribution: String, piano: Option<PianoInit>) {
        self.backend.state.lock().unwrap().connected = true;
        self.editor = Self::build(
            &self.context,
            &self.backend,
            &self.state,
            String::new(),
            String::new(),
        );
        self.set_model(title, attribution, piano);
    }
    fn set_model(&mut self, title: String, attribution: String, piano: Option<PianoInit>) {
        let init = piano.unwrap_or_default();
        self.state.set_undamped(init.undamped);
        let counts = init.string_counts.as_deref();
        self.editor
            .update_model(title, attribution, counts.and_then(|v| v.try_into().ok()));
        let mut state = self.backend.state.lock().unwrap();
        state.init = init;
        state.invalidate_physical(true);
    }
    fn set_paired(&mut self, paired: bool) {
        self.backend.state.lock().unwrap().paired = paired;
    }
    fn disconnect(&mut self) {
        self.backend.state.lock().unwrap().reset_physical();
        self.state.publish_remote([0; 2], [0; 2], 0, false, 0);
    }
    fn params_changed(&mut self, ids: &[u32]) {
        if ids.iter().copied().any(affects_physical_readouts) {
            self.backend
                .state
                .lock()
                .unwrap()
                .invalidate_physical(false);
        }
    }
    fn keys(&mut self, keys: &Keys) {
        self.state.publish_remote(
            midi_from_a0(&keys.held),
            midi_from_a0(&keys.sounding),
            keys.sustain,
            keys.sostenuto,
            keys.soft,
        );
    }
    fn message(&mut self, msg: S) {
        let mut state = self.backend.state.lock().unwrap();
        match msg {
            S::PhysicalValues { note, values } => {
                state.physical_received += 1;
                if state.physical_received >= state.physical_valid_from
                    && state
                        .physical_request
                        .is_some_and(|(requested, _)| requested == note)
                {
                    state.physical = serde_json::from_value(values).ok();
                }
            }
            S::PianoEditsChanged {
                note_edits,
                string_edits,
                mts_has_master,
                mts_scale_name,
                scala_name,
                scala_description,
                scala_has_mapping,
            } => {
                let init = &mut state.init;
                if let Some(v) = note_edits {
                    init.note_edits = v;
                }
                if let Some(v) = string_edits {
                    init.string_edits = v;
                }
                if let Some(v) = mts_has_master {
                    init.mts_has_master = v;
                }
                if let Some(v) = mts_scale_name {
                    init.mts_scale_name = v;
                }
                if let Some(v) = scala_name {
                    init.scala_name = v;
                }
                if let Some(v) = scala_description {
                    init.scala_description = v;
                }
                if let Some(v) = scala_has_mapping {
                    init.scala_has_mapping = v;
                }
                state.invalidate_physical(false);
            }
            _ => {}
        }
    }
}

#[derive(Default)]
pub(crate) struct RemotePianoState {
    pub init: PianoInit,
    pub paired: bool,
    pub connected: bool,
    pub physical: Option<instruments_piano::dsp::readouts::PhysicalValues>,
    pub physical_request: Option<(u8, web_time::Instant)>,
    pub physical_sent: u64,
    pub physical_received: u64,
    pub physical_valid_from: u64,
}
impl RemotePianoState {
    pub fn invalidate_physical(&mut self, clear_cached: bool) {
        self.physical_request = None;
        self.physical_valid_from = self.physical_sent + 1;
        if clear_cached {
            self.physical = None;
        }
    }

    pub fn reset_physical(&mut self) {
        self.connected = false;
        self.physical = None;
        self.physical_request = None;
        self.physical_sent = 0;
        self.physical_received = 0;
        self.physical_valid_from = 0;
    }
}
fn affects_physical_readouts(id: u32) -> bool {
    matches!(
        id,
        SUSTAIN_ID
            | A4_ID
            | VELOCITY_CURVE_ID
            | TUNING_ID
            | STRETCH_ID
            | TEMPERAMENT_ID
            | ROOT_ID
            | HARDEST_TOUCH_ID
            | MTS_ID
            | BRIGHTNESS_ID
            | RELEASE_ID
            | CONTACT_ID
    )
}
pub(crate) struct RemotePianoBackend {
    pub(crate) state: Mutex<RemotePianoState>,
    outgoing: Queue,
}
impl RemotePianoBackend {
    pub fn new(outgoing: Queue) -> Self {
        Self {
            state: Mutex::default(),
            outgoing,
        }
    }
}
impl PianoBackend for RemotePianoBackend {
    fn physical_values(
        &self,
        note: u8,
    ) -> Option<instruments_piano::dsp::readouts::PhysicalValues> {
        let mut state = self.state.lock().unwrap();
        if !state.connected {
            return None;
        }
        let now = web_time::Instant::now();
        if state.physical_request.is_none_or(|(requested, sent)| {
            requested != note || now.duration_since(sent).as_millis() >= 500
        }) {
            state.physical_sent += 1;
            state.physical_request = Some((note, now));
            self.outgoing
                .lock()
                .unwrap()
                .push(C::GetPhysicalValues { note });
        }
        state
            .physical
            .as_ref()
            .filter(|values| values.key.midi == note)
            .cloned()
    }

    fn note_edits(&self) -> NoteEdits {
        let records: Vec<_> = self
            .state
            .lock()
            .unwrap()
            .init
            .note_edits
            .iter()
            .filter_map(|e| {
                Some(NoteRecord {
                    midi: e.note,
                    field: e.field.try_into().ok()?,
                    value: e.value,
                })
            })
            .collect();
        note_edits_from(&records).0
    }
    fn string_edits(&self) -> StringEdits {
        let records: Vec<_> = self
            .state
            .lock()
            .unwrap()
            .init
            .string_edits
            .iter()
            .filter_map(|e| {
                Some(StringRecord {
                    midi: e.note,
                    string: e.string,
                    field: e.field.try_into().ok()?,
                    value: e.value,
                })
            })
            .collect();
        string_edits_from(&records, Some(&[EDIT_LIMITS.strings_per_note; KEYS])).0
    }
    fn set_note_edits(&self, edits: &NoteEdits) {
        let mut s = self.state.lock().unwrap();
        if !s.paired {
            return;
        }
        s.init.note_edits = note_records(edits)
            .into_iter()
            .map(|e| NoteEditWire {
                note: e.midi,
                field: e.field.into(),
                value: e.value,
            })
            .collect();
        s.invalidate_physical(false);
        self.outgoing.lock().unwrap().push(C::SetNoteEdits {
            edits: s.init.note_edits.clone(),
        });
    }
    fn set_string_edits(&self, edits: &StringEdits) {
        let mut s = self.state.lock().unwrap();
        if !s.paired {
            return;
        }
        s.init.string_edits = string_records(edits)
            .into_iter()
            .map(|e| StringEditWire {
                note: e.midi,
                string: e.string,
                field: e.field.into(),
                value: e.value,
            })
            .collect();
        s.invalidate_physical(false);
        self.outgoing.lock().unwrap().push(C::SetStringEdits {
            edits: s.init.string_edits.clone(),
        });
    }
}

impl TuningBackend for RemotePianoBackend {
    fn supports_local_scala_files(&self) -> bool {
        false
    }
    fn install_scala(&self, _: Option<TuningFiles>) -> Result<(), String> {
        Err("Local Scala files are unavailable on the remote".into())
    }
    fn mts_status(&self) -> MtsStatus {
        let init = &self.state.lock().unwrap().init;
        MtsStatus {
            has_master: init.mts_has_master,
            scale_name: init.mts_scale_name.clone(),
        }
    }
    fn scala_view(&self) -> ScalaView {
        let init = &self.state.lock().unwrap().init;
        ScalaView {
            files: init.scala_name.clone().map(|scl_name| TuningFiles {
                scl_name,
                ..Default::default()
            }),
            description: init.scala_description.clone(),
            has_mapping: init.scala_has_mapping,
        }
    }
    fn has_scala_mapping(&self) -> bool {
        self.state.lock().unwrap().init.scala_has_mapping
    }
}
