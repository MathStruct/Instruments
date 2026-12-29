//! The spring tank of the reverberation: a helical spring as a bank of its own modes.
//!
//! The spring's equations, its parameters and the effect of the magnets at its ends are those of
//! M. van Walstijn, *Numerical Calculation of Modal Spring Reverb Parameters*, DAFx 2020 (open
//! access, CC BY 3.0), who fitted them to a measured tank. The paper finds the modes with finite
//! differences and a large matrix; here they follow from a series and a rule for counting them.
//!
//! *How:* without its fixed ends the spring has modes that are sines and cosines, one for each
//! number of half waves. Fixing the ends (no longitudinal movement, no slope) adds two conditions
//! to the even and two to the odd ones. How many modes of the fixed spring lie below a frequency
//! can then be counted (Wittrick and Williams), so that bisection finds every one.
//!
//! Waves in the wire run at a speed that depends on the frequency, and below 4.3 kHz high ones
//! arrive later than low ones: every echo is a chirp.

use core::f64::consts::{PI, TAU};
use instruments_dsp::half_band::HalfBand;
use std::sync::OnceLock;

/// Table 1 of the paper: stiffness, number of turns in radians, speed along the wire.
const KAPPA: f64 = 0.02018;
const Q: f64 = 1994.0;
const GAMMA: f64 = 1200.0;
/// Width of the magnets' grip.
const WIDTH: f64 = 0.004;
/// Decay in 1/s for low frequencies, and its growth with the square of the angular frequency as
/// drawn in the paper's figure 6 (3.0 at 0 Hz, 10 at 6 kHz).
const SIGMA: f64 = 3.0;
const PHI: f64 = 5.0e-9;

/// Lengths of the wires of a tank's springs, from the delays in the tables for Accutronics tanks:
/// 33 and 41 ms with two springs, a third of 37 ms with three. The paper's spring, from such a
/// tank with three, answers after 31.5 ms at 2.5 kHz and is taken as the shortest.
const LENGTHS: [f64; 3] = [1.0, 41.0 / 33.0, 37.0 / 33.0];

/// Modes above are left out: nothing of the springs is left there.
const HIGHEST_HZ: f64 = 7_000.0;
/// Modes weaker than this part of the strongest are left out.
const WEAKEST: f64 = 0.003;

/// One mode: frequency in hertz and signed amplitude.
#[derive(Debug, Clone, Copy)]
struct Mode {
    hz: f64,
    amplitude: f64,
}

/// A mode of the spring before its ends are fixed.
struct Free {
    /// Square of the angular frequency.
    lambda: f64,
    /// Slope and longitudinal movement at the end.
    ends: [f64; 2],
    /// How well the magnet at the end grips it.
    grip: f64,
}

/// The free modes with an even or odd number of half waves. The spring has a second kind of wave
/// above 300 kHz; it counts as rigid here and enters by the sum of its ends' products.
fn free_modes(length: f64, odd: bool) -> (Vec<Free>, [f64; 3]) {
    let (kappa, q, gamma) = (KAPPA / (length * length), Q * length, GAMMA / length);
    let step = PI / WIDTH;
    let part = |b: f64| {
        if b.abs() < 1e-6 {
            0.0
        } else {
            (1.0 - (b * WIDTH).cos()) / b
        }
    };
    let mut rigid = [0.0; 3];
    let last = (3.0 * q / PI) as usize;
    let modes = (usize::from(odd)..last)
        .step_by(2)
        .map(|n| {
            if n == 0 {
                return Free {
                    lambda: 0.0,
                    ends: [0.0, 1.0],
                    grip: 0.0,
                };
            }
            let beta = PI * n as f64;
            let bend = kappa * (beta * beta - q * q);
            let a = bend * bend + (q * gamma).powi(2);
            let b = (gamma * beta).powi(2);
            let mix = q * gamma * gamma * beta;
            // b · a − mix² without cancellation.
            let product = b * bend * bend;
            let high = 0.5 * (a + b + ((a + b).powi(2) - 4.0 * product).sqrt());
            let lambda = product / high;
            let norm = mix.hypot(a - lambda);
            let (u, v) = (mix / norm, (lambda - a) / norm);
            let slope = beta / q * core::f64::consts::SQRT_2;
            let along = core::f64::consts::SQRT_2;
            // The other wave has the vector at right angles.
            let ends = [-v * slope, u * along];
            rigid[0] += ends[0] * ends[0] / high;
            rigid[1] += ends[0] * ends[1] / high;
            rigid[2] += ends[1] * ends[1] / high;
            Free {
                lambda,
                ends: [u * slope, v * along],
                grip: u * (part(beta) + 0.5 * (part(beta + step) + part(beta - step))),
            }
        })
        .collect();
    (modes, rigid)
}

