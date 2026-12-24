//! The maps vectorised across keys: plain loops over structure-of-arrays state, compiled for the
//! machine's vector unit through pulp's runtime dispatch. One lane is one key.

use crate::maps::{algebraic, algebraic_adaa, lorentz, lorentz_adaa, root, skewed_adaa};

/// Keys per group; 16 `f32` fill one AVX-512, two AVX2 or four NEON registers.
pub const LANES: usize = 16;
/// Bar modes per key in [`Kind::Voice`].
pub const MODES: usize = 4;
pub const BLOCK: usize = 64;

type Lane = [f32; LANES];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Algebraic,
    AlgebraicAdaa,
    SkewedAdaa,
    Lorentz,
    LorentzAdaa,
    /// Only the four resonators and their sum, as the yardstick.
    Bars,
    /// Resonators, sum and [`Kind::AlgebraicAdaa`].
    Voice,
}

#[derive(Debug, Clone, Copy)]
pub struct Group {
    /// Swing to widths, rest position in widths, strength of the pickup, skew.
    pub scale: Lane,
    pub rest: Lane,
    pub gain: Lane,
    pub skew: Lane,
    /// The previous position and its root.
    u: Lane,
    s: Lane,
    /// Complex one-poles in delta form: `z += z·(p - 1)`.
    re: [Lane; MODES],
    im: [Lane; MODES],
    dr: [Lane; MODES],
    di: [Lane; MODES],
}

impl Group {
    /// Keys `first..first + LANES`, all struck, with bar modes at the ratios of a clamped bar.
    pub fn struck(first: usize, fs: f64) -> Self {
        let mut g = Self {
            scale: [1.0; LANES],
            rest: [0.5; LANES],
            gain: [0.7; LANES],
            skew: [1.3; LANES],
            u: [0.5; LANES],
            s: [root(0.5); LANES],
            re: [[0.0; LANES]; MODES],
            im: [[0.0; LANES]; MODES],
            dr: [[0.0; LANES]; MODES],
            di: [[0.0; LANES]; MODES],
        };
        for l in 0..LANES {
            let f1 = 41.2 * 2f64.powf((first + l) as f64 / 12.0);
            for (m, (ratio, amp, t60)) in [
                (1.0, 1.0, 20.0),
                (1.002, 0.2, 10.0),
                (7.11, 0.1, 0.5),
                (20.25, 0.03, 0.2),
            ]
            .into_iter()
            .enumerate()
            {
                let f = f1 * ratio;
                if f > 0.45 * fs {
                    continue;
                }
                let r = 10f64.powf(-3.0 / (t60 * fs));
                let w = core::f64::consts::TAU * f / fs;
                g.dr[m][l] = (r * w.cos() - 1.0) as f32;
                g.di[m][l] = (r * w.sin()) as f32;
                g.im[m][l] = amp as f32;
            }
        }
        g
    }
}

/// Adds one block of every group's flux to `out`; `x` holds the bars' positions, one [`Lane`]
/// per group and sample (unused by the kinds that compute their own).
pub fn process(arch: pulp::Arch, kind: Kind, groups: &mut [Group], x: &[Lane], out: &mut [f32]) {
    arch.dispatch(
        #[inline(always)]
        || match kind {
            Kind::Algebraic => run(groups, x, out, |g, u, l| {
                let s = root(u);
                (g.s[l], g.u[l]) = (s, u);
                algebraic(s)
            }),
            Kind::AlgebraicAdaa => run(groups, x, out, algebraic_step),
            Kind::SkewedAdaa => run(groups, x, out, |g, u, l| {
                let y = skewed_adaa(u, g.u[l], g.skew[l]);
                g.u[l] = u;
                y
            }),
            Kind::Lorentz => run(groups, x, out, |_, u, _| lorentz(u)),
            Kind::LorentzAdaa => run(groups, x, out, |g, u, l| {
                let y = lorentz_adaa(u, g.u[l]);
                g.u[l] = u;
                y
            }),
            Kind::Bars => {
                for g in groups {
                    for o in out.iter_mut() {
                        *o += bars(g).iter().sum::<f32>();
                    }
                }
            }
            Kind::Voice => {
                for g in groups {
                    for o in out.iter_mut() {
                        let x = bars(g);
                        *o += lane(g, &x, algebraic_step);
                    }
                }
            }
        },
    );
}

#[inline(always)]
fn algebraic_step(g: &mut Group, u: f32, l: usize) -> f32 {
    let s = root(u);
    let y = algebraic_adaa(u, g.u[l], s, g.s[l]);
    (g.u[l], g.s[l]) = (u, s);
    y
}

#[inline(always)]
fn run(
    groups: &mut [Group],
    x: &[Lane],
    out: &mut [f32],
    f: impl Fn(&mut Group, f32, usize) -> f32 + Copy,
) {
    for (g, x) in groups.iter_mut().zip(x.chunks_exact(out.len())) {
        for (o, x) in out.iter_mut().zip(x) {
            *o += lane(g, x, f);
        }
    }
}

#[inline(always)]
fn lane(g: &mut Group, x: &Lane, f: impl Fn(&mut Group, f32, usize) -> f32) -> f32 {
    let mut y = [0.0; LANES];
    for l in 0..LANES {
        let u = g.rest[l] + g.scale[l] * x[l];
        y[l] = g.gain[l] * f(g, u, l);
    }
    // Pairwise, so that the sum vectorises without reordering.
    let mut n = LANES;
    while n > 1 {
        n /= 2;
        for l in 0..n {
            y[l] += y[l + n];
        }
    }
    y[0]
}

#[inline(always)]
fn bars(g: &mut Group) -> Lane {
    let mut x = [0.0; LANES];
    for m in 0..MODES {
        for (l, x) in x.iter_mut().enumerate() {
            let (re, im) = (g.re[m][l], g.im[m][l]);
            g.re[m][l] = re + (re * g.dr[m][l] - im * g.di[m][l]);
            g.im[m][l] = im + (re * g.di[m][l] + im * g.dr[m][l]);
            *x += g.re[m][l];
        }
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maps::Family;

    #[test]
    fn the_bank_computes_the_scalar_maps() {
        let x: Vec<Lane> = (0..BLOCK)
            .map(|n| core::array::from_fn(|l| 2.0 * (0.1 * (n * (l + 1)) as f32).sin()))
            .collect();
        for (kind, family, adaa) in [
            (Kind::Algebraic, Family::Algebraic, false),
            (Kind::AlgebraicAdaa, Family::Algebraic, true),
            (Kind::Lorentz, Family::Lorentz, false),
            (Kind::LorentzAdaa, Family::Lorentz, true),
        ] {
            let mut groups = [Group::struck(0, 48_000.0)];
            let mut out = [0.0; BLOCK];
            process(pulp::Arch::new(), kind, &mut groups, &x, &mut out);
            let mut before = [0.5f32; LANES];
            for n in 0..BLOCK {
                let want: f32 = (0..LANES)
                    .map(|l| {
                        let u = 0.5 + x[n][l];
                        let y = if adaa {
                            family.adaa(u, before[l])
                        } else {
                            family.map(u)
                        };
                        before[l] = u;
                        0.7 * y
                    })
                    .sum();
                assert!(
                    (out[n] - want).abs() < 2e-5,
                    "{kind:?} {n}: {} {want}",
                    out[n]
                );
            }
        }
    }
}
