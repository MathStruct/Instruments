//! One mode of a bar, stepped exactly: `q'' + 2σ q' + W² q = a F(t)`.
//!
//! The state is the mode's place `q` and `w = q'/W`. A step of the free motion is a 2×2 matrix,
//! kept as its difference from 1 so that `f32` holds the pitch of low notes at high rates.

use core::f64::consts::PI;

/// Nodes and weights of Gauss's rule with five points on [0, 1].
const GAUSS: [(f64, f64); 5] = [
    (0.046_910_077_030_668_004, 0.118_463_442_528_094_54),
    (0.230_765_344_947_158_45, 0.239_314_335_249_683_24),
    (0.5, 0.284_444_444_444_444_44),
    (0.769_234_655_052_841_6, 0.239_314_335_249_683_24),
    (0.953_089_922_969_332, 0.118_463_442_528_094_54),
];

/// Mean of `f` over [0, 1].
pub(super) fn mean<const N: usize>(f: impl Fn(f64) -> [f64; N]) -> [f64; N] {
    let mut sum = [0.0; N];
    for (x, weight) in GAUSS {
        for (s, y) in sum.iter_mut().zip(f(x)) {
            *s += weight * y;
        }
    }
    sum
}

/// What a mode is, without the damper. `w` is `W` (rad/s), 0 for a mode that is left out.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Oscillator {
    pub w: f64,
    pub decay: f64,
    pub amp: f64,
}

/// The difference of a step's matrix from 1. The lower left element is `-across`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Step {
    pub place: f64,
    pub across: f64,
    pub speed: f64,
}

impl Oscillator {
    /// From frequency (Hz) and decay (s for 60 dB). Left out at `limit` Hz and above.
    pub fn new(freq: f64, t60: f64, amp: f64, limit: f64) -> Self {
        if freq >= limit {
            return Self::default();
        }
        let decay = 1000_f64.ln() / t60;
        Self {
            w: (core::f64::consts::TAU * freq).hypot(decay),
            decay,
            amp,
        }
    }

    /// The free motion after `t` seconds, with `extra` decay (1/s) from a damper, which leaves `W`:
    /// `e^(-σt) cos ωt`, `e^(-σt) sin(ωt)/ω` and `σ`. Without a swing (a lowered tuning can take it
    /// from a damped mode) cosine and sine turn into their hyperbolic counterparts.
    fn free(&self, extra: f64, t: f64) -> [f64; 3] {
        let decay = self.decay + extra;
        let square = (self.w - decay) * (self.w + decay);
        if square > 0.0 {
            let swing = square.sqrt();
            let (sin, cos) = (swing * t).sin_cos();
            let e = (-decay * t).exp();
            return [e * cos, e * sin / swing, decay];
        }
        let apart = (-square).sqrt();
        // The slower root, written so that nothing cancels.
        let slow = self.w * self.w / (decay + apart);
        let (a, b) = ((-slow * t).exp(), (-(decay + apart) * t).exp());
        let sine = if apart * t > 1e-6 {
            (a - b) / (2.0 * apart)
        } else {
            t * a
        };
        [(a + b) / 2.0, sine, decay]
    }

    /// The free motion over `dt` seconds.
    pub fn step(&self, extra: f64, dt: f64) -> Step {
        if self.w == 0.0 {
            return Step::default();
        }
        let [cos, sin, decay] = self.free(extra, dt);
        Step {
            place: cos + decay * sin - 1.0,
            across: self.w * sin,
            speed: cos - decay * sin - 1.0,
        }
    }

    /// What a force `sin(rate·s)` and one `cos(rate·s)`, acting from the start of a step for
    /// `long` ≤ `dt` seconds, leave in `(q, w)` at its end: `[sin → q, w, cos → q, w]`.
    pub fn driven(&self, rate: f64, long: f64, dt: f64) -> [f64; 4] {
        if self.w == 0.0 {
            return [0.0; 4];
        }
        mean(|x| {
            let s = x * long;
            let [cos, sin, decay] = self.free(0.0, dt - s);
            let kick = self.amp * long;
            let place = kick * sin;
            let speed = kick * (cos - decay * sin) / self.w;
            let (sin, cos) = (rate * s).sin_cos();
            [sin * place, sin * speed, cos * place, cos * speed]
        })
    }
}

