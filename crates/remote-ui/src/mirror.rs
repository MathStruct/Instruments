use instruments_gui::ParamAccess;
use instruments_params::{NoteRecord, ParamTable, StringRecord, TuningFiles};
use instruments_piano::{
    dsp::{NoteEdits, StringEdits},
    editor::{MtsStatus, PianoBackend},
    model_file::KEYS,
    params::*,
    tuning::ScalaView,
};
use instruments_remote_protocol::{ClientMessage as C, NoteEditWire, PianoInit, StringEditWire};
use std::{
    cell::{Cell, RefCell},
    sync::{Arc, Mutex},
};
pub type Queue = Arc<Mutex<Vec<C>>>;

pub struct RemoteParamStore {
    pub(super) disabled_reasons: Vec<(u32, String)>,
    table: ParamTable,
    values: RefCell<Vec<f32>>,
    gestures: RefCell<Vec<bool>>,
    deferred: RefCell<Vec<Option<f32>>>,
    pub(super) paired: Cell<bool>,
    pub(super) outgoing: Queue,
}
impl RemoteParamStore {
    pub fn new(outgoing: Queue) -> Self {
        Self {
            table: PARAMETERS,
            disabled_reasons: vec![],
            values: RefCell::new(PARAMETERS.entries().iter().map(|d| d.default).collect()),
            deferred: RefCell::new(vec![None; PARAM_COUNT]),
            gestures: RefCell::new(vec![false; PARAM_COUNT]),
            paired: Cell::new(false),
            outgoing,
        }
    }
    pub fn apply_server_value(&self, id: u32, value: f32) {
        if let Some(i) = self.table.index(id)
            && value.is_finite()
        {
            let value = self.table.entries()[i].clamp(value);
            if self.gestures.borrow()[i] {
                self.deferred.borrow_mut()[i] = Some(value);
            } else {
                self.values.borrow_mut()[i] = value;
            }
        }
    }
    pub fn set_paired(&self, paired: bool) {
        self.paired.set(paired);
        if !paired {
            self.gestures.borrow_mut().fill(false);
            self.deferred.borrow_mut().fill(None);
        }
    }
}
impl ParamAccess for RemoteParamStore {
    fn param_disabled_reason(&self, index: usize) -> Option<String> {
        let id = self.table.entries()[index].id;
        self.disabled_reasons
            .iter()
            .find(|r| r.0 == id)
            .map(|r| r.1.clone())
    }
    fn table(&self) -> ParamTable {
        self.table
    }
    fn value(&self, i: usize) -> f32 {
        self.values.borrow()[i]
    }
    fn set(&self, i: usize, v: f32) {
        if self.paired.get() && v.is_finite() {
            let d = &self.table.entries()[i];
            let value = d.clamp(v);
            self.deferred.borrow_mut()[i] = None;
            self.values.borrow_mut()[i] = value;
            self.outgoing
                .lock()
                .unwrap()
                .push(C::SetParam { id: d.id, value });
        }
    }
    fn set_gesture(&self, i: usize, active: bool) -> bool {
        if !self.paired.get() || self.gestures.borrow()[i] == active {
            return false;
        }
        self.gestures.borrow_mut()[i] = active;
        if !active && let Some(latest) = self.deferred.borrow_mut()[i].take() {
            self.values.borrow_mut()[i] = latest;
        }
        let id = self.table.entries()[i].id;
        self.outgoing.lock().unwrap().push(if active {
            C::GestureBegin { id }
        } else {
            C::GestureEnd { id }
        });
        true
    }
}

#[derive(Default)]
pub(super) struct RemotePianoState {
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
pub(super) fn affects_physical_readouts(id: u32) -> bool {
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
pub struct RemotePianoBackend {
    pub(super) state: Mutex<RemotePianoState>,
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

    fn supports_local_scala_files(&self) -> bool {
        false
    }
    fn install_scala(&self, _: Option<TuningFiles>) -> Result<(), String> {
        Err("Local Scala files are unavailable on the remote".into())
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
