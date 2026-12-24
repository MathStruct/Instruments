//! Spike E-007: cost of a Clavinet string as decaying modes, of the projection when the key is
//! released, and of a waveguide. The sound is judged by `training/scripts/e007_clavinet_string.jl`.
//!
//! `cargo run --release -p clavinet-string`

mod contact;

use contact::{WIRES, Whole};
use std::hint::black_box;
use std::time::Instant;

const LANES: usize = 16;
const BLOCK: usize = 64;
type Lane = [f32; LANES];

/// Sixteen modes in delta form: `z += z·(p - 1)`.
#[derive(Clone, Default)]
struct Modes {
    re: Lane,
    im: Lane,
    dr: Lane,
    di: Lane,
    at: Lane,
}

fn string(modes: usize) -> Vec<Modes> {
    let mut all = vec![Modes::default(); modes.div_ceil(LANES)];
    for n in 0..modes {
        let (g, l) = (&mut all[n / LANES], n % LANES);
        let w = core::f32::consts::TAU * 43.65 * (n + 1) as f32 / 48_000.0;
        let r = 0.999_98f32;
        (g.dr[l], g.di[l]) = (r * w.cos() - 1.0, r * w.sin());
        (g.im[l], g.at[l]) = (1.0 / (n + 1) as f32, 0.5);
    }
    all
}

#[inline(always)]
fn ring(string: &mut [Modes], out: &mut [f32]) {
    for g in string {
        for o in out.iter_mut() {
            let mut y: Lane = [0.0; LANES];
            for l in 0..LANES {
                let (re, im) = (g.re[l], g.im[l]);
                g.re[l] = re + (re * g.dr[l] - im * g.di[l]);
                g.im[l] = im + (re * g.di[l] + im * g.dr[l]);
                y[l] = g.re[l] * g.at[l];
            }
            let mut n = LANES;
            while n > 1 {
                n /= 2;
                for l in 0..n {
                    y[l] += y[l + n];
                }
            }
            *o += y[0];
        }
    }
}

/// The released modes' positions and velocities from the held ones': two products with one
/// matrix, stored by columns so that the inner loop runs along the released modes.
#[inline(always)]
fn project(matrix: &[f32], held: &[[f32; 2]], released: &mut [[f32; 2]]) {
    let m = released.len();
    for (column, h) in matrix.chunks_exact(m).zip(held) {
        for (r, &c) in released.iter_mut().zip(column) {
            r[0] += c * h[0];
            r[1] += c * h[1];
        }
    }
}

/// Two delay lines, `M` equal allpasses, a one-pole loss and a fractional delay.
struct Guide<const M: usize> {
    right: Vec<f32>,
    left: Vec<f32>,
    at: usize,
    x: [f32; M],
    y: [f32; M],
    frac: [f32; 2],
    lp: f32,
}

impl<const M: usize> Guide<M> {
    fn new(len: usize) -> Self {
        let mut right = vec![0.0; len];
        right[len / 2] = 1.0;
        Self {
            right,
            left: vec![0.0; len],
            at: 0,
            x: [0.0; M],
            y: [0.0; M],
            frac: [0.0; 2],
            lp: 0.0,
        }
    }

    #[inline(always)]
    fn run(&mut self, out: &mut [f32]) {
        let n = self.right.len();
        for o in out {
            let mut v = self.right[self.at];
            for m in 0..M {
                let z = -0.4 * (v - self.y[m]) + self.x[m];
                (self.x[m], self.y[m]) = (v, z);
                v = z;
            }
            let z = 0.2 * (v - self.frac[1]) + self.frac[0];
            self.frac = [v, z];
            self.lp += 0.8 * (0.999 * z - self.lp);
            self.right[self.at] = -0.98 * self.left[self.at];
            self.left[self.at] = -self.lp;
            self.at = if self.at + 1 == n { 0 } else { self.at + 1 };
            let tap = |k: usize| {
                if self.at + k >= n {
                    self.at + k - n
                } else {
                    self.at + k
                }
            };
            *o += self.right[tap(n / 5)] + self.left[tap(n - n / 5)];
        }
    }
}