/// What the free modes give at the ends for forces there: a symmetric 2 × 2 matrix.
fn ends(modes: &[Free], rigid: [f64; 3], lambda: f64) -> [f64; 3] {
    modes.iter().fold(rigid, |[xx, xy, yy], m| {
        let g = 1.0 / (m.lambda - lambda);
        let [x, y] = m.ends;
        [xx + g * x * x, xy + g * x * y, yy + g * y * y]
    })
}

/// Number of modes of the fixed spring below `lambda`.
fn count(modes: &[Free], rigid: [f64; 3], lambda: f64) -> usize {
    let below = modes.iter().filter(|m| m.lambda < lambda).count();
    let [xx, xy, yy] = ends(modes, rigid, lambda);
    let positive = if xx * yy - xy * xy < 0.0 {
        1
    } else if xx + yy > 0.0 {
        2
    } else {
        0
    };
    (below + positive).saturating_sub(2)
}

/// Modes of a spring with fixed ends, up to `highest` hertz, without the magnets.
fn fixed_modes(length: f64, highest: f64) -> Vec<Mode> {
    let mut found = Vec::new();
    for odd in [false, true] {
        let (modes, rigid) = free_modes(length, odd);
        let top = (TAU * highest).powi(2);
        let total = count(&modes, rigid, top);
        let mut low = 0.0;
        for k in 1..=total {
            // The smallest value below which there are `k` modes.
            let (mut a, mut b) = (low, top);
            for _ in 0..48 {
                let mid = 0.5 * (a + b);
                if count(&modes, rigid, mid) >= k {
                    b = mid;
                } else {
                    a = mid;
                }
            }
            low = a;
            let lambda = 0.5 * (a + b);
            // The forces at the ends that this mode needs: `ends` times them is zero.
            let [xx, xy, yy] = ends(&modes, rigid, lambda);
            let [fx, fy] = if xx.abs() > yy.abs() {
                [-xy, xx]
            } else {
                [yy, -xy]
            };
            let (mut grip, mut norm) = (0.0, 0.0);
            for m in &modes {
                let x = (m.ends[0] * fx + m.ends[1] * fy) / (m.lambda - lambda);
                grip += x * m.grip;
                norm += x * x;
            }
            let hz = lambda.sqrt() / TAU;
            let sign = if odd { 1.0 } else { -1.0 };
            found.push(Mode {
                hz,
                amplitude: sign * hz * grip * grip / norm,
            });
        }
    }
    found
}

/// The magnets: their resonances, and the longer way of low frequencies (equations 70 to 74, with
/// the values of table 1).
fn with_magnets(m: Mode) -> Mode {
    let low = 1.0 / (1.0 + (m.hz / 100.0).powf(1.8));
    let peak = 1.0 + 15.0 * 300f64.powi(2) / (300f64.powi(2) + (m.hz - 6_300.0).powi(2));
    let slower = 1.0 + 0.2 * (600.0 / (m.hz + 600.0)).powi(3);
    Mode {
        hz: m.hz / slower,
        amplitude: m.amplitude * low * peak,
    }
}

/// Audible modes of the three springs, computed once.
fn springs() -> &'static [Vec<Mode>; 3] {
    static SPRINGS: OnceLock<[Vec<Mode>; 3]> = OnceLock::new();
    SPRINGS.get_or_init(|| {
        LENGTHS.map(|length| {
            let mut modes: Vec<Mode> = fixed_modes(length, HIGHEST_HZ)
                .into_iter()
                .map(with_magnets)
                .collect();
            let most = modes.iter().fold(0.0, |m: f64, x| m.max(x.amplitude.abs()));
            modes.retain(|x| x.amplitude.abs() > WEAKEST * most);
            // Every spring passes noise of the same power on with that power.
            let power: f64 = modes
                .iter()
                .map(|m| m.amplitude.powi(2) / (4.0 * decay(m.hz)))
                .sum();
            modes.iter_mut().for_each(|m| m.amplitude /= power.sqrt());
            modes
        })
    })
}

