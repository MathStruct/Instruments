//! Noise in third-octave bands: a small generator and a band-pass filter of unit output power.
//!
//! The parts of the piano's noise filterbank (T-063, T-057) that know nothing of a piano, for
//! any instrument with attack, action or wind noise. The Julia reference defines them the same.

/// Third-octave quality factor: $\sqrt{2^{1/3}}/(2^{1/3} - 1)$.
pub fn third_octave_q() -> f64 {
    let r = 2f64.powf(1.0 / 3.0);
    r.sqrt() / (r - 1.0)
}

/// One step of xorshift32 (13, 17, 5).
#[inline]
pub fn xorshift32(mut x: u32) -> u32 {
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    x
}

/// A generator state as a uniform value of unit variance: $(2x/2^{32} - 1)\sqrt 3$.
#[inline]
pub fn noise_value(x: u32) -> f64 {
    (2.0 * f64::from(x) / 4_294_967_296.0 - 1.0) * 3f64.sqrt()
}

/// The seed of channel `c` and band `b`, both 0-based; never zero.
pub fn noise_seed(c: usize, b: usize) -> u32 {
    let i = (64 * c + b + 1) as u64;
    ((0x9E37_79B9u64 * i + 0x7F4A_7C15) % (1u64 << 32)) as u32 | 1
}

/// Is a band centred on `fc` played at rate `fs`: its upper edge below 0.45 `fs`.
pub fn band_active(fc: f64, fs: f64) -> bool {
    fc * 2f64.powf(1.0 / 6.0) < 0.45 * fs
}

/// Two identical biquad band-pass sections ($b_1 = 0$, $b_2 = -b_0$) and the scale to unit
/// output power.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandFilter {
    pub b0: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
    /// Output scale for unit power from unit-variance white input.
    pub scale: f64,
}

impl BandFilter {
    /// The RBJ band-pass (constant 0 dB peak) at `fc`, its `scale` from the impulse response's
    /// energy, summed until a tenth of a second adds less than 1e-15 of it (at most 20 s).
    pub fn new(fc: f64, fs: f64) -> Self {
        let w = core::f64::consts::TAU * fc / fs;
        let alpha = w.sin() / (2.0 * third_octave_q());
        let a0 = 1.0 + alpha;
        let mut f = Self {
            b0: alpha / a0,
            b2: -alpha / a0,
            a1: -2.0 * w.cos() / a0,
            a2: (1.0 - alpha) / a0,
            scale: 1.0,
        };
        let mut st = [0.0; 4];
        let (mut e, mut chunk) = (0.0, 0.0);
        let blk = ((fs.round() as i64) / 10).max(1);
        let mut x = 1.0;
        let mut n: i64 = 0;
        while (n as f64) < 20.0 * fs {
            let y = f.step(&mut st, x);
            x = 0.0;
            e += y * y;
            chunk += y * y;
            n += 1;
            if n % blk == 0 {
                if chunk < 1e-15 * e {
                    break;
                }
                chunk = 0.0;
            }
        }
        f.scale = 1.0 / e.sqrt();
        f
    }

    /// One sample through both sections, unscaled; `st` = the two sections' states.
    #[inline]
    pub fn step(&self, st: &mut [f64; 4], x: f64) -> f64 {
        let y = self.b0 * x + st[0];
        st[0] = -self.a1 * y + st[1];
        st[1] = self.b2 * x - self.a2 * y;
        let z = self.b0 * y + st[2];
        st[2] = -self.a1 * z + st[3];
        st[3] = self.b2 * y - self.a2 * z;
        z
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// White noise through a band comes out with the power one, and its spectrum is in the band.
    #[test]
    fn a_band_of_noise_has_unit_power() {
        for (fc, fs) in [(125.0, 48_000.0), (4_000.0, 44_100.0)] {
            let filter = BandFilter::new(fc, fs);
            let (mut x, mut state, mut power) = (noise_seed(0, 3), [0.0; 4], 0.0);
            let (skip, n) = (20_000, 2_000_000);
            for i in 0..skip + n {
                x = xorshift32(x);
                let y = filter.scale * filter.step(&mut state, noise_value(x));
                if i >= skip {
                    power += y * y;
                }
            }
            let power = power / f64::from(n);
            assert!((power - 1.0).abs() < 0.1, "{fc} Hz: {power}");
        }
    }

    #[test]
    fn seeds_differ_and_a_band_needs_room_below_nyquist() {
        let mut seeds: Vec<_> = (0..2)
            .flat_map(|c| (0..30).map(move |b| noise_seed(c, b)))
            .collect();
        assert!(seeds.iter().all(|&s| s != 0));
        seeds.sort_unstable();
        seeds.dedup();
        assert_eq!(seeds.len(), 60);
        assert!(band_active(16_000.0, 48_000.0));
        assert!(!band_active(20_000.0, 48_000.0));
    }
}
