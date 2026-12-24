//! E-010's method: one set of modes of the whole string, tip and anvil as springs at one point,
//! the yarn as `K` dashpots. A port of `training/src/epiano/ClavinetString.jl` with single
//! precision sums, to time it.

use super::{LANES, Lane};

const ZERO: Lane = [0.0; LANES];

/// Values from E-007 (assumed there): length ratio, travel, stiffnesses, losses, yarn.
pub struct Wire {
    pub f0: f64,
    pub b: f64,
    pub speaking: f64,
    pub mass: f64,
}

pub const WIRES: [(&str, Wire); 3] = [
    (
        "F1",
        Wire {
            f0: 43.65,
            b: 5e-4,
            speaking: 0.60,
            mass: 6e-3,
        },
    ),
    (
        "D3",
        Wire {
            f0: 146.8,
            b: 9e-5,
            speaking: 0.50,
            mass: 1.5e-3,
        },
    ),
    (
        "F5",
        Wire {
            f0: 698.5,
            b: 9e-5,
            speaking: 0.25,
            mass: 0.6e-3,
        },
    ),
];

const DEPTH: f64 = 1e-3;
const TIP: f64 = 3e3;
const ANVIL: f64 = 3e5;
const REST: f64 = 2e-3;

/// Sixteen modes: state, the step `z += (step - 1) z`, and what forces add.
#[derive(Clone)]
struct Group<const K: usize> {
    q: Lane,
    p: Lane,
    qq: Lane,
    qp: Lane,
    pq: Lane,
    pp: Lane,
    at: Lane,
    fq: Lane,
    fp: Lane,
    out: Lane,
    yarn: [Lane; K],
    yq: [Lane; K],
    yp: [Lane; K],
}

#[derive(Clone)]
pub struct Whole<const K: usize> {
    groups: Vec<Group<K>>,
    pub modes: usize,
    y0: [[f32; K]; K],
    yf: [f32; K],
    ay: [f32; K],
    give: f64,
    rest: f64,
    pub press: f64,
    y: f64,
    w: f64,
    pub force: f64,
}

