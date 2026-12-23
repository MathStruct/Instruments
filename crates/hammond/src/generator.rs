//! The tonewheel generator (Hammond organ 01–03): twelve gear angles as integers, 91 wheels
//! derived from them, and the leakage between wheels.

use crate::model::*;
use crate::{CHUNK, Rng, db};

/// Leaks into one wheel: its compartment partner and four more.
const LEAKS: usize = 5;
const TURN: f64 = 4_294_967_296.0;

pub type Wave = [f32; CHUNK];

/// `sin(2π·phase/2³²)`, error below 1e-6. Branch-free, so that loops over it vectorise.
#[inline]
pub(crate) fn sine(phase: u32) -> f32 {
    let x = phase as i32 as f32 * (1.0 / 2_147_483_648.0);
    let d = x.abs() - 0.5;
    let q = d * d * (core::f32::consts::PI * core::f32::consts::PI);
    // cos(√q), q ≤ π²/4
    let c = 1.0
        + q * (-0.5
            + q * (1.0 / 24.0
                + q * (-1.0 / 720.0 + q * (1.0 / 40_320.0 - q * (1.0 / 3_628_800.0)))));
    c.copysign(x)
}

#[derive(Debug, Clone, Copy, Default)]
struct Wheel {
    gear: usize,
    teeth: u32,
    offset: u32,
    level: f32,
    /// Deviation of this wheel's level, `-1.0..=1.0`.
    scatter: f32,
    h2: f32,
    h3: f32,
    /// Amplitude and phase modulation by the wheel's own rotation.
    eccentricity: [f32; 2],
    /// Wheel index and unscaled gain of each leak.
    leaks: [(u8, f32); LEAKS],
}

pub struct Generator {
    sample_rate: f64,
    /// Angle of the shafts of each gear; one turn is 2³². A wheel's tooth phase is an integer
    /// multiple, so octaves stay locked for ever.
    angle: [u32; 12],
    step: [u32; 12],
    wheels: [Wheel; WHEELS],
    clean: Box<[Wave; WHEELS]>,
    have: u128,
    /// Sine and cosine of each gear's angle, for the eccentricity.
    turns: [[Wave; 2]; 12],
    have_turns: u16,
    leak_gain: f32,
    /// Factors on the wheels' scatter and on what old capacitors do.
    scatter: f32,
    old_capacitors: f32,
    /// Factors on second harmonic, third harmonic of the pedal wheels and of the others, and
    /// wobble.
    second: f32,
    third: [f32; 2],
    wobble: f32,
}

impl Generator {
    pub fn new(sample_rate: f64, seed: u64) -> Self {
        let mut rng = Rng(seed);
        let mut wheels = [Wheel::default(); WHEELS];
        for (i, w) in wheels.iter_mut().enumerate() {
            let (gear, teeth) = gear_and_teeth(i as u8 + 1);
            let hz = wheel_hz(i as u8 + 1);
            let vary = |rng: &mut Rng| db(4.0 * rng.signed());
            // A harmonic above the limit of hearing or of the sample rate is left out.
            let limit = (sample_rate * 0.45).min(20_000.0);
            let keep = |order: f64| f32::from(u8::from(order * hz < limit));
            let h3 = if i < 12 { PEDAL_WHEEL_H3 } else { WHEEL_H3 };
            *w = Wheel {
                gear,
                teeth,
                offset: rng.bits() as u32,
                level: 1.0, // below
                scatter: rng.signed(),
                h2: WHEEL_H2 * vary(&mut rng) * keep(2.0),
                h3: h3 * vary(&mut rng) * keep(3.0),
                eccentricity: [ECCENTRICITY.0 * rng.signed(), ECCENTRICITY.1 * rng.signed()],
                leaks: leaks(i, &mut rng),
            };
        }
        let mut s = Self {
            sample_rate,
            angle: [0; 12],
            step: [0; 12],
            wheels,
            clean: Box::new([[0.0; CHUNK]; WHEELS]),
            have: 0,
            turns: [[[0.0; CHUNK]; 2]; 12],
            have_turns: 0,
            leak_gain: 0.0,
            scatter: 1.0,
            old_capacitors: 0.0,
            second: 1.0,
            third: [1.0; 2],
            wobble: 1.0,
        };
        s.set_scatter(1.0);
        s.set_speed(1.0);
        s.set_leakage(0.0);
        s
    }