/// The half-sine force of one strike over its contact time, sampled step by step.
#[derive(Debug, Clone, Copy)]
pub(super) struct Pulse<const M: usize> {
    /// Steps left that the force fills; the last, partial one comes after them.
    whole: u64,
    /// Force at the start of the step, `[sin, cos]` of the phase times the peak, and its turn.
    phase: [f64; 2],
    turn: [f64; 2],
    /// Phase per second, length of the last step's force and of a step (s).
    rate: f64,
    rest: f64,
    dt: f64,
    full: [[f64; 4]; M],
    last: [[f64; 4]; M],
}

impl<const M: usize> Pulse<M> {
    /// A strike of `impulse` over `contact` seconds; call at the start of the first step.
    pub fn new(modes: &[Oscillator; M], impulse: f64, contact: f64, dt: f64) -> Self {
        let rate = PI / contact;
        let whole = (contact / dt).floor();
        let rest = (contact - whole * dt).max(0.0);
        let (sin, cos) = (rate * dt).sin_cos();
        // With this peak the pulse's area is the impulse.
        let peak = impulse * rate / 2.0;
        let mut pulse = Self {
            whole: whole as u64,
            phase: [0.0, peak],
            turn: [sin, cos],
            rate,
            rest,
            dt,
            full: [[0.0; 4]; M],
            last: [[0.0; 4]; M],
        };
        pulse.retune(modes);
        pulse
    }

    /// The rest of the push meets other modes.
    pub fn retune(&mut self, modes: &[Oscillator; M]) {
        self.full = modes.map(|m| m.driven(self.rate, self.dt, self.dt));
        self.last = modes.map(|m| m.driven(self.rate, self.rest, self.dt));
    }