/// Median and slowest of 200 batches of 20 calls, in ns per call; `fresh` sets each batch up.
fn time<S>(fresh: impl Fn() -> S, mut call: impl FnMut(&mut S)) -> (f64, f64) {
    let mut times: Vec<f64> = (0..200)
        .map(|_| {
            let mut state = fresh();
            let t = Instant::now();
            for _ in 0..20 {
                call(&mut state);
            }
            t.elapsed().as_nanos() as f64 / 20.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    (times[100], times[199])
}

fn waveguide<const M: usize>(delay: usize) -> (f64, f64) {
    time(
        || (Guide::<M>::new(delay), [0.0f32; BLOCK]),
        |(g, o)| g.run(black_box(o)),
    )
}

/// E-010's string over blocks: held (in contact) and 20 ms after the key went up.
fn whole<const K: usize>(arch: pulp::Arch, wire: &contact::Wire, release: f64) -> (f64, f64) {
    let mut start = Whole::<K>::new(wire, 48_000.0, 18_000.0);
    let from = 5_760; // 0.12 s
    for i in 1..=from {
        let face = start.face(f64::from(i) / 48_000.0, release);
        start.step(face);
    }
    let face = start.face(0.12, release);
    time(
        || (start.clone(), [0.0f32; BLOCK]),
        |(s, out)| {
            arch.dispatch(
                #[inline(always)]
                || {
                    for o in out.iter_mut() {
                        *o = s.step(black_box(face));
                    }
                },
            );
            black_box(out);
        },
    )
}

fn main() {
    let arch = pulp::Arch::new();
    println!("48 kHz, {BLOCK}-sample blocks; ns per sample (or per release), median (slowest)\n");
    println!("| String | Released modes | Waveguide | Projection, once per release |");
    println!("| --- | --- | --- | --- |");
    let out = [0.0f32; BLOCK];
    let per = |(a, b): (f64, f64)| format!("{:.1} ({:.1})", a / BLOCK as f64, b / BLOCK as f64);
    // Modes below 16 kHz and allpasses per string as in the Julia comparison.
    for (name, held, released, delay) in [
        ("F1", 123, 147, 550),
        ("D3", 84, 101, 180),
        ("F5", 22, 26, 40),
    ] {
        let modes = time(
            || (string(released), out),
            |(s, out)| {
                arch.dispatch(
                    #[inline(always)]
                    || ring(black_box(s), out),
                );
                black_box(out);
            },
        );
        let guide = if name == "F5" {
            waveguide::<1>(delay)
        } else {
            waveguide::<32>(delay)
        };
        let matrix = vec![0.01f32; held * released];
        let from = vec![[1.0f32, 0.5]; held];
        let (a, b) = time(
            || vec![[0.0f32; 2]; released],
            |to| {
                arch.dispatch(
                    #[inline(always)]
                    || project(black_box(&matrix), black_box(&from), to),
                );
                black_box(to);
            },
        );
        println!(
            "| {name} | {} | {} | {a:.0} ({b:.0}) |",
            per(modes),
            per(guide)
        );
    }
    println!(
        "\nE-010, one set of modes to 18 kHz with the tip's contact; yarn as 8, 2 or no dashpots"
    );
    println!("| String | Modes | held, 8 | free, 8 | held, 2 | held, 0 |");
    println!("| --- | --- | --- | --- | --- | --- |");
    for (name, wire) in &WIRES {
        println!(
            "| {name} | {} | {} | {} | {} | {} |",
            Whole::<0>::new(wire, 48_000.0, 18_000.0).modes,
            per(whole::<8>(arch, wire, 1.0)),
            per(whole::<8>(arch, wire, 0.1)),
            per(whole::<2>(arch, wire, 1.0)),
            per(whole::<0>(arch, wire, 1.0)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_is_a_matrix_product() {
        // Columns (1, 2, 3) and (4, 5, 6).
        let mut r = [[0.0; 2]; 3];
        project(
            &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
            &[[1.0, 0.0], [1.0, 2.0]],
            &mut r,
        );
        assert_eq!(r, [[5.0, 8.0], [7.0, 10.0], [9.0, 12.0]]);
    }

    #[test]
    fn nothing_grows() {
        let (mut s, mut g) = (string(100), Guide::<4>::new(100));
        let (mut a, mut b) = (vec![0.0; 48_000], vec![0.0; 48_000]);
        ring(&mut s, &mut a);
        g.run(&mut b);
        for x in [a, b] {
            let peak = |x: &[f32]| x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak(&x[40_000..]) < peak(&x[..8_000]));
        }
    }
}
