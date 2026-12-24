//! Alias level of each method for a steady tone, against a 16 times oversampled reference.
//!
//! The partials sit on odd bins of the analysis length. For the plain methods everything that
//! differs from the reference counts, in amplitude or phase, after allowing for the decimator's
//! response; so an alias on top of a true line counts too. First-order ADAA changes the true
//! lines itself, so there only the bins between them count: a lower bound. Everything is weighted by frequency, because the instrument's
//! output is the derivative of the flux.

use crate::maps::Family;
use core::f64::consts::{PI, TAU};

/// Analysis length in samples (a power of two).
const N: usize = 1 << 13;
const REF: usize = 16;
/// A bin counts as signal when the reference has it within 100 dB of its strongest line.
const FLOOR: f64 = 1e-5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Method {
    Plain1,
    Adaa1,
    Plain2,
    Adaa2,
    Plain4,
}

pub const METHODS: [Method; 5] = [
    Method::Plain1,
    Method::Adaa1,
    Method::Plain2,
    Method::Adaa2,
    Method::Plain4,
];

impl Method {
    fn over(self) -> usize {
        match self {
            Method::Plain1 | Method::Adaa1 => 1,
            Method::Plain2 | Method::Adaa2 => 2,
            Method::Plain4 => 4,
        }
    }

    fn adaa(self) -> bool {
        matches!(self, Method::Adaa1 | Method::Adaa2)
    }
}

/// A steady tone: the fundamental, and optionally an upper bar mode at 7.11 times its frequency.
#[derive(Debug, Clone, Copy)]
pub struct Case {
    pub fs: f64,
    pub f1: f64,
    /// Peak swing of the fundamental over the bell's width.
    pub swing: f64,
    /// Rest position over the bell's width.
    pub rest: f64,
    /// The upper mode's swing over the fundamental's.
    pub upper: f64,
    pub family: Family,
}

impl Case {
    /// Amplitude per bin of the true output, from a high-rate evaluation in `f64`.
    pub fn reference(&self) -> Vec<Bin> {
        let y: Vec<f64> = self
            .position(REF)
            .iter()
            .map(|&u| self.family.map(u))
            .collect();
        transform(&y)
    }

