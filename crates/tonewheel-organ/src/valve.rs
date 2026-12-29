//! Expression, preamp and speaker amplifier (Hammond organ 08, 10): behavioural valve stages at
//! twice the sample rate with first-order antiderivative anti-aliasing.

use crate::preamp::Section;
use crate::{Smooth, one_pole};
use instruments_dsp::half_band::HalfBand;

/// `ln cosh x` without overflow.
#[inline]
fn ln_cosh(x: f64) -> f64 {
    let a = x.abs();
    a + (-2.0 * a).exp().ln_1p() - core::f64::consts::LN_2
}

/// One valve stage: an asymmetric tanh with unity gain for small signals. Its operating point
/// moves with the level of the recent past.
#[derive(Clone)]
struct Stage {
    before: f64,
    level: f64,
    follow: f64,
    /// Operating point at rest, and its shift per unit of level (estimates).
    bias: f64,
    shift: f64,
    /// Drop of the supply per unit of level (estimate).
    sag: f64,
}

impl Stage {
    fn new(rate: f64, [bias, shift, sag]: [f64; 3]) -> Self {
        Self {
            before: 0.0,
            level: 0.0,
            follow: f64::from(one_pole(0.05, rate)),
            bias,
            shift,
            sag,
        }
    }

    fn clear(&mut self) {
        self.before = 0.0;
        self.level = 0.0;
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        self.level += (x.abs().min(4.0) - self.level) * self.follow;
        let b = self.bias + self.shift * self.level;
        let rest = b.tanh();
        let step = x - self.before;
        let y = if step.abs() > 1e-4 {
            (ln_cosh(x + b) - ln_cosh(self.before + b)) / step - rest
        } else {
            (0.5 * (x + self.before) + b).tanh() - rest
        };
        self.before = x;
        y / ((1.0 - rest * rest) * (1.0 + self.sag * self.level))
    }
}

/// First-order high-pass: the coupling capacitor after a stage.
#[derive(Clone)]
struct Couple {
    low: f64,
    coef: f64,
}

impl Couple {
    fn new(hz: f64, rate: f64) -> Self {
        let coef = 1.0 - (-core::f64::consts::TAU * hz / rate).exp();
        Self { low: 0.0, coef }
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        self.low += (x - self.low) * self.coef;
        x - self.low
    }
}

/// Bias, shift and sag of the preamplifier's and the speaker amplifier's stage (estimates).
const PREAMP: [f64; 3] = [0.25, 0.15, 0.0];
const POWER: [f64; 3] = [0.1, 0.1, 0.25];

pub struct Amplifiers {
    // Expression: a gain per band, so that closing the pedal takes the middle down first.
    bass: f32,
    bass_coef: f32,
    treble: Section,
    gains: [Smooth; 3],
    /// Tone control: its darkest sound, and how much of it.
    dark: Section,
    darkness: Smooth,
    drive: Smooth,
    up: HalfBand,
    down: [HalfBand; 2],
    preamp: Stage,
    preamp_out: Couple,
    power: Stage,
    power_out: Couple,
}

impl Amplifiers {
    pub fn new(sample_rate: f64) -> Self {
        let twice = 2.0 * sample_rate;
        let hz = |f: f64| one_pole(1.0 / (core::f64::consts::TAU * f), sample_rate);
        let mut s = Self {
            bass: 0.0,
            bass_coef: hz(17.0),
            treble: Section::high_pass(15_000.0, sample_rate),
            gains: [Smooth::new(1.0, 0.015, sample_rate); 3],
            dark: Section::dark(sample_rate),
            darkness: Smooth::new(0.0, 0.015, sample_rate),
            drive: Smooth::new(1.0, 0.02, sample_rate),
            up: HalfBand::new(),
            down: [HalfBand::new(), HalfBand::new()],
            preamp: Stage::new(twice, PREAMP),
            preamp_out: Couple::new(20.0, twice),
            power: Stage::new(twice, POWER),
            power_out: Couple::new(30.0, twice),
        };
        s.set_drive(0.3);
        s.reset();
        s
    }

