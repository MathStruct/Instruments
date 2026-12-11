//! One key's playing state (Piano 13: 88 key states, not a voice pool). Its modes' complex
//! states live in the engine's [`ModeState`](super::resonator::ModeState), in the key's span.

#[cfg(doc)]
use super::contact;

/// The state of one key besides its modes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct KeyState {
    pub active_rest_len: usize,
    pub peak_bound: f32,
    pub symp_step: u32,
    /// The key is down.
    pub held: bool,
    /// The sostenuto pedal holds this key's damper up (T-010 D3).
    pub caught: bool,
    /// The modes are computed; false once they have decayed below the activity threshold.
    pub active: bool,
    /// The sounding modes include a direct strike.
    pub struck: bool,
    /// MIDI velocity after soft-pedal scaling.
    pub strike_vel: f64,
    /// Samples elapsed since the current held strike.
    pub hold_samples: u64,
    /// The sympathetic modes can still ring on an unstruck key.
    pub symp_active: bool,
    /// Hammer contact (T-042): the next contact step (0 after a note-on).
    pub step: u32,
    /// Number of contact steps, [`contact::steps`] of `len`; `step < steps` while in contact.
    pub steps: u32,
    /// Contact length in samples, $T_c f_s$.
    pub len: f64,
}

impl KeyState {
    /// How far the damper rests on the strings, from 0 (lifted) to 1 (resting; the modes decay
    /// at the damped rates): `rest` is what the sustain pedal leaves of it (T-010 D1). A key
    /// without a damper, a held key and a key the sostenuto holds are never damped.
    pub fn damping(&self, has_damper: bool, rest: f32) -> f32 {
        if has_damper && !self.held && !self.caught {
            rest
        } else {
            0.0
        }
    }

    /// Whether the hammer is still in contact (the modes have a pending state).
    pub fn in_contact(&self) -> bool {
        self.step < self.steps
    }
}