    /// Speed of the shaft relative to nominal.
    pub fn set_speed(&mut self, ratio: f64) {
        for (step, (a, b)) in self.step.iter_mut().zip(GEARS) {
            let hz = SHAFT_HZ * ratio * f64::from(a) / f64::from(b);
            *step = (hz / self.sample_rate * TURN).round() as u32;
        }
    }

    /// Condition from clean (`0.0`) to worn (`1.0`).
    pub fn set_leakage(&mut self, age: f32) {
        self.leak_gain = db(LEAK_DB.0 + (LEAK_DB.1 - LEAK_DB.0) * age.clamp(0.0, 1.0));
    }

    /// Factor on the differences of the wheels in level.
    pub fn set_scatter(&mut self, factor: f32) {
        self.scatter = factor;
        self.set_levels();
    }

    /// State of the filters' capacitors, from sound (`0.0`) to old wax ones (`1.0`).
    pub fn set_old_capacitors(&mut self, factor: f32) {
        self.old_capacitors = factor;
        self.set_levels();
    }

    fn set_levels(&mut self) {
        for (w, number) in self.wheels.iter_mut().zip(1..) {
            w.level = db(wheel_db(number)
                + WHEEL_SCATTER_DB * self.scatter * w.scatter
                + self.old_capacitors * old_capacitors_db(number));
        }
    }

    pub fn set_second(&mut self, factor: f32) {
        self.second = factor;
    }

    pub fn set_third(&mut self, factor: f32) {
        self.third[1] = factor;
    }

    pub fn set_pedal_third(&mut self, factor: f32) {
        self.third[0] = factor;
    }

    pub fn set_wobble(&mut self, factor: f32) {
        self.wobble = factor;
    }

    pub fn reset(&mut self) {
        self.angle = [0; 12];
        self.have = 0;
        self.have_turns = 0;
    }

    /// Moves on by `n` samples.
    pub fn advance(&mut self, n: usize) {
        for (angle, step) in self.angle.iter_mut().zip(self.step) {
            *angle = angle.wrapping_add(step.wrapping_mul(n as u32));
        }
        self.have = 0;
        self.have_turns = 0;
    }

    fn compute(&mut self, i: usize, n: usize) {
        if self.have >> i & 1 == 1 {
            return;
        }
        self.have |= 1 << i;
        let w = &self.wheels[i];
        let (angle, step) = (self.angle[w.gear], self.step[w.gear]);
        let [sin, cos] = &mut self.turns[w.gear];
        if self.have_turns >> w.gear & 1 == 0 {
            self.have_turns |= 1 << w.gear;
            for (k, (s, c)) in sin[..n].iter_mut().zip(&mut cos[..n]).enumerate() {
                let turn = angle.wrapping_add(step.wrapping_mul(k as u32));
                *s = sine(turn);
                *c = sine(turn.wrapping_add(1 << 30));
            }
        }
        let [am, pm] = w.eccentricity.map(|x| self.wobble * x);
        let h2 = self.second * w.h2;
        let h3 = self.third[usize::from(i >= 12)] * w.h3;
        let turns = sin[..n].iter().zip(&cos[..n]);
        for (k, (out, (sin, cos))) in self.clean[i][..n].iter_mut().zip(turns).enumerate() {
            let turn = angle.wrapping_add(step.wrapping_mul(k as u32));
            let phase = turn.wrapping_mul(w.teeth).wrapping_add(w.offset);
            let s = sine(phase);
            let c = sine(phase.wrapping_add(1 << 30));
            let tone = s * (1.0 + 2.0 * h2 * c + h3 * (3.0 - 4.0 * s * s));
            // sin(φ + ε) ≈ sin φ + ε cos φ, to 0.2 %.
            *out = w.level * (tone * (1.0 + am * sin) + pm * cos * c);
        }
    }

    /// The signal on the wire of `wheel` (`1..=91`), leakage included, for the current `n` samples.
    pub fn wire(&mut self, wheel: u8, n: usize, out: &mut Wave) {
        let i = usize::from(wheel) - 1;
        self.compute(i, n);
        *out = self.clean[i];
        for (from, gain) in self.wheels[i].leaks {
            if gain != 0.0 {
                self.compute(usize::from(from), n);
                let gain = gain * self.leak_gain;
                for (o, x) in out[..n].iter_mut().zip(&self.clean[usize::from(from)]) {
                    *o += gain * x;
                }
            }
        }
    }
}

