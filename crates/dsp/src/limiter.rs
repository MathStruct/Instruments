//! The output safety limiter (T-111): keeps every front end's output at or below −1 dBFS.
//!
//! A piano sums all its sounding keys, so dense fortissimo playing can go several dB over full
//! scale; wherever the signal later becomes fixed-point (an interface, a 16/24-bit recording, the
//! standalone's integer output) that is cut off hard and crackles. This limiter is the last stage
//! of the output, after the gain:
//!
//! - **zero latency**: no look-ahead, so nothing to report to the host and nothing delayed live;
//! - **instant attack**: a sample that would pass the ceiling lowers the gain at once, so the
//!   output never passes it;
//! - **hold, then exponential release**: the gain stays down for [`HOLD_S`] (longer than one
//!   period of the lowest piano key, so a bass note's own waveform does not modulate it), then
//!   returns to unity with the time constant [`RELEASE_S`];
//! - **stereo-linked**: one gain for both channels keeps the stereo image;
//! - **bit-exact below the ceiling**: at unity gain the samples pass untouched;
//! - **non-finite samples become silence** and leave the gain alone.
//!
//! [`OutputLimiter::process`] never allocates, locks or blocks.

use crate::db_to_gain;

/// The ceiling in dBFS (the demos' `CEILING_DBFS`).
pub const CEILING_DB: f32 = -1.0;
/// The ceiling as a linear amplitude, `10^(-1/20)`.
pub const CEILING: f32 = 0.891_250_9;
/// How long the gain stays down after the last sample that lowered it, in seconds.
pub const HOLD_S: f64 = 0.040;
/// The time constant of the return to unity gain, in seconds.
pub const RELEASE_S: f64 = 0.100;
/// Below this distance from unity the gain snaps to exactly 1 (a step of −100 dB).
const SNAP: f32 = 1e-5;

#[derive(Clone, Debug)]
pub struct OutputLimiter {
    /// The current gain.
    gain: f32,
    /// `1 - gain`, kept separately: decaying it directly stays exact near unity, where
    /// `1 - (1 - gain) * release` in `f32` would stall short of 1.
    reduction: f32,
    hold: u32,
    hold_left: u32,
    /// Per-sample factor of the distance from unity during the release.
    release: f32,
}

impl OutputLimiter {
    /// A limiter at unity gain for `sample_rate`. Allocates nothing.
    pub fn new(sample_rate: f64) -> Self {
        let rate = sample_rate.max(1.0);
        debug_assert!((CEILING - db_to_gain(CEILING_DB)).abs() < 1e-7);
        Self {
            gain: 1.0,
            reduction: 0.0,
            hold: (HOLD_S * rate).round() as u32,
            hold_left: 0,
            release: (-1.0 / (RELEASE_S * rate)).exp() as f32,
        }
    }

    /// The current gain, 1 when the limiter is not acting.
    pub fn gain(&self) -> f32 {
        self.gain
    }

    /// Back to unity gain, without reallocating.
    pub fn reset(&mut self) {
        self.gain = 1.0;
        self.reduction = 0.0;
        self.hold_left = 0;
    }

    /// Limits both channels in place (equal lengths).
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        debug_assert_eq!(left.len(), right.len());
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if !(l.is_finite() && r.is_finite()) {
                *l = 0.0;
                *r = 0.0;
                continue;
            }
            if self.gain < 1.0 {
                if self.hold_left > 0 {
                    self.hold_left -= 1;
                } else {
                    self.reduction *= self.release;
                    if self.reduction < SNAP {
                        self.reduction = 0.0;
                    }
                    self.gain = 1.0 - self.reduction;
                }
            }
            let peak = l.abs().max(r.abs());
            if peak * self.gain > CEILING {
                self.gain = CEILING / peak;
                self.reduction = 1.0 - self.gain;
                self.hold_left = self.hold;
            }
            if self.gain < 1.0 {
                // The clamp only absorbs the rounding of `CEILING / peak * x`.
                *l = (*l * self.gain).clamp(-CEILING, CEILING);
                *r = (*r * self.gain).clamp(-CEILING, CEILING);
            }
        }
    }
}