impl<const K: usize> Whole<K> {
    pub fn new(s: &Wire, fs: f64, fmax: f64) -> Self {
        use std::f64::consts::PI;
        let whole = s.speaking / 0.84;
        let anvil = whole - s.speaking;
        let c = 2.0 * s.speaking * s.f0;
        let tension = s.mass * c * c;
        let kappa = c * s.speaking * s.b.sqrt() / PI;
        let bending = s.mass * kappa * kappa;
        let (dt, m) = (1.0 / fs, s.mass * whole / 2.0);
        let omega = |k: f64| ((tension * k * k + bending * k.powi(4)) / s.mass).sqrt();
        let modes = (1..)
            .take_while(|&n| n == 1 || omega(n as f64 * PI / whole) < 2.0 * PI * fmax)
            .count();
        let width = 0.5 * anvil / K.max(1) as f64;
        let r = 2.0 * 250.0 * s.mass * width / dt;
        let mut groups = vec![
            Group {
                q: ZERO,
                p: ZERO,
                qq: ZERO,
                qp: ZERO,
                pq: ZERO,
                pp: ZERO,
                at: ZERO,
                fq: ZERO,
                fp: ZERO,
                out: ZERO,
                yarn: [ZERO; K],
                yq: [ZERO; K],
                yp: [ZERO; K],
            };
            modes.div_ceil(LANES)
        ];
        let (mut own, mut computed) = (0.0, 0.0);
        let (mut gyy, mut gya) = ([[0.0; K]; K], [0.0; K]);
        for n in 0..modes {
            let k = (n + 1) as f64 * PI / whole;
            let (w, sigma) = (omega(k), 0.4 + 2e-4 * k * k);
            let wd = (w * w - sigma * sigma).sqrt();
            let e = (-sigma * dt).exp();
            let (sn, cs) = (wd * dt).sin_cos();
            let a = e * (cs + sigma / wd * sn);
            let b = e * sn / wd;
            let gq = (1.0 - a) / (m * w * w);
            let phi = (k * anvil).sin();
            let (g, l) = (&mut groups[n / LANES], n % LANES);
            g.qq[l] = (a - 1.0) as f32;
            g.qp[l] = b as f32;
            g.pq[l] = (-w * w * b) as f32;
            g.pp[l] = (e * (cs - sigma / wd * sn) - 1.0) as f32;
            g.at[l] = phi as f32;
            g.fq[l] = (phi * gq) as f32;
            g.fp[l] = (phi * b / m) as f32;
            g.out[l] = (k * (whole - 0.21 * s.speaking)).sin() as f32;
            own += phi * phi * gq;
            computed += phi * phi / (m * w * w);
            let psi: [f64; K] =
                std::array::from_fn(|i| (k * (0.1 * anvil + (i as f64 + 0.5) * width)).sin());
            for i in 0..K {
                g.yarn[i][l] = psi[i] as f32;
                g.yq[i][l] = (psi[i] * gq) as f32;
                g.yp[i][l] = (psi[i] * b / m) as f32;
                gya[i] += psi[i] * phi * gq;
                for j in 0..K {
                    gyy[i][j] += psi[i] * psi[j] * gq;
                }
            }
        }
        // Y = Y0 (way moved freely) + YF F, with Y0 = -(1 + R Gyy)^-1 R.
        let mut y0 = inverse(std::array::from_fn(|i| {
            std::array::from_fn(|j| r * gyy[i][j] + f64::from(u8::from(i == j)))
        }));
        y0.iter_mut().flatten().for_each(|x| *x *= -r);
        let yf: [f64; K] = std::array::from_fn(|i| (0..K).map(|j| y0[i][j] * gya[j]).sum());
        let ay: [f64; K] = std::array::from_fn(|j| (0..K).map(|i| y0[i][j] * gya[i]).sum());
        let l = (tension / bending).sqrt();
        let bend = (-2.0 * l * anvil).exp_m1() * (-2.0 * l * s.speaking).exp_m1()
            / (-2.0 * l * (-2.0 * l * whole).exp_m1());
        let rest = ((anvil * s.speaking / whole - bend) / tension - computed).max(0.0);
        let yarn: f64 = (0..K).map(|i| gya[i] * yf[i]).sum();
        Self {
            groups,
            modes,
            y0: y0.map(|x| x.map(|x| x as f32)),
            yf: yf.map(|x| x as f32),
            ay: ay.map(|x| x as f32),
            give: own + 2.0 * rest + yarn,
            rest,
            press: 2.0 * tension * (1.0 / anvil + 1.0 / s.speaking) * DEPTH / TIP,
            y: 0.0,
            w: 0.0,
            force: 0.0,
        }
    }

    /// Height of the tip after a strike at 0 with 2 m/s and a release with 1 m/s.
    pub fn face(&self, t: f64, release: f64) -> f64 {
        let low = -(DEPTH + self.press);
        if t <= release {
            (-2.0 * t).max(low)
        } else {
            (low + t - release).min(REST)
        }
    }

    /// One sample; returns the string's velocity at the pickup.
    #[inline(always)]
    pub fn step(&mut self, face: f64) -> f32 {
        let mut at = ZERO;
        let mut ways = [ZERO; K];
        for g in &mut self.groups {
            for l in 0..LANES {
                let (q, p) = (g.q[l], g.p[l]);
                let d = g.qq[l] * q + g.qp[l] * p;
                g.q[l] = q + d;
                g.p[l] = p + (g.pq[l] * q + g.pp[l] * p);
                at[l] += g.at[l] * g.q[l];
                for i in 0..K {
                    ways[i][l] += g.yarn[i][l] * d;
                }
            }
        }
        let way: [f32; K] = std::array::from_fn(|i| ways[i].iter().sum());
        let mut fy = f64::from(at.iter().sum::<f32>());
        for i in 0..K {
            fy += f64::from(self.ay[i] * way[i]);
        }
        let (before, free) = (self.y, fy - self.w);
        let mut f = contact(free, before, self.give, face);
        self.y = free + self.give * f;
        self.w = 2.0 * self.rest * f - self.w;
        if f == 0.0 {
            let give = self.give - self.rest;
            f = contact(fy, before, give, face);
            self.y = fy + give * f;
            self.w = self.rest * f;
        }
        self.force = f;
        let f = f as f32;
        let pull: [f32; K] = std::array::from_fn(|i| {
            self.yf[i] * f + (0..K).map(|j| self.y0[i][j] * way[j]).sum::<f32>()
        });
        let mut out = ZERO;
        for g in &mut self.groups {
            for l in 0..LANES {
                let (mut q, mut p) = (g.fq[l] * f, g.fp[l] * f);
                for i in 0..K {
                    q += g.yq[i][l] * pull[i];
                    p += g.yp[i][l] * pull[i];
                }
                g.q[l] += q;
                g.p[l] += p;
                out[l] += g.out[l] * g.p[l];
            }
        }
        out.iter().sum()
    }
}

