//! Golden vectors of a keyboard instrument: events in, the reference's output (ADR-0003).

use std::ops::RangeInclusive;

use crate::{Array, GOLDEN_FILE, GoldenSpec, Result, TensorFile, invalid};

/// Kind of a golden event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// 1: note-on with MIDI velocity in `(0, 127]`.
    NoteOn,
    /// 2: note-off.
    NoteOff,
    /// 3: sustain pedal down (travel = 1.0).
    PedalDown,
    /// 4: sustain pedal up (travel = 0.0).
    PedalUp,
    /// 5: continuous sustain pedal travel in `[0, 1]`.
    SustainTravel,
    /// 6: continuous soft (una corda) pedal travel in `[0, 1]`.
    SoftTravel,
    /// 7: sostenuto pedal (`value >= 0.5` down, `< 0.5` up).
    Sostenuto,
}

/// One golden event. Events at a sample apply before that sample's output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GoldenEvent {
    /// Sample index (0-based) at the golden rate.
    pub sample: u32,
    /// What happens.
    pub kind: EventKind,
    /// MIDI key (note events; 0 for pedal events).
    pub key: u8,
    /// MIDI velocity for note-on, pedal travel/state in `[0, 1]` for kinds 5–7, 0 otherwise.
    pub velocity: f32,
}

/// Validated golden vectors.
#[derive(Debug, Clone, PartialEq)]
pub struct GoldenVectors {
    spec: GoldenSpec,
    events: Vec<GoldenEvent>,
    output: Array<f32>,
}

const GOLDEN_TENSORS: [&str; 5] = [
    "events.sample",
    "events.kind",
    "events.key",
    "events.velocity",
    "output",
];

impl GoldenVectors {
    /// Validates the bytes of `golden.safetensors`. Notes must be within `keys` (MIDI).
    pub fn from_bytes(
        bytes: &[u8],
        spec: GoldenSpec,
        channels: usize,
        keys: RangeInclusive<u8>,
    ) -> Result<Self> {
        let file = TensorFile::parse(GOLDEN_FILE, bytes)?;
        for name in file.names() {
            if !GOLDEN_TENSORS.contains(&name) {
                return invalid!("{GOLDEN_FILE}: unexpected tensor `{name}`");
            }
        }
        let sample = file.take::<u32>("events.sample", &[None])?;
        let e = Some(sample.shape()[0]);
        let kind = file.take::<u8>("events.kind", &[e])?;
        let key = file.take::<u8>("events.key", &[e])?;
        let velocity = file.take::<f32>("events.velocity", &[e])?;
        let n = spec.samples();
        let output = file.take::<f32>("output", &[Some(n), Some(channels)])?;
        if !output.data().iter().all(|x| x.is_finite()) {
            return invalid!("{GOLDEN_FILE}: output must be finite");
        }
        let mut events = Vec::with_capacity(sample.data().len());
        for i in 0..sample.data().len() {
            let (t, kd, ky, vel) = (
                sample.data()[i],
                kind.data()[i],
                key.data()[i],
                velocity.data()[i],
            );
            let kind = match kd {
                1 => EventKind::NoteOn,
                2 => EventKind::NoteOff,
                3 => EventKind::PedalDown,
                4 => EventKind::PedalUp,
                5 => EventKind::SustainTravel,
                6 => EventKind::SoftTravel,
                7 => EventKind::Sostenuto,
                _ => return invalid!("{GOLDEN_FILE}: event {} has kind {kd}", i + 1),
            };
            if events
                .last()
                .is_some_and(|prev: &GoldenEvent| prev.sample > t)
            {
                return invalid!("{GOLDEN_FILE}: events must be in time order");
            }
            if t as usize >= n {
                return invalid!(
                    "{GOLDEN_FILE}: event {} at sample {t} is beyond the output",
                    i + 1
                );
            }
            let note = matches!(kind, EventKind::NoteOn | EventKind::NoteOff);
            if note && !keys.contains(&ky) {
                return invalid!("{GOLDEN_FILE}: event {} has key {ky}", i + 1);
            }
            if kind == EventKind::NoteOn && !(vel.is_finite() && vel > 0.0 && vel <= 127.0) {
                return invalid!("{GOLDEN_FILE}: note-on {} has velocity {vel}", i + 1);
            }
            if matches!(
                kind,
                EventKind::SustainTravel | EventKind::SoftTravel | EventKind::Sostenuto
            ) && !(vel.is_finite() && (0.0..=1.0).contains(&vel))
            {
                return invalid!(
                    "{GOLDEN_FILE}: pedal event {} has value {vel}; must be in [0, 1]",
                    i + 1
                );
            }
            events.push(GoldenEvent {
                sample: t,
                kind,
                key: ky,
                velocity: vel,
            });
        }
        Ok(Self {
            spec,
            events,
            output,
        })
    }

    /// The `[golden]` table: rate, length, tolerance, block sizes.
    pub fn spec(&self) -> &GoldenSpec {
        &self.spec
    }
    /// The events in time order.
    pub fn events(&self) -> &[GoldenEvent] {
        &self.events
    }
    /// Expected output [N, C].
    pub fn output(&self) -> &Array<f32> {
        &self.output
    }
}
