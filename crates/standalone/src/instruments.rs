use instruments_combo_organ::instrument::{Combo, DrawbarCombo, Kind, TabCombo};
use instruments_instrument::{Instrument, InstrumentInfo};
use instruments_piano::Piano;
use instruments_pipe_organ::{PipeOrgan, keys::Division};
use instruments_tonewheel_organ::{Keyboard, Tonewheel};

#[derive(Clone, Copy)]
pub enum InstrumentChoice {
    Piano,
    PipeOrgan,
    Tonewheel,
    DrawbarCombo,
    TabCombo,
}

impl InstrumentChoice {
    pub const DEFAULT: Self = Self::Piano;
    const KNOWN: &[Self] = &[
        Self::Piano,
        Self::PipeOrgan,
        Self::Tonewheel,
        Self::DrawbarCombo,
        Self::TabCombo,
    ];

    pub fn from_id(id: &str) -> Result<Self, String> {
        Self::KNOWN
            .iter()
            .copied()
            .find(|choice| choice.info().id == id)
            .ok_or_else(|| {
                let known = Self::KNOWN
                    .iter()
                    .map(|choice| choice.info().id)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("Unknown instrument {id:?}. Known instruments: {known}")
            })
    }

    pub const fn info(self) -> InstrumentInfo {
        match self {
            Self::Piano => Piano::INFO,
            Self::PipeOrgan => PipeOrgan::INFO,
            Self::Tonewheel => Tonewheel::INFO,
            Self::DrawbarCombo => DrawbarCombo::INFO,
            Self::TabCombo => TabCombo::INFO,
        }
    }
}

use crate::RemoteTelemetry;
use instruments_piano::{model_file::KEYS, params::*};
use instruments_remote_protocol::{NoteEditWire, PianoInit, StringEditWire};
use std::sync::atomic::Ordering::Relaxed;

pub trait RemoteInstrument: Instrument {
    /// Whether the web remote and the window can show this instrument. Both draw the piano's
    /// editor so far (O-008).
    const HAS_REMOTE: bool = true;
    fn title(&self) -> String;
    fn piano_init(&self) -> Option<PianoInit>;
    fn physical_values(
        &self,
        _note: u8,
    ) -> Option<instruments_piano::dsp::readouts::PhysicalValues> {
        None
    }
    fn apply_note_edits(&self, edits: &[NoteEditWire]) -> Result<(), String>;
    fn apply_string_edits(&self, edits: &[StringEditWire]) -> Result<(), String>;
    fn publish_telemetry(&self, engine: &Self::Engine, telemetry: &RemoteTelemetry);
}
impl RemoteInstrument for Piano {
    fn physical_values(
        &self,
        note: u8,
    ) -> Option<instruments_piano::dsp::readouts::PhysicalValues> {
        Piano::physical_values(self, note)
    }

