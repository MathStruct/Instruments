//! Audio-to-editor telemetry. Separate atomics may show adjacent blocks on a single frame.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};

use crate::PianoEngine;
use crate::model_file::{KEYS, PianoModelV8};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct KeyBits([u64; 2]);

impl KeyBits {
    fn insert_if(&mut self, index: usize, active: bool) {
        self.0[index / 64] |= u64::from(active) << (index % 64);
    }

    pub(crate) fn contains(self, index: usize) -> bool {
        self.0[index / 64] & (1 << (index % 64)) != 0
    }

    pub(crate) fn is_empty(self) -> bool {
        self.0 == [0; 2]
    }

    fn store(self, words: &[AtomicU64; 2]) {
        for (word, bits) in words.iter().zip(self.0) {
            word.store(bits, Relaxed);
        }
    }

    fn load(words: &[AtomicU64; 2]) -> Self {
        Self(words.each_ref().map(|word| word.load(Relaxed)))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct KeySnapshot {
    pub(crate) held: KeyBits,
    pub(crate) sounding: KeyBits,
    pub(crate) undamped: KeyBits,
    pub(crate) pedals: PedalView,
}

impl KeySnapshot {
    pub(super) fn is_active(&self) -> bool {
        !self.held.is_empty() || !self.sounding.is_empty()
    }
}

/// The pedals for display (T-010 D6): sustain and soft travel in whole percent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PedalView {
    pub(crate) sustain: u8,
    pub(crate) sostenuto: bool,
    pub(crate) soft: u8,
}

/// A pedal travel 0…1 in whole percent.
fn percent(travel: f32) -> u8 {
    (travel.clamp(0.0, 1.0) * 100.0).round() as u8
}

#[derive(Default)]
pub(crate) struct EngineView {
    held: [AtomicU64; 2],
    sounding: [AtomicU64; 2],
    undamped: [AtomicU64; 2],
    sustain: AtomicU8,
    sostenuto: AtomicBool,
    soft: AtomicU8,
}

impl EngineView {
    pub(crate) fn new(model: &PianoModelV8) -> Self {
        let view = Self::default();
        let mut undamped = KeyBits::default();
        for index in 0..KEYS {
            undamped.insert_if(index, model.has_damper().at(&[index]) == 0);
        }
        undamped.store(&view.undamped);
        view
    }

    pub(crate) fn publish_keys(&self, engine: &PianoEngine) {
        let mut held = KeyBits::default();
        let mut sounding = KeyBits::default();
        let mut undamped = KeyBits::default();
        for (index, key) in engine.key_states().enumerate() {
            held.insert_if(index, key.held);
            sounding.insert_if(index, key.sounding);
            undamped.insert_if(index, key.undamped);
        }
        held.store(&self.held);
        sounding.store(&self.sounding);
        undamped.store(&self.undamped);
        let pedals = engine.pedals();
        self.sustain.store(percent(pedals.sustain), Relaxed);
        self.sostenuto.store(pedals.sostenuto, Relaxed);
        self.soft.store(percent(pedals.soft), Relaxed);
    }

    pub(crate) fn keys(&self) -> KeySnapshot {
        KeySnapshot {
            held: KeyBits::load(&self.held),
            sounding: KeyBits::load(&self.sounding),
            undamped: KeyBits::load(&self.undamped),
            pedals: PedalView {
                sustain: self.sustain.load(Relaxed),
                sostenuto: self.sostenuto.load(Relaxed),
                soft: self.soft.load(Relaxed),
            },
        }
    }
}

#[cfg(test)]
mod tests;
