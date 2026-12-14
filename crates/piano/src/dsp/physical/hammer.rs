//! The hammer: the velocity law, una corda weights and the safeguarded Newton solution of the
//! felt force, the exact discrete equations of `PhysicalPiano.jl` (`hammer_speed`,
//! `una_corda_weights`, `solve_hammer_force`), in `f64` throughout. Never panics: invalid
//! inputs yield a zero force instead of the Julia reference's `ArgumentError`.

/// Adjacent velocity layers, latched once per strike.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct PulseMix {
    lo: usize,
    fraction: f64,
}

impl PulseMix {
    pub(super) fn new(v: f64) -> Self {
        const V: [f64; 17] = [
            1., 8., 16., 24., 32., 40., 48., 56., 64., 72., 80., 88., 96., 104., 112., 120., 127.,
        ];
        let v = v.clamp(1., 127.);
        let hi = V.partition_point(|&x| x < v).max(1);
        Self {
            lo: hi - 1,
            fraction: (v - V[hi - 1]) / (V[hi] - V[hi - 1]),
        }
    }
}

/// Trim only trailing silence. In the treble the hammer may make contact again.
#[derive(Debug, Clone)]
pub(super) struct PulseBank(Vec<Vec<f32>>);

impl PulseBank {
    pub(super) fn new(raw: &[f32], rate: f64) -> Self {
        Self(
            raw.as_chunks::<480>()
                .0
                .iter()
                .map(|p| {
                    let end = p.iter().rposition(|&x| x != 0.).map_or(0, |i| i + 1);
                    let len = (end as f64 * rate / 48000.).ceil() as usize;
                    (0..len)
                        .map(|i| {
                            let t = i as f64 * 48000. / rate;
                            let j = t as usize;
                            let a = p.get(j).copied().unwrap_or_default();
                            let b = p.get(j + 1).copied().unwrap_or_default();
                            a + (b - a) * t.fract() as f32
                        })
                        .collect()
                })
                .collect(),
        )
    }

    fn layers(&self, k: usize, m: PulseMix) -> (&[f32], &[f32]) {
        let i = k * 17 + m.lo;
        (&self.0[i], &self.0[i + 1])
    }

    pub(super) fn len(&self, k: usize, m: PulseMix) -> u64 {
        let (a, b) = self.layers(k, m);
        (if m.fraction == 0. {
            a.len()
        } else if m.fraction == 1. {
            b.len()
        } else {
            a.len().max(b.len())
        }) as u64
    }

    pub(super) fn force(&self, k: usize, m: PulseMix, i: u64) -> f64 {
        let (a, b) = self.layers(k, m);
        let sample = |p: &[f32]| f64::from(p.get(i as usize).copied().unwrap_or_default());
        sample(a) * (1. - m.fraction) + sample(b) * m.fraction
    }
}

/// The hammer speed of MIDI velocity `v`: `v_min (v_max / v_min)^((min(v,127)/127)^γ)`, and 0
/// for a non-finite or non-positive velocity.
pub fn hammer_speed(v_min: f64, v_max: f64, gamma: f64, midi_vel: f64) -> f64 {
    if !midi_vel.is_finite() || midi_vel <= 0.0 {
        return 0.0;
    }
    v_min * (v_max / v_min).powf((midi_vel.min(127.0) / 127.0).powf(gamma))
}

/// The una corda weights of a key with `n` strings under soft pedal travel `soft` (NaN as up):
/// all strings equal, the last one lifted by the pedal. Returns the weights (all `n` used) and
/// their total.
pub fn una_corda_weights(n: usize, soft: f64) -> ([f64; 3], f64) {
    let soft = if soft.is_nan() {
        0.0
    } else {
        soft.clamp(0.0, 1.0)
    };
    let mut w = [1.0; 3];
    if n > 1 {
        w[n - 1] = 1.0 - soft;
    }
    let total = w[..n].iter().sum();
    (w, total)
}

