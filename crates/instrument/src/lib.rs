#![deny(unsafe_code)]

use std::{ffi::CStr, io, path::Path, time::Duration};

use instruments_dsp::{Processor, parallel::ExternalPoolHandle, room::RoomTail};
use instruments_params::{EditLimits, ParamStore, ParamTable, PresetFormat, Snapshot};

pub mod editor_notes;
pub mod midi_map_file;
pub mod presets;
pub mod state;
pub mod version;

pub struct InstrumentInfo {
    /// Stable instrument identifier, in lowercase ASCII.
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub preset_extension: &'static str,
    pub factory_presets: &'static [(&'static CStr, &'static str)],
}

impl InstrumentInfo {
    pub const fn preset_format(&self) -> PresetFormat {
        PresetFormat {
            id: self.id,
            name: self.name,
        }
    }
}

/// One instance shared by the front end and its audio processor.
pub trait Instrument: Send + Sync + Sized + 'static {
    const INFO: InstrumentInfo;
    /// Index of the smoothed output gain, in decibels.
    const GAIN: usize;
    const PARAMETERS: ParamTable;
    const EDIT_LIMITS: EditLimits;
    const NOTE_FIELDS: ParamTable = ParamTable::new(&[]);
    const STRING_FIELDS: ParamTable = ParamTable::new(&[]);
    const LEGACY_STATE: &'static [&'static [u32]] = &[];
    const BARE_STATE: bool = false;
    const QUALITY: Option<usize> = None;
    /// Index of the room on/off parameter, when present.
    const ROOM: Option<usize> = None;

    type Engine: Engine<Instrument = Self>;

    fn new() -> Result<Self, String>;
    fn with_model_directory(path: &Path) -> Result<Self, String>;
    /// Cells in the order of `PARAMETERS`.
    fn store(&self) -> &ParamStore;
    /// Pick up host changes at a block boundary. This also runs on the audio thread.
    fn sync_params(&self);
    /// Publish one parameter change to the instrument on either thread.
    fn param_changed(&self, index: usize);
    fn snapshot(&self) -> Snapshot;
    /// Apply a snapshot on the main thread. An error leaves the instrument unchanged.
    fn apply(&self, snapshot: &Snapshot) -> Result<(presets::ApplyReport, Vec<String>), String>;
    fn set_offline(&self, offline: bool, wait: Duration);
    /// Select the room tail for the next activation.
    fn set_room_tail(&self, _tail: RoomTail) -> Result<(), String> {
        Err(format!("{} has no room", Self::INFO.name))
    }
    fn notice(&self) -> Option<&'static str> {
        None
    }
    fn attribution(&self) -> Option<String> {
        None
    }
    fn validate_preset(snapshot: &Snapshot) -> Result<(), String>;

    /// Called on the audio thread, without allocation or locking.
    fn accepts_key(&self, key: u8) -> bool;
    /// Maps a played key to a sounding MIDI key before applying the instrument's filter.
    fn sounding_key(&self, played: u8, transpose: i8) -> Option<u8> {
        played
            .checked_add_signed(transpose)
            .filter(|&key| key < 128 && self.accepts_key(key))
    }
    /// Called on the audio thread, without allocation or locking.
    fn shape_velocity(&self, velocity: f32) -> f32;
    fn engine(&self) -> Result<Self::Engine, String>;
}

/// The rendering side of an instrument. Activation and worker setup may allocate.
/// Block, event, parameter and rendering methods may run on the audio thread and
/// must never allocate, lock or perform I/O.
pub trait Engine: Processor + Send {
    type Instrument: Instrument<Engine = Self>;

    fn activate(
        &mut self,
        instrument: &Self::Instrument,
        sample_rate: f64,
        max_block: usize,
    ) -> Result<(), String>;
    fn begin_block(&mut self);
    fn end_block(&mut self);
    fn choke(&mut self, key: u8);
    fn threads(&self) -> usize;
    fn set_threads(&mut self, threads: usize) -> io::Result<()>;
    fn render_segment(&mut self, left: &mut [f32], right: &mut [f32]);
    fn render_segment_with_external(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        handle: &ExternalPoolHandle,
        request: impl FnMut(usize) -> bool,
    );
    /// Initial settings for a newly activated plugin, before the first block.
    fn initialize_params(&mut self, instrument: &Self::Instrument);
    fn apply_params(&mut self, instrument: &Self::Instrument);
    fn param_changed(&mut self, instrument: &Self::Instrument, index: usize);
}

/// A pedal controller's value as travel 0…1.
pub fn travel(value: u8) -> f32 {
    f32::from(value.min(127)) / 127.0
}
