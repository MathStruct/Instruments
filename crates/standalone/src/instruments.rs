use instruments_combo_organ::instrument::{Combo, DrawbarCombo, Kind, TabCombo};
use instruments_electric_piano::ElectricPiano;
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
    ElectricPiano,
}

impl InstrumentChoice {
    pub const DEFAULT: Self = Self::Piano;
    pub const KNOWN: &[Self] = &[
        Self::Piano,
        Self::PipeOrgan,
        Self::Tonewheel,
        Self::DrawbarCombo,
        Self::TabCombo,
        Self::ElectricPiano,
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
            Self::ElectricPiano => ElectricPiano::INFO,
        }
    }
}

use crate::RemoteTelemetry;
use instruments_piano::{model_file::KEYS, params::*};
use instruments_remote_protocol::{KeySet, NoteEditWire, PianoInit, StringEditWire};
use std::sync::atomic::Ordering::Relaxed;

pub trait RemoteInstrument: Instrument {
    fn title(&self) -> String;
    /// What only the piano's editor needs.
    fn piano_init(&self) -> Option<PianoInit> {
        None
    }
    fn physical_values(
        &self,
        _note: u8,
    ) -> Option<instruments_piano::dsp::readouts::PhysicalValues> {
        None
    }
    fn apply_note_edits(&self, _edits: &[NoteEditWire]) -> Result<(), String> {
        Err("This instrument has no note edits".into())
    }
    fn apply_string_edits(&self, _edits: &[StringEditWire]) -> Result<(), String> {
        Err("This instrument has no string edits".into())
    }
    /// Called on the audio thread once per block: the keys and pedals the remote shows. Keys
    /// are bits by key code, as [`Instrument::route_key`] returns them.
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
        const A0: usize = 21;
        let (mut held, mut sounding) = (KeySet::default(), KeySet::default());
        for (key, k) in (A0..).zip(engine.key_states()) {
            held[key / 64] |= u64::from(k.held) << (key % 64);
            sounding[key / 64] |= u64::from(k.sounding) << (key % 64);
        }
        t.publish_keys(held, sounding);
        let p = engine.pedals();
        let percent = |v: f32| (v.clamp(0., 1.) * 100.).round() as u8;
        t.sustain.store(percent(p.sustain), Relaxed);
        t.soft.store(percent(p.soft), Relaxed);
        t.sostenuto.store(p.sostenuto, Relaxed);
    }
}

impl RemoteInstrument for PipeOrgan {
    fn title(&self) -> String {
        format!("Pipe Organ · {}", self.active_model().display_name)
    }
    fn publish_telemetry(&self, engine: &Self::Engine, t: &RemoteTelemetry) {
        let held = Division::codes(|division| engine.held_keys(division));
        t.publish_keys(held, held);
    }
}

impl RemoteInstrument for Tonewheel {
    fn title(&self) -> String {
        Self::INFO.name.into()
    }
    fn publish_telemetry(&self, engine: &Self::Engine, t: &RemoteTelemetry) {
        let held = Keyboard::codes(|keyboard| engine.held_keys(keyboard));
        t.publish_keys(held, held);
        t.publish_rotors(engine.rotary_speeds().map(|hz| hz as f32));
    }
}

impl<K: Kind> RemoteInstrument for Combo<K> {
    fn title(&self) -> String {
        Self::INFO.name.into()
    }
    fn publish_telemetry(&self, engine: &Self::Engine, t: &RemoteTelemetry) {
        let keys = engine.held_keys();
        let held = [keys as u64, (keys >> 64) as u64, 0, 0];
        t.publish_keys(held, held);
    }
}

impl RemoteInstrument for ElectricPiano {
    fn title(&self) -> String {
        Self::title(self)
    }
    fn publish_telemetry(&self, engine: &Self::Engine, t: &RemoteTelemetry) {
        let set = |keys: u128| [keys as u64, (keys >> 64) as u64, 0, 0];
        t.publish_keys(set(engine.held_keys()), set(engine.sounding_keys()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key on the remote's screen plays the key it shows, and nothing else.
    fn keys_lead_back<I: Instrument>(expected: usize) {
        let instrument = I::new().unwrap();
        let keys = (0..=255u8).filter_map(|code| Some((code, instrument.midi_address(code)?)));
        let mut count = 0;
        for (code, (channel, key)) in keys {
            assert_eq!(instrument.route_key(channel, key, 0), Some(code));
            count += 1;
        }
        assert_eq!(count, expected, "{}", I::INFO.id);
    }

    #[test]
    fn key_codes_and_midi_agree() {
        keys_lead_back::<PipeOrgan>(56 + 56 + 30);
        keys_lead_back::<Tonewheel>(61 + 61 + 25);
        keys_lead_back::<DrawbarCombo>(49);
        keys_lead_back::<TabCombo>(49 + 12);
        keys_lead_back::<ElectricPiano>(73);
    }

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