/// Solves the monotone residual `F = K (δ − A F)^p (1 + α (v − B F))` for the felt force `F`
/// (`δ`: deformation, `v`: hammer-string relative velocity, `A = h/2 · B` with `B` the
/// coupled-bridge compliance, `K`: stiffness, `p`: exponent, `α`: hysteresis) by the reference's
/// safeguarded Newton iteration with bracket fallback: `(force, iterations, converged)`.
/// Invalid inputs never panic; they return `(0.0, 0, false)`.
pub fn solve_hammer_force(
    delta: f64,
    v: f64,
    a: f64,
    b: f64,
    k: f64,
    p: f64,
    alpha: f64,
) -> (f64, usize, bool) {
    let valid = |x: f64| x.is_finite();
    if !(valid(delta) && valid(v) && valid(a) && valid(b) && valid(k) && valid(p) && valid(alpha))
        || a < 0.0
        || b < 0.0
        || alpha < 0.0
        || k <= 0.0
        || p <= 1.0
    {
        return (0.0, 0, false);
    }
    const TOL: f64 = 1e-12;
    const MAX_ITER: usize = 30;
    let r = 1.0 + alpha * v;
    if delta <= 0.0 || (alpha > 0.0 && r <= 0.0) {
        return (0.0, 0, true);
    }
    let mut lo = 0.0;
    let hi_a = if a > 0.0 { delta / a } else { f64::INFINITY };
    let hi_b = if alpha > 0.0 && b > 0.0 {
        r / (alpha * b)
    } else {
        f64::INFINITY
    };
    let mut hi = hi_a.min(hi_b);
    let mut f = if hi.is_finite() {
        (k * delta.powf(p) * r).min(hi / 2.0)
    } else {
        k * delta.powf(p) * r
    };
    for i in 1..=MAX_ITER {
        let x = (delta - a * f).max(0.0);
        let y = (r - alpha * b * f).max(0.0);
        let elastic = k * x.powf(p);
        let residual = f - elastic * y;
        if residual.abs() <= TOL * f.max(1.0) || (hi.is_finite() && hi - lo <= TOL * f.max(1.0)) {
            return (f, i, true);
        }
        if residual > 0.0 {
            hi = f;
        } else {
            lo = f;
        }
        let slope = 1.0 + elastic * (alpha * b + if x > 0.0 { p * a * y / x } else { 0.0 });
        let candidate = f - residual / slope;
        f = if lo < candidate && candidate < hi {
            candidate
        } else {
            lo + (hi - lo) / 2.0
        };
    }
    (f, MAX_ITER, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speed_law_matches_the_reference() {
        // v_min (v_max/v_min)^((min(v,127)/127)^γ): the endpoints and a curved middle point
        let (v_min, v_max, gamma) = (0.07727617717189729, 19.41089809170191, 0.26);
        assert_eq!(hammer_speed(v_min, v_max, gamma, 0.0), 0.0);
        assert_eq!(hammer_speed(v_min, v_max, gamma, -3.0), 0.0);
        assert_eq!(hammer_speed(v_min, v_max, gamma, f64::NAN), 0.0);
        assert!((hammer_speed(v_min, v_max, gamma, 127.0) - v_max).abs() < 1e-12);
        assert!((hammer_speed(v_min, v_max, gamma, 200.0) - v_max).abs() < 1e-12);
        let at = |v: f64| hammer_speed(v_min, v_max, gamma, v);
        let want = v_min * (v_max / v_min).powf((64.0_f64 / 127.0).powf(gamma));
        assert!((at(64.0) - want).abs() < 1e-15);
        assert!(at(20.0) < at(64.0) && at(64.0) < at(127.0));
    }

    #[test]
    fn una_corda_lifts_only_the_last_string() {
        assert_eq!(una_corda_weights(1, 1.0).0[..1], [1.0]);
        let (w, total) = una_corda_weights(2, 0.25);
        assert_eq!(&w[..2], &[1.0, 0.75]);
        assert_eq!(total, 1.75);
        let (w, total) = una_corda_weights(3, f64::NAN);
        assert_eq!(&w[..3], &[1.0; 3]);
        assert_eq!(total, 3.0);
        let (w, total) = una_corda_weights(3, 2.0);
        assert_eq!(&w[..3], &[1.0, 1.0, 0.0]);
        assert_eq!(total, 2.0);
    }

    /// The residual is zero at the solution and the brackets hold on hard and soft strikes.
    #[test]
    fn the_force_solves_the_residual_and_respects_its_brackets() {
        let (mass, k, p) = (0.008, 1e9, 3.0);
        for &(delta, v) in &[
            (0.0001, 0.5),
            (0.001, 2.0),
            (0.002, 5.0),
            (1e-6, 0.01),
            (0.0005, 0.0),
        ] {
            let h = 1.0 / 48_000.0;
            let b = h / (2.0 * mass);
            let (f, iters, ok) = solve_hammer_force(delta, v, h / 2.0 * b, b, k, p, 0.0);
            assert!(ok, "({delta}, {v}): not converged in {iters}");
            assert!(
                f >= 0.0 && f <= delta / (h / 2.0 * b) + 1e-12,
                "({delta}, {v}): {f}"
            );
            let elastic = k * (delta - h / 2.0 * b * f).max(0.0).powf(p);
            let residual = f - elastic;
            assert!(
                residual.abs() <= 1e-9 * f.max(1.0),
                "({delta}, {v}): residual {residual}, force {f}"
            );
        }
        // out of contact: zero force, converged, no iterations
        assert_eq!(
            solve_hammer_force(-0.001, 1.0, 1e-6, 1e-6, k, p, 0.1),
            (0.0, 0, true)
        );
        // hysteresis keeps the force positive while the hammer recedes
        let (_, _, ok) = solve_hammer_force(0.001, -0.5, 1e-7, 1e-7, k, p, 0.5);
        assert!(ok);
    }

    #[test]
    fn invalid_inputs_are_safe() {
        for (d, v, a, b, k, p, al) in [
            (f64::NAN, 1.0, 1.0, 1.0, 1.0, 3.0, 0.0),
            (0.001, f64::NAN, 1.0, 1.0, 1.0, 3.0, 0.0),
            (0.001, 1.0, f64::NAN, 1.0, 1.0, 3.0, 0.0),
            (0.001, 1.0, 1.0, -1.0, 1.0, 3.0, 0.0),
            (0.001, 1.0, 1.0, 1.0, 0.0, 3.0, 0.0),
            (0.001, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0),
            (0.001, 1.0, 1.0, 1.0, 1.0, 3.0, -1.0),
            (f64::INFINITY, f64::INFINITY, 1.0, 1.0, 1.0, 3.0, 0.0),
        ] {
            assert_eq!(solve_hammer_force(d, v, a, b, k, p, al), (0.0, 0, false));
        }
    }
}

#[test]
fn pulse_layers_preserve_gaps_and_interpolate_in_time_and_velocity() {
    let mut raw = vec![0.; 17 * 480];
    raw[0] = 1.;
    raw[480] = 3.;
    raw[482] = 6.;
    raw[16 * 480] = 9.;
    let bank = PulseBank::new(&raw, 96000.);
    let at = |v, i| bank.force(0, PulseMix::new(v), i);
    assert_eq!(at(1., 0), 1.);
    assert_eq!(at(4.5, 0), 2.);
    assert_eq!(at(8., 1), 1.5);
    assert_eq!(at(8., 2), 0.);
    assert_eq!(at(8., 4), 6.);
    assert_eq!(at(127., 0), 9.);
    assert_eq!(at(127., 960), 0.);
    raw[479] = 2.;
    let full = PulseBank::new(&raw, 44100.);
    let low = PulseMix::new(1.);
    assert_eq!(full.len(0, low), 441);
    assert!(full.force(0, low, 440) > 0.);
    assert_eq!(full.force(0, low, 441), 0.);
}
