//! Twelve oscillators, each with its chain of dividers.
//!
//! Each pitch has one period of its wave in a table with no harmonic above 20 kHz. All octaves of
//! a note read their tables with the same running angle, so they are locked together as dividers
//! are, and the vibrato shifts them alike.

use crate::Rng;
use crate::model::{self, Model, PITCHES};
use core::f64::consts::{PI, TAU};

/// Highest harmonic in a table, in hertz and as a part of the sample rate, before vibrato.
const HIGHEST_HZ: f64 = 20_000.0;
const HIGHEST_PART: f64 = 0.45;
/// Room for the vibrato and tuning at its deepest.
const ROOM: f64 = 1.08;
/// Table points per period of the highest harmonic.
const POINTS: f64 = 16.0;

struct Wave {
    /// One period and three points around it for the interpolation.
    table: Vec<f32>,
    /// Bits to drop from an angle for the index.
    shift: u32,
}

impl Wave {
    /// From the complex amplitudes of the harmonics.
    fn new(hz: f64, sample_rate: f64, harmonic: impl Fn(f64) -> [f64; 2]) -> Self {
        let highest = HIGHEST_HZ.min(HIGHEST_PART * sample_rate);
        let harmonics = (highest / (hz * ROOM)).max(1.0) as usize;
        let len = ((harmonics as f64 * POINTS) as usize).next_power_of_two();
        let mut period = vec![0.0f64; len];
        for n in 1..=harmonics {
            let [re, im] = harmonic(n as f64);
            let (sin, cos) = (TAU * n as f64 / len as f64).sin_cos();
            let (mut x, mut y) = (1.0, 0.0);
            for out in &mut period {
                *out += 2.0 * (re * x - im * y);
                (x, y) = (x * cos - y * sin, x * sin + y * cos);
            }
        }
        let table = (0..len + 3).map(|i| period[(i + len - 1) % len] as f32);
        Self {
            table: table.collect(),
            shift: 32 - len.trailing_zeros(),
        }
    }

    #[inline]
    fn at(&self, angle: u32) -> f32 {
        let i = (angle >> self.shift) as usize;
        let x = (angle << (32 - self.shift)) as f32 * (1.0 / 4_294_967_296.0);
        let p = &self.table[i..i + 4];
        // Catmull–Rom.
        let c1 = 0.5 * (p[2] - p[0]);
        let c2 = p[0] - 2.5 * p[1] + 2.0 * p[2] - 0.5 * p[3];
        let c3 = 0.5 * (p[3] - p[0]) + 1.5 * (p[1] - p[2]);
        ((c3 * x + c2) * x + c1) * x + p[1]
    }
}

/// Harmonic `n` of a wave that is 1 for the first `width` of the period and else 0.
fn pulse(n: f64, width: f64) -> [f64; 2] {
    let turn = TAU * n * width;
    [turn.sin() / (TAU * n), (turn.cos() - 1.0) / (TAU * n)]
}

/// Harmonic `n` of a square wave from 0 to 1 behind a resistor and a capacitor, with the time
/// constants `rise` and `fall` in periods.
fn smoothed(n: f64, rise: f64, fall: f64) -> [f64; 2] {
    let (up, down) = ((-0.5 / rise).exp(), (-0.5 / fall).exp());
    // Voltage at the end of each half in the steady state.
    let high = (1.0 - up) / (1.0 - up * down);
    let low = high * down;
    // ∫ over the first half of 1 − (1 − low) e^(−t/rise), over the second of high e^(−t/fall).
    let w = TAU * n;
    let decay = |tau: f64, end: f64| {
        // ∫₀^½ e^(−t/tau − jwt) dt = (1 − end e^(−jw/2)) / (1/tau + jw)
        let half = (PI * n).cos();
        let (re, size) = (1.0 / tau, 1.0 / (tau * tau) + w * w);
        let top = 1.0 - end * half;
        [top * re / size, -top * w / size]
    };
    let half = (PI * n).cos();
    let one = [0.0, (half - 1.0) / w];
    let (a, b) = (decay(rise, up), decay(fall, down));
    [
        one[0] - (1.0 - low) * a[0] + high * half * b[0],
        one[1] - (1.0 - low) * a[1] + high * half * b[1],
    ]
}