    /// Position in bell widths, `over` samples per output sample, one period of the analysis.
    fn position(&self, over: usize) -> Vec<f64> {
        let odd = |f: f64| 2.0 * (f * N as f64 / self.fs / 2.0).floor() + 1.0;
        let (k1, k2) = (odd(self.f1), odd(7.11 * self.f1));
        // An upper mode above Nyquist would not be synthesised.
        let upper = if k2 < N as f64 / 2.0 { self.upper } else { 0.0 };
        let n = N * over;
        (0..n)
            .map(|i| {
                let t = TAU * i as f64 / n as f64;
                self.rest + self.swing * ((k1 * t).sin() + upper * (k2 * t).sin())
            })
            .collect()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Alias {
    /// Energy of all aliases over the energy of the signal.
    pub alias_db: f64,
    /// The strongest single alias line over the energy of the signal.
    pub line_db: f64,
}

/// Real and imaginary part.
type Bin = (f64, f64);

/// The method's output for the case, in the engine's precision, at the output rate.
fn render(case: &Case, m: Method) -> Vec<f64> {
    let over = m.over();
    let u: Vec<f32> = case.position(over).iter().map(|&u| u as f32).collect();
    let mut y: Vec<f64> = (0..u.len())
        .map(|i| {
            let before = u[(i + u.len() - 1) % u.len()];
            f64::from(if m.adaa() {
                case.family.adaa(u[i], before)
            } else {
                case.family.map(u[i])
            })
        })
        .collect();
    while y.len() > N {
        y = half(&y);
    }
    y
}

/// Half the rate, with the taps of the Hammond's half-band low-pass (Blackman-windowed sinc,
/// 8 non-zero taps a side; `crates/dsp/src/half_band.rs` on its branch), on a periodic signal.
fn half(x: &[f64]) -> Vec<f64> {
    let h = taps();
    let l = x.len();
    (0..l / 2)
        .map(|i| {
            let c = 2 * i + l;
            0.5 * x[c % l]
                + (0..SIDE)
                    .map(|k| h[k] * (x[(c + 2 * k + 1) % l] + x[(c - 2 * k - 1) % l]))
                    .sum::<f64>()
        })
        .collect()
}

/// Gain of [`half`] at `w` radians per sample of its input.
fn half_gain(w: f64) -> f64 {
    let odd = taps().into_iter().enumerate();
    0.5 + odd
        .map(|(k, h)| 2.0 * h * (w * (2 * k + 1) as f64).cos())
        .sum::<f64>()
}

const SIDE: usize = 8;

fn taps() -> [f64; SIDE] {
    let mut h: [f64; SIDE] = core::array::from_fn(|k| {
        let n = (2 * k + 1) as f64;
        let u = PI * n / (2 * SIDE) as f64;
        (PI * n / 2.0).sin() / (PI * n / 2.0) * (0.42 + 0.5 * u.cos() + 0.08 * (2.0 * u).cos())
    });
    let sum: f64 = h.iter().sum();
    h.iter_mut().for_each(|x| *x *= 0.25 / sum);
    h
}

/// Compares a method with the case's [`Case::reference`].
pub fn measure(case: &Case, r: &[Bin], m: Method) -> Alias {
    let y = transform(&render(case, m));
    let size = |k: usize| r[k].0.hypot(r[k].1);
    let hz = case.fs / N as f64;
    let peak = (1..N / 2).map(size).fold(0.0, f64::max);
    let (mut signal, mut alias, mut line) = (0.0, 1e-30, 1e-30f64);
    for k in 1..N / 2 {
        let f = k as f64 * hz;
        if !(20.0..16_000.0).contains(&f) {
            continue;
        }
        signal += (f * size(k)).powi(2);
        if !m.adaa() || size(k) < FLOOR * peak {
            let w = TAU * k as f64 / N as f64;
            let gain = match m.over() {
                1 => 1.0,
                2 => half_gain(w / 2.0),
                _ => half_gain(w / 2.0) * half_gain(w / 4.0),
            };
            let a = f * f * ((y[k].0 - gain * r[k].0).powi(2) + (y[k].1 - gain * r[k].1).powi(2));
            alias += a;
            line = line.max(a);
        }
    }
    let db = |x: f64| 10.0 * (x / signal).log10();
    Alias {
        alias_db: db(alias),
        line_db: db(line),
    }
}

/// The discrete Fourier transform, normalised to the length.
pub fn transform(x: &[f64]) -> Vec<Bin> {
    let n = x.len();
    assert!(n.is_power_of_two());
    let bits = n.trailing_zeros();
    let mut a: Vec<(f64, f64)> = (0..n)
        .map(|i| (x[i.reverse_bits() >> (usize::BITS - bits)], 0.0))
        .collect();
    let mut len = 2;
    while len <= n {
        let w: Vec<(f64, f64)> = (0..len / 2)
            .map(|k| (-TAU * k as f64 / len as f64).sin_cos())
            .map(|(s, c)| (c, s))
            .collect();
        for block in a.chunks_mut(len) {
            let (lo, hi) = block.split_at_mut(len / 2);
            for ((p, q), &(c, s)) in lo.iter_mut().zip(hi).zip(&w) {
                let t = (q.0 * c - q.1 * s, q.0 * s + q.1 * c);
                *q = (p.0 - t.0, p.1 - t.1);
                *p = (p.0 + t.0, p.1 + t.1);
            }
        }
        len *= 2;
    }
    a.iter()
        .map(|(re, im)| (re / n as f64, im / n as f64))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_transform_finds_a_line() {
        let x: Vec<f64> = (0..256)
            .map(|i| (TAU * 9.0 * i as f64 / 256.0).cos())
            .collect();
        let m = transform(&x);
        assert!((m[9].0 - 0.5).abs() < 1e-12 && m[9].1.abs() < 1e-12);
        assert!(m[10].0.hypot(m[10].1) < 1e-12);
    }

    /// Found in review: here 3·f2 - f1 folds onto the upper mode's own line.
    #[test]
    fn an_alias_on_top_of_a_true_line_counts() {
        let case = Case {
            fs: 44_100.0,
            f1: 403.0 * 44_100.0 / N as f64,
            swing: 1.0,
            rest: 0.5,
            upper: 0.1,
            family: Family::Algebraic,
        };
        let a = measure(&case, &case.reference(), Method::Plain1).alias_db;
        assert!((-33.0..-29.0).contains(&a), "{a}");
    }

    #[test]
    fn a_slow_small_tone_has_no_alias_and_a_fast_wide_one_has() {
        let case = |f1, upper| Case {
            fs: 48_000.0,
            f1,
            swing: 1.0,
            rest: 0.5,
            upper,
            family: Family::Algebraic,
        };
        let level = |c: &Case, m| measure(c, &c.reference(), m).alias_db;
        assert!(level(&case(440.0, 0.0), Method::Plain1) < -90.0);
        let hard = case(2637.0, 0.1);
        let [plain, adaa, twice] =
            [Method::Plain1, Method::Adaa1, Method::Plain2].map(|m| level(&hard, m));
        assert!(plain > -40.0, "{plain}");
        assert!(
            adaa < plain - 10.0 && twice < adaa - 10.0,
            "{plain} {adaa} {twice}"
        );
    }
}