/// Decay in 1/s.
fn decay(hz: f64) -> f64 {
    SIGMA + PHI * (TAU * hz).powi(2)
}

/// Noise that reaches up to half of this comes out of the tank as strong as it goes in.
const BAND: f64 = 24_000.0;

const LANE: usize = 16;

/// Sixteen modes, each a turning and shrinking pointer.
#[derive(Clone, Default)]
#[repr(align(64))]
struct Lane {
    re: [f32; LANE],
    im: [f32; LANE],
    turn_re: [f32; LANE],
    turn_im: [f32; LANE],
    amplitude: [f32; LANE],
}

/// A tank with several springs. Works at half the sample rate.
pub struct Tank {
    rate: f64,
    modes: Vec<Mode>,
    lanes: Vec<Lane>,
    into: HalfBand,
    out: HalfBand,
    held: Option<f32>,
    ready: f32,
}

impl Tank {
    /// `springs`: 1 to 3. The first tank of a program takes some tenths of a second.
    pub fn new(count: usize, sample_rate: f64) -> Self {
        let rate = 0.5 * sample_rate;
        let modes: Vec<Mode> = springs()[..count]
            .iter()
            .flatten()
            .copied()
            .filter(|m| m.hz < 0.45 * rate)
            .collect();
        let mut new = Self {
            rate,
            lanes: vec![Lane::default(); modes.len().div_ceil(LANE)],
            modes,
            into: HalfBand::new(),
            out: HalfBand::new(),
            held: None,
            ready: 0.0,
        };
        let part = 1.0 / (count as f64).sqrt();
        for (k, m) in new.modes.iter().enumerate() {
            // The sum over samples stands for an integral over time.
            new.lanes[k / LANE].amplitude[k % LANE] =
                (part * m.amplitude * BAND.sqrt() / rate) as f32;
        }
        new.set(1.0, 1.0);
        new
    }

    /// Factors on the frequency of every mode and on the time it rings.
    pub fn set(&mut self, speed: f64, ring: f64) {
        for (k, m) in self.modes.iter().enumerate() {
            let hz = (m.hz * speed).min(0.49 * self.rate);
            let size = (-decay(m.hz) / (ring * self.rate)).exp();
            let (sin, cos) = (TAU * hz / self.rate).sin_cos();
            let lane = &mut self.lanes[k / LANE];
            lane.turn_re[k % LANE] = (size * cos) as f32;
            lane.turn_im[k % LANE] = (size * sin) as f32;
        }
    }

    /// Seconds until it has faded by 90 dB.
    pub fn ring_s(ring: f64) -> f64 {
        90.0 / 20.0 * core::f64::consts::LN_10 * ring / SIGMA
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let Some(before) = self.held.take() else {
            self.held = Some(x);
            return self.ready;
        };
        let x = self.into.down([before, x]);
        let mut sum = [0.0f32; LANE];
        for lane in &mut self.lanes {
            for k in 0..LANE {
                sum[k] += lane.amplitude[k] * lane.im[k];
                let re = lane.re[k] * lane.turn_re[k] - lane.im[k] * lane.turn_im[k];
                let im = lane.re[k] * lane.turn_im[k] + lane.im[k] * lane.turn_re[k];
                lane.re[k] = re + x;
                lane.im[k] = im;
            }
        }
        let [now, next] = self.out.up(sum.iter().sum());
        self.ready = next;
        now
    }