/// Harmonic `n` of the tab organ's oscillator, a sine driven into limiting: a square with edges
/// that take about a tenth of the period (estimated from the factory's sketch).
fn limited(n: f64) -> [f64; 2] {
    let [re, im] = pulse(n, 0.5);
    let x = 0.1 * n;
    let edge = if x < 0.5 { (PI * x).cos().powi(2) } else { 0.0 };
    [re * edge, im * edge]
}

pub struct Generator {
    waves: Vec<Wave>,
    sample_rate: f64,
    /// Offsets of the twelve oscillators, in `-1.0..1.0`.
    detune: [f64; 12],
    steps: [f64; 12],
    /// Angles of the lowest octave.
    angles: [u32; 12],
}

impl Generator {
    pub fn new(model: Model, sample_rate: f64, seed: u64) -> Self {
        let waves = (0..PITCHES)
            .map(|p| {
                let hz = model::pitch_hz(p);
                let (note, octave) = (p % 12, p / 12);
                match model {
                    Model::Drawbars => {
                        let farad = model::smoothing_nf(note, octave) * 1e-9;
                        let top = usize::from(octave == 6);
                        let fall = model::SMOOTHING_OHM * farad * hz;
                        let rise = fall + model::COLLECTOR_OHM[top] * farad * hz;
                        let volts = [model::DIVIDER_SWING, 1.0][top];
                        Wave::new(hz, sample_rate, |n| {
                            smoothed(n, rise, fall).map(|x| volts * x)
                        })
                    }
                    Model::Tabs => Wave::new(hz, sample_rate, |n| {
                        let wave = match model::pulse_width(p) {
                            Some(width) => pulse(n, width),
                            None => limited(n),
                        };
                        wave.map(|x| model::TAB_VOLTS * x)
                    }),
                }
            })
            .collect();
        let mut rng = Rng(seed);
        let mut new = Self {
            waves,
            sample_rate,
            detune: [(); 12].map(|()| 2.0 * f64::from(rng.unit()) - 1.0),
            steps: [0.0; 12],
            angles: [0; 12],
        };
        new.tune(0.0, 1.0);
        new
    }

    pub fn tune(&mut self, cents: f64, scatter: f64) {
        for (note, (step, detune)) in self.steps.iter_mut().zip(self.detune).enumerate() {
            let cents = cents + scatter * model::TUNING_CENTS * detune;
            let hz = model::pitch_hz(note) * 2f64.powf(cents / 1200.0);
            *step = hz / self.sample_rate * 4_294_967_296.0;
        }
    }

    /// One sample on, with all frequencies times `bend`.
    #[inline]
    pub fn advance(&mut self, bend: f64) {
        for (angle, step) in self.angles.iter_mut().zip(self.steps) {
            *angle = angle.wrapping_add((step * bend) as u32);
        }
    }

    /// Voltage of a pitch now.
    #[inline]
    pub fn at(&self, pitch: usize) -> f32 {
        self.waves[pitch].at(self.angles[pitch % 12] << (pitch / 12))
    }

    pub fn reset(&mut self) {
        self.angles = [0; 12];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoothed_square_has_the_filter_in_its_harmonics() {
        // With equal time constants it is a square behind a one-pole.
        for n in [1.0, 2.0, 3.0, 7.0] {
            let tau = 0.2;
            let [a, b] = pulse(n, 0.5);
            let (re, im) = (1.0, TAU * n * tau);
            let d = re * re + im * im;
            let want = [(a * re + b * im) / d, (b * re - a * im) / d];
            let got = smoothed(n, tau, tau);
            assert!((want[0] - got[0]).abs() + (want[1] - got[1]).abs() < 1e-12);
        }
    }

    #[test]
    fn tables_hold_the_waves() {
        let g = Generator::new(Model::Tabs, 48_000.0, 1);
        // Pitch 21 is A at 220 Hz, the fourth divider, high for 0.76 of the time.
        let width = model::pulse_width(21).unwrap();
        let mean_high: f32 = (10..70)
            .map(|k| g.waves[21].at((k as f32 / 100.0 * 4.295e9) as u32))
            .sum::<f32>()
            / 60.0;
        let mean_low: f32 = (80..97)
            .map(|k| g.waves[21].at((k as f32 / 100.0 * 4.295e9) as u32))
            .sum::<f32>()
            / 17.0;
        assert!(
            (mean_high - mean_low - 4.0).abs() < 0.05,
            "{mean_high} {mean_low}"
        );
        assert!((f64::from(mean_high) - 4.0 * (1.0 - width)).abs() < 0.05);
    }
}
