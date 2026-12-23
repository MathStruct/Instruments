//! The tonewheel generator (Hammond organ 01–03): twelve gear angles as integers, 91 wheels
//! derived from them, and the leakage between wheels.

use crate::model::*;
use crate::{CHUNK, Rng, db};

/// Leaks into one wheel: its compartment partner and three more.
const LEAKS: usize = 4;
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
    h2: f32,
    h3: f32,
    eccentricity: f32,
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
    leak_gain: f32,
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
                level: db(wheel_db(i as u8 + 1) + WHEEL_SCATTER_DB * rng.signed()),
                h2: WHEEL_H2 * vary(&mut rng) * keep(2.0),
                h3: h3 * vary(&mut rng) * keep(3.0),
                eccentricity: if teeth <= 16 {
                    ECCENTRICITY * rng.unit()
                } else {
                    0.0
                },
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
            leak_gain: 0.0,
        };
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

    pub fn reset(&mut self) {
        self.angle = [0; 12];
        self.have = 0;
    }

    /// Moves on by `n` samples.
    pub fn advance(&mut self, n: usize) {
        for (angle, step) in self.angle.iter_mut().zip(self.step) {
            *angle = angle.wrapping_add(step.wrapping_mul(n as u32));
        }
        self.have = 0;
    }

    fn compute(&mut self, i: usize, n: usize) {
        if self.have >> i & 1 == 1 {
            return;
        }
        self.have |= 1 << i;
        let w = &self.wheels[i];
        let (angle, step) = (self.angle[w.gear], self.step[w.gear]);
        for (k, out) in self.clean[i][..n].iter_mut().enumerate() {
            let turn = angle.wrapping_add(step.wrapping_mul(k as u32));
            let phase = turn.wrapping_mul(w.teeth).wrapping_add(w.offset);
            let s = sine(phase);
            let c = sine(phase.wrapping_add(1 << 30));
            *out = w.level * s * (1.0 + 2.0 * w.h2 * c + w.h3 * (3.0 - 4.0 * s * s));
        }
        if w.eccentricity > 0.0 {
            for (k, out) in self.clean[i][..n].iter_mut().enumerate() {
                let turn = angle.wrapping_add(step.wrapping_mul(k as u32));
                *out *= 1.0 + w.eccentricity * sine(turn);
            }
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
/// gear and lie four octaves apart (the 192-tooth wheels with the 16-tooth ones). Estimated: that
/// the terminals beside a wheel's own are its semitone neighbours, and all gains.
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
        i.checked_sub(1),
        Some(i + 1).filter(|&x| x < WHEELS),
        Some(i + 2).filter(|&x| x < WHEELS),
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

    #[test]
    fn octaves_are_locked_exactly() {
        let g = Generator::new(44_100.0, 1);
        let inc = |w: usize| g.step[g.wheels[w].gear].wrapping_mul(g.wheels[w].teeth);
        for w in 0..72 {
            assert_eq!(inc(w + 12), 2 * inc(w));
        }
    }
}
