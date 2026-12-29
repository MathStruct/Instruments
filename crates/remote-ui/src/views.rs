//! Which editor the remote shows: one view per instrument, chosen by the `Hello` message.
//!
//! A new instrument needs a view and its line in [`KNOWN`]. What only one instrument has stays
//! in its view; the shell ([`crate::RemoteApp`]) knows no instrument.

mod electric_organs;
mod electric_piano;
mod piano;
mod pipe_organ;

use electric_organs::{ComboView, TonewheelView};
use electric_piano::ElectricPianoView;
pub(crate) use piano::PianoView;
#[cfg(test)]
pub(crate) use piano::RemotePianoBackend;
use pipe_organ::PipeOrganView;

use crate::mirror::Queue;
use instruments_combo_organ::instrument::{DrawbarCombo, Drawbars, TabCombo, Tabs};
use instruments_electric_piano::ElectricPiano;
use instruments_gui::{EditorHost, InstrumentEditor};
use instruments_instrument::{Instrument, editor_notes::EditorNotes};
use instruments_params::ParamTable;
use instruments_piano::Piano;
use instruments_pipe_organ::PipeOrgan;
use instruments_remote_protocol::{KeySet, ModelEntryWire, PianoInit, ServerMessage};
use instruments_tonewheel_organ::Tonewheel;
use std::sync::Arc;

/// What a view shares with the shell.
#[derive(Clone)]
pub(crate) struct Context {
    pub outgoing: Queue,
    pub notes: Arc<EditorNotes>,
    pub host: Arc<dyn EditorHost>,
}

/// The keys, pedals, voices and rotors of one telemetry message. Keys are bits by key code.
#[derive(Default)]
pub(crate) struct Keys {
    pub held: KeySet,
    pub sounding: KeySet,
    pub sustain: u8,
    pub sostenuto: bool,
    pub soft: u8,
    pub active_voices: u32,
    pub rotor_hz: Option<[f32; 2]>,
}

/// An instrument's editor and the state it mirrors from the server.
pub(crate) trait View: std::any::Any {
    fn editor(&self) -> &dyn InstrumentEditor;
    fn editor_mut(&mut self) -> &mut dyn InstrumentEditor;
    /// The server greeted this client, for the first time or after a break.
    fn connect(&mut self, title: String, attribution: String, piano: Option<PianoInit>) {
        self.set_model(title, attribution, piano);
    }
    fn set_model(&mut self, title: String, attribution: String, piano: Option<PianoInit>);
    /// The model that plays, as the list of models has it. Follows [`Self::set_model`].
    fn model_entry(&mut self, _model: &ModelEntryWire) {}
    fn keys(&mut self, keys: &Keys);
    fn disconnect(&mut self) {
        self.keys(&Keys::default());
    }
    fn set_paired(&mut self, _paired: bool) {}
    fn params_changed(&mut self, _ids: &[u32]) {}
    /// A message only this instrument understands.
    fn message(&mut self, _message: ServerMessage) {}
}

pub(crate) struct Known {
    pub id: &'static str,
    pub params: ParamTable,
    pub open: fn(Context) -> Box<dyn View>,
}

/// The first one is shown until the server says what it plays.
pub(crate) const KNOWN: &[Known] = &[
    Known {
        id: Piano::INFO.id,
        params: Piano::PARAMETERS,
        open: |context| Box::new(PianoView::new(context)),
    },
    Known {
        id: PipeOrgan::INFO.id,
        params: PipeOrgan::PARAMETERS,
        open: |context| Box::new(PipeOrganView::new(context)),
    },
    Known {
        id: Tonewheel::INFO.id,
        params: Tonewheel::PARAMETERS,
        open: |context| Box::new(TonewheelView::new(context)),
    },
    Known {
        id: DrawbarCombo::INFO.id,
        params: DrawbarCombo::PARAMETERS,
        open: |context| Box::new(ComboView::<Drawbars>::new(context)),
    },
    Known {
        id: TabCombo::INFO.id,
        params: TabCombo::PARAMETERS,
        open: |context| Box::new(ComboView::<Tabs>::new(context)),
    },
    Known {
        id: ElectricPiano::INFO.id,
        params: ElectricPiano::PARAMETERS,
        open: |context| Box::new(ElectricPianoView::new(context)),
    },
];

/// The 88 piano keys of a set of key codes, A0 first.
fn midi_from_a0(keys: &KeySet) -> [u64; 2] {
    const A0: u32 = 21;
    let midi = u128::from(keys[0]) | u128::from(keys[1]) << 64;
    let piano = midi >> A0;
    [piano as u64, (piano >> 64) as u64]
}
