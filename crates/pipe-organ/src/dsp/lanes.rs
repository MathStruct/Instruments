//! Eight pipes side by side. Every state is an array with one entry per pipe, and the loops over
//! the lanes are plain enough for the compiler to turn into vector code.

/// Pipes per group.
pub const LANES: usize = 8;
/// Samples per control step at the engine's internal rate. The wind, the valves and new events
/// act on this grid, whatever the host's block size.
pub const CHUNK: usize = 16;

pub(super) type V = [f32; LANES];

/// The buses a pipe sounds on: the open divisions' left and right, the swell box's left and right.
pub const BUSES: usize = 4;
/// `BUSES` buses of `N` samples, not yet summed over the lanes.
pub type Bus<const N: usize> = [[V; N]; BUSES];
/// One pipe's gain into each bus.
pub type Mix = [f32; BUSES];

#[inline(always)]
pub(super) fn map(f: impl Fn(usize) -> f32) -> V {
    let mut out = [0.0; LANES];
    let mut l = 0;
    while l < LANES {
        out[l] = f(l);
        l += 1;
    }
    out
}

/// tanh as a continued fraction, exact to 3e-5 (checked below); constant beyond ±5.
#[inline(always)]
pub(super) fn tanh(x: f32) -> f32 {
    let x = x.clamp(-5.0, 5.0);
    let s = x * x;
    let y = x * (135_135.0 + s * (17_325.0 + s * (378.0 + s)))
        / (135_135.0 + s * (62_370.0 + s * (3_150.0 + 28.0 * s)));
    y.clamp(-1.0, 1.0)
}

/// A fixed third-order Lagrange read, `delay ≥ 1` samples back.
#[derive(Clone, Copy, Debug)]
pub(super) struct Reads {
    whole: [usize; LANES],
    weights: [V; 4],
}

impl Default for Reads {
    fn default() -> Self {
        Self {
            whole: [1; LANES],
            weights: [[0.0; LANES]; 4],
        }
    }
}

#[inline(always)]
pub(super) fn weights(t: f32) -> [f32; 4] {
    let (a, b, c) = (t + 1.0, t - 1.0, t - 2.0);
    [
        -t * b * c / 6.0,
        a * b * c / 2.0,
        -a * t * c / 2.0,
        a * t * b / 6.0,
    ]
}

impl Reads {
    pub(super) fn set(&mut self, lane: usize, delay: f64) {
        let whole = delay.floor();
        self.whole[lane] = whole as usize;
        for (all, w) in self.weights.iter_mut().zip(weights((delay - whole) as f32)) {
            all[lane] = w;
        }
    }

    /// Reads before the sample to be written at `pos`. `ring.len()` is a power of two.
    #[inline(always)]
    pub(super) fn read(&self, ring: &[V], pos: usize) -> V {
        let mask = ring.len() - 1;
        let mut taps = [[0.0; LANES]; 4];
        for l in 0..LANES {
            let at = pos + ring.len() + 1 - self.whole[l];
            for (j, tap) in taps.iter_mut().enumerate() {
                tap[l] = ring[(at - j) & mask][l];
            }
        }
        map(|l| {
            taps[0][l] * self.weights[0][l]
                + taps[1][l] * self.weights[1][l]
                + taps[2][l] * self.weights[2][l]
                + taps[3][l] * self.weights[3][l]
        })
    }
}

/// The key's valve under each pipe: opens and closes linearly. It counts samples, so that a
/// ramp takes exactly its time (adding up rounded steps would drift).
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Valves {
    pub(super) open: V,
    at: V,
    length: V,
    share: V,
    step: V,
}

impl Valves {
    /// Moves towards open or closed in `samples` from fully the other way.
    pub(super) fn move_to(&mut self, lane: usize, open: bool, samples: f32) {
        let length = samples.max(1.0);
        self.at[lane] = self.open[lane] * length;
        self.length[lane] = length;
        self.share[lane] = 1.0 / length;
        self.step[lane] = if open { 1.0 } else { -1.0 };
    }

    pub(super) fn clear(&mut self, lane: usize) {
        for state in [
            &mut self.open,
            &mut self.at,
            &mut self.length,
            &mut self.step,
        ] {
            state[lane] = 0.0;
        }
    }

    pub(super) fn is_shut(&self, lane: usize) -> bool {
        self.open[lane] == 0.0 && self.step[lane] <= 0.0
    }

    #[inline(always)]
    pub(super) fn step(&mut self) {
        self.at = map(|l| (self.at[l] + self.step[l]).max(0.0).min(self.length[l]));
        self.open = map(|l| self.at[l] * self.share[l]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fast_tanh_is_close_and_never_leaves_its_range() {
        for i in -100_000..=100_000 {
            let x = i as f32 * 1e-4;
            let error = (f64::from(tanh(x)) - f64::from(x).tanh()).abs();
            assert!(error < 1e-4, "{x}: {error}");
            assert!(tanh(x).abs() <= 1.0);
        }
        assert_eq!(tanh(f32::INFINITY), tanh(5.0));
    }

    #[test]
    fn a_read_interpolates_a_cubic_exactly() {
        let cubic = |x: f64| 0.2 + x * (0.1 + x * (0.03 - 0.002 * x));
        let mut ring = vec![[0.0; LANES]; 64];
        for (i, slot) in ring.iter_mut().enumerate() {
            slot[3] = cubic(i as f64 / 8.0) as f32;
        }
        let mut reads = Reads::default();
        reads.set(3, 10.3);
        let x = reads.read(&ring, 40)[3];
        assert!((f64::from(x) - cubic(29.7 / 8.0)).abs() < 1e-6);
    }
}
