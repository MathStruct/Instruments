//! Eight keys side by side: the modes' free motion and the pickups, as plain loops over arrays
//! that the compiler turns into vector instructions.

use super::mode::{Oscillator, Pulse, Step};

/// Keys per group.
pub(super) const LANES: usize = 8;
/// Modes per key, at most (the model file's limit).
pub(super) const MODES: usize = 8;

type Lane = [f32; LANES];

/// The pickup of a key, for [`Group::fit`].
#[derive(Debug, Clone, Copy)]
pub(super) struct Pickup {
    pub rest: f64,
    pub width: f64,
    pub width_far: f64,
    pub gain: f64,
}

#[derive(Debug, Clone)]
pub(super) struct Group {
    /// Place and scaled speed of each mode.
    q: [Lane; MODES],
    w: [Lane; MODES],
    place: [Lane; MODES],
    across: [Lane; MODES],
    speed: [Lane; MODES],
    /// Speed per unit of `w` (rad/s).
    rate: [Lane; MODES],
    rest: Lane,
    near: Lane,
    far: Lane,
    gain: Lane,
}

impl Group {
    pub fn new() -> Self {
        let zero = [[0.0; LANES]; MODES];
        Self {
            q: zero,
            w: zero,
            place: zero,
            across: zero,
            speed: zero,
            rate: zero,
            rest: [0.0; LANES],
            near: [0.0; LANES],
            far: [0.0; LANES],
            gain: [0.0; LANES],
        }
    }

    pub fn fit(&mut self, l: usize, p: &Pickup) {
        self.rest[l] = p.rest as f32;
        self.near[l] = (1.0 / p.width) as f32;
        self.far[l] = (1.0 / p.width_far) as f32;
        self.gain[l] = (-3.0 * p.gain) as f32;
    }

    /// Another motion from here on; place and speed go on without a jump.
    pub fn set(&mut self, l: usize, m: usize, mode: &Oscillator, step: Step) {
        let rate = mode.w as f32;
        if self.rate[m][l] != rate {
            if rate == 0.0 {
                self.q[m][l] = 0.0;
                self.w[m][l] = 0.0;
            } else {
                self.w[m][l] *= self.rate[m][l] / rate;
            }
            self.rate[m][l] = rate;
        }
        self.place[m][l] = step.place as f32;
        self.across[m][l] = step.across as f32;
        self.speed[m][l] = step.speed as f32;
    }

    pub fn clear(&mut self, l: usize) {
        for m in 0..MODES {
            self.q[m][l] = 0.0;
            self.w[m][l] = 0.0;
        }
    }

    /// The most that key `l` can still give, if its modes met in the steepest place of the curve.
    pub fn bound(&self, l: usize) -> f32 {
        let speed: f32 = (0..MODES)
            .map(|m| self.rate[m][l] * self.q[m][l].hypot(self.w[m][l]))
            .sum();
        // The curve's steepest slope is 0.8587 per width; `gain` holds a factor of 3.
        0.2863 * self.gain[l].abs() * self.near[l].max(self.far[l]) * speed
    }

    /// Adds the keys' signals to `out` and moves on by its length. Always inlined, so that it is
    /// compiled for the vector unit of the dispatching caller.
    #[inline(always)]
    pub fn run(&mut self, modes: usize, out: &mut [f32]) {
        for o in out {
            *o += self.sample(modes);
        }
    }

    /// As [`Self::run`] while hammers touch. `left` is told each key whose hammer leaves.
    #[inline(always)]
    pub fn run_driven(
        &mut self,
        modes: usize,
        out: &mut [f32],
        pulses: &mut [Option<Pulse<MODES>>],
        mut left: impl FnMut(&mut Self, usize),
    ) {
        for o in out {
            *o += self.sample(modes);
            for (l, slot) in pulses.iter_mut().enumerate() {
                let Some(pulse) = slot else { continue };
                let touches = pulse.push(|m, q, w| {
                    self.q[m][l] += q as f32;
                    self.w[m][l] += w as f32;
                });
                if !touches {
                    *slot = None;
                    left(self, l);
                }
            }
        }
    }

    /// The sum of the keys' signals now; then one step of the free motion.
    #[inline(always)]
    fn sample(&mut self, modes: usize) -> f32 {
        let mut x = [0.0; LANES];
        let mut v = [0.0; LANES];
        for m in 0..modes.min(MODES) {
            let (q, w, rate) = (self.q[m], self.w[m], self.rate[m]);
            let (place, across, speed) = (self.place[m], self.across[m], self.speed[m]);
            for l in 0..LANES {
                x[l] += q[l];
                v[l] += rate[l] * w[l];
            }
            for l in 0..LANES {
                self.q[m][l] = q[l] + (place[l] * q[l] + across[l] * w[l]);
            }
            for l in 0..LANES {
                self.w[m][l] = w[l] + (speed[l] * w[l] - across[l] * q[l]);
            }
        }
        // d/dt (1 + u²)^(-3/2) = -3 u u' (1 + u²)^(-5/2)
        let mut y = [0.0; LANES];
        let (rest, near, far, gain) = (self.rest, self.near, self.far, self.gain);
        for l in 0..LANES {
            let d = x[l] - rest[l];
            let per = if d > 0.0 { far[l] } else { near[l] };
            // Far out the curve is flat; without the limit its powers would leave `f32`.
            let u = (d * per).clamp(-1e6, 1e6);
            let s = 1.0 + u * u;
            y[l] = gain[l] * per * u * v[l] / (s * s * s.sqrt());
        }
        // In pairs: one after the other, each addition would wait for the last.
        let half: [f32; 4] = core::array::from_fn(|l| y[l] + y[l + 4]);
        (half[0] + half[2]) + (half[1] + half[3])
    }
}