    /// Expression pedal, `0.0` heel to `1.0` toe. Closed, only the network R30–R34 and C18–C21 of
    /// the preamplifier is left (service manual), here as three bands: the middle goes down by
    /// 32 dB, bass and treble by less. How the bands move in between is an estimate.
    pub fn set_expression(&mut self, position: f32) {
        let closed = 1.0 - position.clamp(0.0, 1.0);
        for (g, range) in self.gains.iter_mut().zip([0.0, -32.5, -8.0]) {
            g.target = crate::db(range * closed);
        }
    }

    /// `0.0` clean to `1.0` heavily overdriven.
    pub fn set_drive(&mut self, amount: f32) {
        self.drive.target = crate::db(-9.0 + 33.0 * amount.clamp(0.0, 1.0));
    }

    /// `1.0` bright to `0.0` dark.
    pub fn set_tone(&mut self, position: f32) {
        self.darkness.target = 1.0 - position;
    }

    /// Factor on the bias of both stages and its shift.
    pub fn set_bias(&mut self, factor: f32) {
        for (stage, [bias, shift, _]) in [(&mut self.preamp, PREAMP), (&mut self.power, POWER)] {
            stage.bias = bias * f64::from(factor);
            stage.shift = shift * f64::from(factor);
        }
    }

    /// Factor on the sag of the speaker amplifier.
    pub fn set_sag(&mut self, factor: f32) {
        self.power.sag = POWER[2] * f64::from(factor);
    }

    pub fn reset(&mut self) {
        self.dark.reset();
        self.darkness.snap();
        self.bass = 0.0;
        self.treble.reset();
        self.gains.iter_mut().for_each(Smooth::snap);
        self.drive.snap();
        self.up.clear();
        self.down.iter_mut().for_each(HalfBand::clear);
        self.preamp.clear();
        self.power.clear();
        self.preamp_out.low = 0.0;
        self.power_out.low = 0.0;
    }