/// Which wheels leak into wheel index `i`. Documented: the two wheels of a compartment share a
/// gear and lie four octaves apart (the 192-tooth wheels with the 16-tooth ones). The others are the
/// nearest wheels a fifth up and down: in the recorded M-100 note of H-004 ten of its twelve such
/// wheels sound and semitone neighbours hardly do. Estimated: all gains.
fn leaks(i: usize, rng: &mut Rng) -> [(u8, f32); LEAKS] {
    let partner = match i {
        0..36 => Some(i + 48),
        48..84 => Some(i - 48),
        84..91 => Some(36 + 5 + (i - 84)),
        41..48 => Some(84 + i - 41),
        _ => None, // paired with a blank wheel
    };
    let mut out = [(0, 0.0); LEAKS];
    let near = [
        partner,
        i.checked_sub(7),
        i.checked_sub(5),
        Some(i + 5).filter(|&x| x < WHEELS),
        Some(i + 7).filter(|&x| x < WHEELS),
    ];
    for (o, from) in out.iter_mut().zip(near) {
        let sign = if rng.bits() & 1 == 0 { 1.0 } else { -1.0 };
        let gain = sign * db(5.0 * rng.signed());
        if let Some(from) = from {
            *o = (from as u8, gain);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sine_is_accurate() {
        for k in 0..10_000u32 {
            let p = k.wrapping_mul(429_497);
            let want = (f64::from(p) / TURN * core::f64::consts::TAU).sin();
            assert!((f64::from(sine(p)) - want).abs() < 2e-6, "{p}");
        }
    }

    #[test]
    fn partners_are_mutual_and_share_a_gear() {
        let mut rng = Rng(1);
        let mut pairs = 0;
        for i in 0..WHEELS {
            let (j, gain) = leaks(i, &mut rng)[0];
            if gain == 0.0 {
                continue;
            }
            pairs += 1;
            assert_eq!(usize::from(leaks(usize::from(j), &mut rng)[0].0), i);
            let own = gear_and_teeth(i as u8 + 1).0;
            assert_eq!(own, gear_and_teeth(j + 1).0);
        }
        // 48 compartments, 96 places: 43 full pairs and 5 wheels beside a blank.
        assert_eq!(pairs, 86);
    }

    /// Every wheel wobbles at its rotation rate, by no more than the measured range.
    #[test]
    fn wheels_are_modulated_at_their_rotation_rate() {
        const SR: f64 = 48_000.0;
        let mut g = Generator::new(SR, 3);
        for wheel in [13u8, 44, 68, 80] {
            g.reset();
            let (hz, turn) = (
                wheel_hz(wheel),
                wheel_hz(wheel) / f64::from(gear_and_teeth(wheel).1),
            );
            // One second and a half, windowed: the lines are 16 Hz and more apart.
            let n = CHUNK * 1125;
            let mut sums = [(0.0f64, 0.0f64); 3];
            let mut wave = [0.0; CHUNK];
            for b in 0..n / CHUNK {
                g.wire(wheel, CHUNK, &mut wave);
                for (k, x) in wave.iter().enumerate() {
                    let t = (b * CHUNK + k) as f64;
                    let w = 1.0 - (core::f64::consts::TAU * t / n as f64).cos();
                    for (sum, f) in sums.iter_mut().zip([hz - turn, hz, hz + turn]) {
                        let (s, c) = (core::f64::consts::TAU * f * t / SR).sin_cos();
                        sum.0 += w * f64::from(*x) * c;
                        sum.1 += w * f64::from(*x) * s;
                    }
                }
                g.advance(CHUNK);
            }
            let [low, mid, high] = sums.map(|(a, b)| a.hypot(b));
            let side = (low * low + high * high).sqrt() / mid;
            // Both sidebands together: √(am² + pm²) / √2.
            assert!((0.001..0.039).contains(&side), "wheel {wheel}: {side}");
        }
    }

    #[test]
    fn octaves_are_locked_exactly() {
        let g = Generator::new(44_100.0, 1);
        let inc = |w: usize| g.step[g.wheels[w].gear].wrapping_mul(g.wheels[w].teeth);
        for w in 0..72 {
            assert_eq!(inc(w + 12), 2 * inc(w));
        }
    }
}
