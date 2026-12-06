//! **Placeholder sound** until the piano engine lands (T-008): one sine per key with a short
//! attack and release. It exists to exercise the whole chain — events, sample-accurate timing,
//! gain smoothing, the plugin and its GUI — and will be replaced, not extended.
//!
//! Like the planned piano engine it keeps **one state per key** instead of a voice pool
//! (see Piano 13): a key that is struck again continues from its current state.

use crate::{Event, Processor, key_to_hz};

const KEYS: usize = 128;
/// Attack and release time constants in seconds.
const ATTACK_S: f32 = 0.005;
const RELEASE_S: f32 = 0.150;
/// Gain smoothing time constant in seconds.
const GAIN_SMOOTH_S: f32 = 0.020;
/// Below this envelope level a released key is considered silent.
const SILENCE: f32 = 1e-5;
/// Headroom so that several keys at full velocity don't clip.
const VOICE_LEVEL: f32 = 0.15;

#[derive(Debug, Clone, Copy, Default)]
struct KeyState {
    phase: f32,
    phase_inc: f32,
    env: f32,
    target: f32,
    held: bool,
    active: bool,
}

/// One sine oscillator per MIDI key, mixed to stereo. See the module docs: a placeholder.
#[derive(Debug, Clone)]
pub struct SineVoices {
    sample_rate: f32,
    keys: [KeyState; KEYS],
    attack_coef: f32,
    release_coef: f32,
    gain: f32,
    gain_target: f32,
    gain_coef: f32,
}

impl Default for SineVoices {
    fn default() -> Self {
        let mut s = Self {
            sample_rate: 48_000.0,
            keys: [KeyState::default(); KEYS],
            attack_coef: 0.0,
            release_coef: 0.0,
            gain: 1.0,
            gain_target: 1.0,
            gain_coef: 0.0,
        };
        s.prepare(48_000.0, 0);
        s
    }
}

/// One-pole smoothing coefficient for time constant `tau` seconds.
fn coef(tau: f32, sample_rate: f32) -> f32 {
    1.0 - (-1.0 / (tau * sample_rate)).exp()
}

impl Processor for SineVoices {
    fn prepare(&mut self, sample_rate: f64, _max_block: usize) {
        self.sample_rate = sample_rate as f32;
        self.attack_coef = coef(ATTACK_S, self.sample_rate);
        self.release_coef = coef(RELEASE_S, self.sample_rate);
        self.gain_coef = coef(GAIN_SMOOTH_S, self.sample_rate);
        self.reset();
    }

    fn reset(&mut self) {
        self.keys = [KeyState::default(); KEYS];
        self.gain = self.gain_target;
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::NoteOn { key, velocity } => {
                let k = &mut self.keys[(key as usize).min(KEYS - 1)];
                // A note-on without velocity is a note-off, as in MIDI (a host converting
                // MIDI sends 0x90 with data2 0); it must not keep the key active forever.
                if velocity <= 0.0 {
                    k.held = false;
                    k.target = 0.0;
                    return;
                }
                // Restrike continues from the current phase and level (one state per key).
                k.phase_inc = key_to_hz(key) / self.sample_rate;
                k.target = velocity.clamp(0.0, 1.0) * VOICE_LEVEL;
                k.held = true;
                k.active = true;
            }
            Event::NoteOff { key } => {
                let k = &mut self.keys[(key as usize).min(KEYS - 1)];
                k.held = false;
                k.target = 0.0;
            }
            Event::AllNotesOff => {
                for k in &mut self.keys {
                    k.held = false;
                    k.target = 0.0;
                }
            }
            Event::Gain(g) => self.gain_target = g.max(0.0),
            // the placeholder has no dampers
            Event::Sustain(_) | Event::Sostenuto(_) | Event::Soft(_) => {}
        }
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        debug_assert_eq!(left.len(), right.len());
        left.fill(0.0);

        for k in self.keys.iter_mut().filter(|k| k.active) {
            let env_coef = if k.held {
                self.attack_coef
            } else {
                self.release_coef
            };
            for out in left.iter_mut() {
                k.env += (k.target - k.env) * env_coef;
                *out += k.env * (core::f32::consts::TAU * k.phase).sin();
                k.phase += k.phase_inc;
                if k.phase >= 1.0 {
                    k.phase -= 1.0;
                }
            }
            if !k.held && k.env < SILENCE {
                *k = KeyState::default();
            }
        }

        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            self.gain += (self.gain_target - self.gain) * self.gain_coef;
            *l *= self.gain;
            *r = *l;
        }
    }

    fn is_active(&self) -> bool {
        self.keys.iter().any(|k| k.active)
    }
}