    fn title(&self) -> String {
        format!("Piano · {}", self.active_model().display_name)
    }
    fn piano_init(&self) -> Option<PianoInit> {
        let params = self.params();
        let mts = params.recompute.external().filter(|s| s.has_master());
        let scala = params.scala.view();
        let model = self.model();
        let mut undamped = [0; 2];
        for i in 0..KEYS {
            if model.has_damper().at(&[i]) == 0 {
                undamped[i / 64] |= 1 << (i % 64);
            }
        }
        Some(PianoInit {
            undamped,
            string_counts: string_counts(&model).map(Vec::from),
            note_edits: note_records(&params.recompute.note_edits())
                .into_iter()
                .map(|r| NoteEditWire {
                    note: r.midi,
                    field: r.field.into(),
                    value: r.value,
                })
                .collect(),
            string_edits: string_records(&params.recompute.string_edits())
                .into_iter()
                .map(|r| StringEditWire {
                    note: r.midi,
                    string: r.string,
                    field: r.field.into(),
                    value: r.value,
                })
                .collect(),
            mts_has_master: mts.is_some(),
            mts_scale_name: mts.and_then(|m| m.scale_name()),
            scala_name: scala.files.map(|f| f.scl_name),
            scala_description: scala.description,
            scala_has_mapping: scala.has_mapping,
        })
    }
    fn apply_note_edits(&self, edits: &[NoteEditWire]) -> Result<(), String> {
        if edits.len() > EDIT_LIMITS.note_records.into() {
            return Err("Too many note edits".into());
        }
        let records = edits
            .iter()
            .map(|e| {
                if !e.value.is_finite() {
                    return Err("Non-finite edit value".into());
                }
                Ok(instruments_params::NoteRecord {
                    midi: e.note,
                    field: u16::try_from(e.field).map_err(|_| "Invalid field")?,
                    value: e.value,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let (values, dropped) = note_edits_from(&records);
        if dropped != 0 {
            return Err("Invalid note edit".into());
        }
        self.params().recompute.set_note_edits(&values);
        Ok(())
    }
    fn apply_string_edits(&self, edits: &[StringEditWire]) -> Result<(), String> {
        if edits.len() > EDIT_LIMITS.string_records.into() {
            return Err("Too many string edits".into());
        }
        let records = edits
            .iter()
            .map(|e| {
                if !e.value.is_finite() {
                    return Err("Non-finite edit value".into());
                }
                Ok(instruments_params::StringRecord {
                    midi: e.note,
                    string: e.string,
                    field: u16::try_from(e.field).map_err(|_| "Invalid field")?,
                    value: e.value,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let (values, dropped) = string_edits_from(&records, string_counts(&self.model()).as_ref());
        if dropped != 0 {
            return Err("Invalid string edit".into());
        }
        self.params().recompute.set_string_edits(&values);
        Ok(())
    }
    fn publish_telemetry(&self, engine: &Self::Engine, t: &RemoteTelemetry) {
        let (mut held, mut sounding) = ([0u64; 2], [0u64; 2]);
        for (i, k) in engine.key_states().enumerate() {
            held[i / 64] |= u64::from(k.held) << (i % 64);
            sounding[i / 64] |= u64::from(k.sounding) << (i % 64);
        }
        for i in 0..2 {
            t.held[i].store(held[i], Relaxed);
            t.sounding[i].store(sounding[i], Relaxed);
        }
        let p = engine.pedals();
        let percent = |v: f32| (v.clamp(0., 1.) * 100.).round() as u8;
        t.sustain.store(percent(p.sustain), Relaxed);
        t.soft.store(percent(p.soft), Relaxed);
        t.sostenuto.store(p.sostenuto, Relaxed);
    }
}

impl RemoteInstrument for PipeOrgan {
    const HAS_REMOTE: bool = false;

    fn title(&self) -> String {
        format!("Pipe Organ · {}", self.active_model().display_name)
    }
    fn piano_init(&self) -> Option<PianoInit> {
        None
    }
    fn apply_note_edits(&self, _edits: &[NoteEditWire]) -> Result<(), String> {
        Err("The organ has no note edits".into())
    }
    fn apply_string_edits(&self, _edits: &[StringEditWire]) -> Result<(), String> {
        Err("The organ has no strings".into())
    }
    /// The remote shows one keyboard: the Great's, in the piano's order (A0 first).
    fn publish_telemetry(&self, engine: &Self::Engine, t: &RemoteTelemetry) {
        let first = u32::from(instruments_pipe_organ::keys::FIRST_MIDI - 21);
        let great = u128::from(engine.held_keys(Division::Great)) << first;
        for (i, word) in [great as u64, (great >> 64) as u64].into_iter().enumerate() {
            t.held[i].store(word, Relaxed);
            t.sounding[i].store(word, Relaxed);
        }
    }
}

/// Shows `keys` (bit 0 = MIDI key `first`) on the remote's one keyboard, which begins at A0.
fn show_keys(t: &RemoteTelemetry, keys: u128, first: u8) {
    let shown = match first.checked_sub(21) {
        Some(up) => keys << up,
        None => keys >> (21 - first),
    };
    for (i, word) in [shown as u64, (shown >> 64) as u64].into_iter().enumerate() {
        t.held[i].store(word, Relaxed);
        t.sounding[i].store(word, Relaxed);
    }
}

impl RemoteInstrument for Tonewheel {
    const HAS_REMOTE: bool = false;

    fn title(&self) -> String {
        Self::INFO.name.into()
    }
    fn piano_init(&self) -> Option<PianoInit> {
        None
    }
    fn apply_note_edits(&self, _edits: &[NoteEditWire]) -> Result<(), String> {
        Err("The organ has no note edits".into())
    }
    fn apply_string_edits(&self, _edits: &[StringEditWire]) -> Result<(), String> {
        Err("The organ has no strings".into())
    }
    /// The remote shows one keyboard: the upper manual.
    fn publish_telemetry(&self, engine: &Self::Engine, t: &RemoteTelemetry) {
        let upper = u128::from(engine.held_keys(Keyboard::Upper));
        show_keys(t, upper, instruments_tonewheel_organ::keys::FIRST_MIDI);
    }
}

impl<K: Kind> RemoteInstrument for Combo<K> {
    const HAS_REMOTE: bool = false;

    fn title(&self) -> String {
        Self::INFO.name.into()
    }
    fn piano_init(&self) -> Option<PianoInit> {
        None
    }
    fn apply_note_edits(&self, _edits: &[NoteEditWire]) -> Result<(), String> {
        Err("The organ has no note edits".into())
    }
    fn apply_string_edits(&self, _edits: &[StringEditWire]) -> Result<(), String> {
        Err("The organ has no strings".into())
    }
    fn publish_telemetry(&self, engine: &Self::Engine, t: &RemoteTelemetry) {
        show_keys(t, engine.held_keys(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_instrument_is_found_by_its_own_id() {
        let mut ids: Vec<_> = InstrumentChoice::KNOWN
            .iter()
            .map(|choice| choice.info().id)
            .collect();
        for id in &ids {
            assert_eq!(InstrumentChoice::from_id(id).unwrap().info().id, *id);
        }
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), InstrumentChoice::KNOWN.len());
        let unknown = InstrumentChoice::from_id("kazoo").err().unwrap();
        assert!(ids.iter().all(|id| unknown.contains(id)), "{unknown}");
    }
}