/// Difference quotient of `max(x, 0)^2 / 2` between `a` and `b`.
#[inline(always)]
fn part(b: f64, a: f64) -> f64 {
    let (p, o) = (b.max(0.0), a.max(0.0));
    let ratio = if a == b {
        f64::from(u8::from(b > 0.0))
    } else {
        (p - o) / (b - a)
    };
    (p + o) / 2.0 * ratio
}

/// Force with `y = free + give F` and the springs' energy balanced over the step.
#[inline(always)]
fn contact(free: f64, before: f64, give: f64, face: f64) -> f64 {
    let force =
        |y: f64| ANVIL * part(-DEPTH - y, -DEPTH - before) - TIP * part(y - face, before - face);
    let f0 = force(free);
    if f0 == 0.0 {
        return 0.0;
    }
    let end = free + give * f0;
    let (mut lo, mut hi) = (free.min(end), free.max(end));
    let mut y = (lo + hi) / 2.0;
    for _ in 0..60 {
        let g = y - free - give * force(y);
        if g > 0.0 {
            hi = y;
        } else {
            lo = y;
        }
        let slope = (force(y + 1e-9) - force(y - 1e-9)) / 2e-9;
        let mut next = y - g / (1.0 - give * slope);
        if !(lo < next && next < hi) {
            next = (lo + hi) / 2.0;
        }
        // Far below what single precision resolves in the sums.
        if (next - y).abs() < 1e-13 {
            break;
        }
        y = next;
    }
    force(y)
}

/// Gauss-Jordan; the matrix is one plus a positive one.
fn inverse<const K: usize>(mut a: [[f64; K]; K]) -> [[f64; K]; K] {
    let mut b: [[f64; K]; K] =
        std::array::from_fn(|i| std::array::from_fn(|j| f64::from(u8::from(i == j))));
    for i in 0..K {
        let d = a[i][i];
        a[i].iter_mut().chain(&mut b[i]).for_each(|x| *x /= d);
        for j in (0..K).filter(|&j| j != i) {
            let m = a[j][i];
            for c in 0..K {
                a[j][c] -= m * a[i][c];
                b[j][c] -= m * b[i][c];
            }
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every 97th sample of 0.25 s from the Julia model: 48 kHz, modes to 18 kHz, strike 2 m/s,
    /// release after 0.1 s with 1 m/s, velocity at 21 % of the speaking part.
    #[test]
    fn follows_the_julia_model() {
        for ((name, wire), golden) in WIRES.iter().zip(include!("contact_golden.in")) {
            let mut s = Whole::<8>::new(wire, 48_000.0, 18_000.0);
            let out: Vec<f32> = (1..=12_000)
                .map(|i| {
                    let face = s.face(f64::from(i) / 48_000.0, 0.1);
                    s.step(face)
                })
                .collect();
            let (mut off, mut all) = (0.0, 0.0);
            for (x, y) in out.iter().skip(96).step_by(97).zip(golden) {
                off += (f64::from(*x) - y).powi(2);
                all += y * y;
            }
            let error = (off / all).sqrt();
            println!("{name}: {} modes, relative error {error:.1e}", s.modes);
            assert!(error < 1e-2, "{name}: {error}");
        }
    }
}