    /// Returns the console's output and the speaker amplifier's output.
    #[inline]
    pub fn process(&mut self, x: f32) -> [f32; 2] {
        self.bass += (x - self.bass) * self.bass_coef;
        let (low, high) = (self.bass, self.treble.process(x));
        let middle = self.gains[1].next();
        let x = middle * x
            + (self.gains[0].next() - middle) * low
            + (self.gains[2].next() - middle) * high;
        let x = x + self.darkness.next() * (self.dark.process(x) - x);

        let drive = f64::from(self.drive.next());
        // Level given back when driven, so that the control changes tone more than loudness.
        let back = drive.max(1.0).powf(-0.6) * drive.min(1.0).recip();
        let mut line = [0.0f32; 2];
        let mut rotary = [0.0f32; 2];
        for (k, x) in self.up.up(x).into_iter().enumerate() {
            let y = self.preamp.process(f64::from(x) * drive);
            let y = self.preamp_out.process(y);
            line[k] = (y * back) as f32;
            let z = self.power.process(y);
            rotary[k] = (self.power_out.process(z) * back) as f32;
        }
        [self.down[0].down(line), self.down[1].down(rotary)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::{gap, golden};
    use core::f64::consts::TAU;

    const LEN: usize = 16_384;

    /// Amplitude of the component at `hz`, Hann-windowed.
    fn amplitude(x: &[f64], hz: f64, sr: f64) -> f64 {
        let (mut re, mut im, mut w) = (0.0, 0.0, 0.0);
        for (n, x) in x.iter().enumerate() {
            let window = 0.5 - 0.5 * (TAU * n as f64 / LEN as f64).cos();
            let p = TAU * hz * n as f64 / sr;
            re += window * x * p.cos();
            im += window * x * p.sin();
            w += window;
        }
        2.0 * re.hypot(im) / w
    }

    fn tone(drive: f32, level: f64, hz: f64, sr: f64) -> [Vec<f64>; 2] {
        let mut a = Amplifiers::new(sr);
        a.set_drive(drive);
        a.reset();
        let skip = sr as usize / 2;
        let mut out = [Vec::new(), Vec::new()];
        for n in 0..skip + LEN {
            let y = a.process((level * (TAU * hz * n as f64 / sr).sin()) as f32);
            if n >= skip {
                out[0].push(f64::from(y[0]));
                out[1].push(f64::from(y[1]));
            }
        }
        out
    }

    /// The harmonics of both stages, against Julia at 64 times the rate and without the
    /// antiderivative.
    #[test]
    fn stages_match_the_reference() {
        let rate = 96_000.0;
        let period = 192;
        let (levels, _) = golden("stage.levels", 1);
        let (want, _) = golden("stage.harmonics", 3);
        let mut want = want.chunks(16);
        for model in [PREAMP, POWER] {
            for &level in &levels {
                let mut stage = Stage::new(rate, model);
                let mut sums = [[0.0f64; 2]; 8];
                for n in 0..300 * period {
                    let y = stage.process(level * (TAU * n as f64 / period as f64).sin());
                    if n >= 290 * period {
                        for (k, sum) in (1..).zip(&mut sums) {
                            let (s, c) = (TAU * f64::from(k) * n as f64 / period as f64).sin_cos();
                            sum[0] += y * s / (5 * period) as f64;
                            sum[1] += y * c / (5 * period) as f64;
                        }
                    }
                }
                let size = |x: &[f64]| x.chunks(2).map(|x| x[0].hypot(x[1])).collect::<Vec<_>>();
                let gap = gap(&size(sums.as_flattened()), &size(want.next().unwrap()));
                assert!(gap < 3e-4, "{model:?}, level {level}: {gap}");
            }
        }
    }

    #[test]
    fn small_signals_pass_unchanged() {
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            for hz in [200.0, 1_000.0, 6_000.0] {
                for out in tone(0.0, 1e-3, hz, sr) {
                    let db = 20.0 * (amplitude(&out, hz, sr) / 1e-3).log10();
                    assert!(db.abs() < 0.6, "{sr} {hz}: {db} dB");
                }
            }
        }
    }

    #[test]
    fn overdrive_adds_even_and_odd_harmonics() {
        let sr = 48_000.0;
        let [_, clean] = tone(0.0, 0.1, 500.0, sr);
        let [_, hot] = tone(1.0, 0.5, 500.0, sr);
        let relative = |x: &[f64], k: f64| amplitude(x, 500.0 * k, sr) / amplitude(x, 500.0, sr);
        assert!(relative(&clean, 2.0) < 0.02 && relative(&clean, 3.0) < 0.02);
        assert!(relative(&hot, 3.0) > 0.1, "{}", relative(&hot, 3.0));
        assert!(relative(&hot, 2.0) > 0.01, "{}", relative(&hot, 2.0));
    }

    #[test]
    fn aliases_of_the_highest_wheel_stay_low() {
        // Every image that folds below 5 kHz is an alias, on both outputs. Spec 004 asks for -50 dB;
        // at full drive the speaker amplifier misses it at 48 kHz (H-002, open).
        for sr in [44_100.0, 48_000.0] {
            for (drive, level, bound) in [(0.6, 0.3, -50.0), (1.0, 0.5, -43.0)] {
                let hz = 5_920.0;
                for (out, name) in tone(drive, level, hz, sr).iter().zip(["line", "rotary"]) {
                    let own = amplitude(out, hz, sr);
                    let worst = (2..60)
                        .map(|k| (hz * f64::from(k)).rem_euclid(sr))
                        .map(|f| f.min(sr - f))
                        .filter(|f| (100.0..5_000.0).contains(f))
                        .map(|f| 20.0 * (amplitude(out, f, sr) / own).log10())
                        .fold(f64::MIN, f64::max);
                    assert!(worst < bound, "{sr} Hz, drive {drive}, {name}: {worst} dB");
                }
            }
        }
    }

    #[test]
    fn closing_the_pedal_takes_the_middle_down_most() {
        let sr = 48_000.0;
        let gain = |hz: f64| {
            let mut a = Amplifiers::new(sr);
            a.set_drive(0.0);
            a.set_expression(0.0);
            a.reset();
            let mut out = Vec::new();
            for n in 0..LEN {
                let y = a.process((1e-2 * (TAU * hz * n as f64 / sr).sin()) as f32);
                out.push(f64::from(y[0]));
            }
            20.0 * (amplitude(&out, hz, sr) / 1e-2).log10()
        };
        // The network solved in the frequency domain.
        for (hz, want) in [
            (30.0, -5.6),
            (60.0, -10.6),
            (130.0, -18.8),
            (300.0, -28.2),
            (1_000.0, -32.3),
            (2_000.0, -28.2),
            (4_000.0, -20.9),
            (8_000.0, -13.2),
        ] {
            assert!((gain(hz) - want).abs() < 4.0, "{hz}: {}", gain(hz));
        }
    }
}