    /// Adds this step's push to each mode by `add(mode, q, w)`. `false` once the hammer has left.
    pub fn push(&mut self, mut add: impl FnMut(usize, f64, f64)) -> bool {
        let gains = if self.whole > 0 {
            &self.full
        } else {
            &self.last
        };
        let [s, c] = self.phase;
        // sin(φ + rate·s) = sin φ cos(rate·s) + cos φ sin(rate·s)
        for (m, g) in gains.iter().enumerate() {
            add(m, c * g[0] + s * g[2], c * g[1] + s * g[3]);
        }
        if self.whole == 0 {
            return false;
        }
        self.whole -= 1;
        let [sin, cos] = self.turn;
        self.phase = [s * cos + c * sin, c * cos - s * sin];
        // A contact of whole steps has no last, partial one.
        self.whole > 0 || self.rest > 1e-9 * self.dt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The equation itself, integrated by Runge and Kutta's rule in 40 small steps per step.
    fn integrated(
        m: Oscillator,
        extra_after: (usize, f64),
        force: impl Fn(f64) -> f64,
        dt: f64,
        n: usize,
    ) -> Vec<[f64; 2]> {
        let (mut q, mut v) = (0.0, 0.0);
        let h = dt / 40.0;
        let mut out = vec![];
        for i in 0..n {
            out.push([q, v / m.w]);
            let decay = m.decay
                + if i >= extra_after.0 {
                    extra_after.1
                } else {
                    0.0
                };
            for j in 0..40 {
                let t = i as f64 * dt + f64::from(j) * h;
                let f = |t: f64, q: f64, v: f64| {
                    [v, m.amp * force(t) - 2.0 * decay * v - m.w * m.w * q]
                };
                let a = f(t, q, v);
                let b = f(t + h / 2.0, q + a[0] * h / 2.0, v + a[1] * h / 2.0);
                let c = f(t + h / 2.0, q + b[0] * h / 2.0, v + b[1] * h / 2.0);
                let d = f(t + h, q + c[0] * h, v + c[1] * h);
                q += h / 6.0 * (a[0] + 2.0 * b[0] + 2.0 * c[0] + d[0]);
                v += h / 6.0 * (a[1] + 2.0 * b[1] + 2.0 * c[1] + d[1]);
            }
        }
        out
    }

    #[test]
    fn steps_follow_the_equation_of_motion() {
        let dt = 1.0 / 96_000.0;
        // The hammer leaves within a step; one contact is shorter than a step, and one bar swings
        // in time with the pulse.
        for (freq, contact) in [
            (41.2, 2.5e-3),
            (2637.0, 0.35e-3),
            (18_000.0, 0.4e-3),
            (500.0, 1e-3),
            (3000.0, 7e-6),
        ] {
            let m = Oscillator::new(freq, 0.3, 0.7, 40_000.0);
            let (impulse, lands) = (2.0, 400);
            let force = |t: f64| {
                if t < contact {
                    impulse * PI / contact / 2.0 * (PI * t / contact).sin()
                } else {
                    0.0
                }
            };
            let expected = integrated(m, (lands, 90.0), force, dt, 800);
            let peak = expected.iter().fold(0.0_f64, |p, x| p.max(x[0].abs()));
            let mut pulse = Some(Pulse::new(&[m], impulse, contact, dt));
            let [mut q, mut w] = [0.0, 0.0];
            for (i, e) in expected.iter().enumerate() {
                // The integration itself is good to about 1e-3 where the force ends in a small step.
                assert!(
                    (q - e[0]).abs() < 2e-3 * peak && (w - e[1]).abs() < 2e-3 * peak,
                    "{freq} Hz, step {i}: {q} {w}, not {e:?} (peak {peak})"
                );
                let s = m.step(if i >= lands { 90.0 } else { 0.0 }, dt);
                (q, w) = (
                    q + s.place * q + s.across * w,
                    w - s.across * q + s.speed * w,
                );
                if let Some(p) = &mut pulse
                    && !p.push(|_, a, b| {
                        q += a;
                        w += b;
                    })
                {
                    pulse = None;
                }
            }
        }
    }

    #[test]
    fn heavy_decay_keeps_its_swing() {
        // 10 Hz under a decay of 6908 per second: against the solution written out.
        let (dt, d, f) = (1e-4, 1000_f64.ln() / 1e-3, 10.0);
        let m = Oscillator::new(f, 1e-3, 1.0, 1e4);
        let s = m.step(0.0, dt);
        let (sin, cos) = (core::f64::consts::TAU * f * dt).sin_cos();
        let e = (-d * dt).exp();
        let lean = d / (core::f64::consts::TAU * f) * sin;
        assert!((s.place + 1.0 - e * (cos + lean)).abs() < 1e-9);
        assert!((s.speed + 1.0 - e * (cos - lean)).abs() < 1e-9);
    }

    #[test]
    fn a_damper_stronger_than_the_swing_lets_the_mode_creep_back() {
        // Against the sum of two decays, from place 1 at rest: a e^(-r t) + b e^(-s t).
        let dt = 1e-3;
        let m = Oscillator::new(25.0, 1.0, 1.0, 1e4);
        for extra in [500.0, m.w - m.decay, m.w - m.decay + 1e-9] {
            let d = m.decay + extra;
            let step = m.step(extra, dt);
            let mut state = [1.0, 0.0];
            for _ in 0..20 {
                let [q, w] = state;
                state = [
                    q + step.place * q + step.across * w,
                    w - step.across * q + step.speed * w,
                ];
            }
            let t = 20.0 * dt;
            let apart = (d * d - m.w * m.w).max(0.0).sqrt();
            let expected = if apart < 1e-3 {
                (1.0 + d * t) * (-d * t).exp()
            } else {
                let (r, s) = (d - apart, d + apart);
                (s * (-r * t).exp() - r * (-s * t).exp()) / (s - r)
            };
            assert!(
                (state[0] - expected).abs() < 1e-6,
                "{extra}: {} {expected}",
                state[0]
            );
        }
    }

    #[test]
    fn a_contact_of_whole_steps_ends_with_them() {
        let m = Oscillator::new(100.0, 1.0, 1.0, 1e4);
        let steps = |contact: f64| {
            let mut p = Pulse::new(&[m], 1.0, contact, 0.25);
            (1..).find(|_| !p.push(|_, _, _| {})).unwrap()
        };
        assert_eq!(
            [steps(1.0), steps(1.1), steps(0.1), steps(0.25)],
            [4, 5, 1, 1]
        );
    }

    #[test]
    fn a_mode_beyond_the_limit_does_nothing() {
        let m = Oscillator::new(20_000.0, 1.0, 1.0, 20_000.0);
        assert_eq!(m.step(0.0, 1e-5), Step::default());
        assert_eq!(m.driven(1.0, 1e-5, 1e-5), [0.0; 4]);
    }
}