    pub fn reset(&mut self) {
        for lane in &mut self.lanes {
            lane.re = [0.0; LANE];
            lane.im = [0.0; LANE];
        }
        self.into.clear();
        self.out.clear();
        self.held = None;
        self.ready = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_agree_with_the_paper_and_with_a_matrix() {
        // The same equations as a matrix of 5200 rows, solved with numpy.
        let mut hz: Vec<f64> = fixed_modes(1.0, 7_000.0).iter().map(|m| m.hz).collect();
        hz.sort_by(f64::total_cmp);
        for (k, want) in [
            (0, 20.11117),
            (1, 28.44367),
            (2, 28.47179),
            (7, 80.43960),
            (600, 4024.25778),
            (603, 4033.10303),
        ] {
            assert!((hz[k] / want - 1.0).abs() < 3e-4, "{k}: {} {want}", hz[k]);
        }
        let below = |f: f64| hz.iter().filter(|&&x| x < f).count();
        assert_eq!((below(4_299.54), below(6_000.0)), (759, 800));
        // The paper's transition frequency: modes crowd below 4.3 kHz and are sparse above.
        assert!(below(4_300.0) - below(4_200.0) > 5 * (below(4_400.0) - below(4_300.0)));
    }

    fn answer(sample_rate: f64) -> Vec<f32> {
        let mut t = Tank::new(1, sample_rate);
        (0..(2.0 * sample_rate) as usize)
            .map(|n| t.process(if n == 0 { 1.0 } else { 0.0 }))
            .collect()
    }

    /// Time of the largest value of the band around `hz`, before `until` seconds.
    fn arrival(x: &[f32], sr: f64, hz: f64, until: f64) -> f64 {
        let width = (0.004 * sr) as usize;
        let level = |at: usize| {
            let (mut re, mut im) = (0.0, 0.0);
            for (k, v) in x[at..at + width].iter().enumerate() {
                let w = 1.0 - (TAU * k as f64 / width as f64).cos();
                let (s, c) = (TAU * hz * k as f64 / sr).sin_cos();
                re += w * c * f64::from(*v);
                im += w * s * f64::from(*v);
            }
            re.hypot(im)
        };
        let best = (0..(until * sr) as usize).max_by(|&a, &b| level(a).total_cmp(&level(b)));
        (best.unwrap() + width / 2) as f64 / sr
    }

    #[test]
    fn echoes_are_chirps_below_the_transition() {
        // Figure 7 of the paper: the first echo comes after about 20 ms at 1 kHz and rises to the
        // transition frequency within some hundredths of a second.
        let x = answer(48_000.0);
        let at = [1_000.0, 2_500.0, 3_500.0].map(|hz| arrival(&x, 48_000.0, hz, 0.07));
        assert!((0.012..0.03).contains(&at[0]), "{at:?}");
        assert!(at[1] > at[0] + 0.001 && at[2] > at[1] + 0.001, "{at:?}");
    }

    #[test]
    fn rings_for_two_seconds_alike_at_every_rate() {
        let power = |x: &[f32]| x.iter().map(|v| f64::from(v * v)).sum::<f64>();
        let mut whole = Vec::new();
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            let x = answer(sr);
            let part = |from: f64, to: f64| power(&x[(from * sr) as usize..(to * sr) as usize]);
            // 60 dB in 6.9 / 3 s for low frequencies, less for high ones.
            let fall = 10.0 * (part(0.2, 0.4) / part(1.2, 1.4)).log10();
            assert!((26.0..42.0).contains(&fall), "{sr}: {fall}");
            whole.push(power(&x));
        }
        // One sample is a shorter blow at a higher rate.
        for (w, sr) in whole.iter().zip([44_100.0, 48_000.0, 96_000.0]) {
            assert!(
                (10.0 * (w * sr / 48_000.0 / whole[1]).log10()).abs() < 0.5,
                "{whole:?}"
            );
        }
    }

    #[test]
    fn echoes_come_when_the_maker_says() {
        // 33 and 41 ms for a tank with two springs. A Fisher K-10 of the 1960s (recording under
        // CC0) answers in the band around 2.5 kHz after 32 to 33.5 and 42.5 ms.
        let sr = 48_000.0;
        let answer = |count| {
            let mut t = Tank::new(count, sr);
            (0..(0.06 * sr) as usize)
                .map(|n| t.process(if n == 0 { 1.0 } else { 0.0 }))
                .collect::<Vec<f32>>()
        };
        let (one, two) = (answer(1), answer(2));
        // Each of two springs gives its part of the power.
        let second: Vec<f32> = (two.iter().zip(&one))
            .map(|(b, a)| b * core::f32::consts::SQRT_2 - a)
            .collect();
        for (x, want) in [(&one, 0.033), (&second, 0.041)] {
            let at = arrival(x, sr, 2_500.0, 0.05);
            assert!((at / want - 1.0).abs() < 0.08, "{at} {want}");
        }
    }
}
