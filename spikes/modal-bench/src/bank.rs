//! A bank of complex one-poles in structure-of-arrays layout and its kernels.
//!
//! Per partial $z \leftarrow p\,z + g\,F$, output $\sum \operatorname{Re} z$. Every kernel
//! keeps a group of partials in registers for the whole block (loop over samples inside the
//! loop over partial groups) and accumulates the outputs per sample as vectors, so the
//! horizontal sum happens once per sample per block, not once per partial.
//!
//! Kernels, all over the same [`Bank`]:
//! - [`plain`]: plain loops over fixed-size arrays, left to the auto-vectoriser; with
//!   [`plain_dispatch`] the same code compiled for AVX2/AVX-512 (or NEON) through pulp's
//!   runtime dispatch.
//! - [`wide`]: `wide::f32x8` / `f64x4`, compile-time width.
//! - [`pulp`]: pulp's `Simd` trait, runtime dispatch, width of the machine (8 or 16 `f32`).
//!
//! Two coefficient forms ([`Form`]): the pole $p$ itself, or the *delta form*
//! $z \leftarrow z + (p-1)\,z$, which keeps the decay exact in `f32` (see
//! [`crate::precision::complex_delta`]); `DELTA` selects it in the kernels.
//!
//! `FORCE = false` is the sustain kernel (no excitation, the common case); `true` adds
//! $g\,F[k]$ (hammer contact, a few ms per strike).

use std::f64::consts::PI;

use crate::precision::Real;

/// Longest block a kernel accepts.
pub const MAX_BLOCK: usize = 64;
/// Banks are padded to a multiple of this many partials (one AVX-512 `f32` vector).
pub const PAD: usize = 16;

/// One partial: frequency (Hz), decay rate $\sigma$ (1/s), input gain.
#[derive(Clone, Copy, Debug)]
pub struct Mode {
    pub freq: f64,
    pub sigma: f64,
    pub gain: f64,
}

/// How the pole is stored in `pr`, `pi`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// `pr + i pi = p`, update $z \leftarrow p z$.
    Pole,
    /// `pr + i pi = p - 1`, update $z \leftarrow z + (p-1) z$.
    Delta,
}

/// Partials of one bank; padding partials have zero coefficients and states and stay silent.
#[derive(Clone, Debug)]
pub struct Bank<T> {
    pub form: Form,
    pub zr: Vec<T>,
    pub zi: Vec<T>,
    pub pr: Vec<T>,
    pub pi: Vec<T>,
    pub g: Vec<T>,
    /// Real partials (without padding).
    pub modes: usize,
}

impl<T: Real> Bank<T> {
    pub fn new(modes: &[Mode], fs: f64) -> Self {
        Self::with_form(modes, fs, Form::Pole)
    }

    pub fn with_form(modes: &[Mode], fs: f64, form: Form) -> Self {
        let len = modes.len().div_ceil(PAD) * PAD;
        let zero = T::from_f64(0.0);
        let mut b = Bank {
            form,
            zr: vec![zero; len],
            zi: vec![zero; len],
            pr: vec![zero; len],
            pi: vec![zero; len],
            g: vec![zero; len],
            modes: modes.len(),
        };
        for (i, m) in modes.iter().enumerate() {
            let r = (-m.sigma / fs).exp();
            let th = 2.0 * PI * m.freq / fs;
            b.pr[i] = T::from_f64(match form {
                Form::Pole => r * th.cos(),
                // p - 1 without cancellation
                Form::Delta => (-m.sigma / fs).exp_m1() * th.cos() - 2.0 * (th / 2.0).sin().powi(2),
            });
            b.pi[i] = T::from_f64(r * th.sin());
            b.g[i] = T::from_f64(m.gain);
        }
        b
    }

    /// Partials including padding.
    pub fn len(&self) -> usize {
        self.zr.len()
    }

    pub fn is_empty(&self) -> bool {
        self.zr.is_empty()
    }

    /// Sets every state to `z = (re, 0)`.
    pub fn reset(&mut self, re: f64) {
        let (re, zero) = (T::from_f64(re), T::from_f64(0.0));
        for i in 0..self.len() {
            self.zr[i] = if i < self.modes { re } else { zero };
            self.zi[i] = zero;
        }
    }
}

/// The scalar reference: one partial after another, one sample after another.
pub fn reference<T: Real>(b: &mut Bank<T>, force: Option<&[T]>, out: &mut [T]) {
    for i in 0..b.len() {
        let (mut r, mut im) = (b.zr[i], b.zi[i]);
        for (k, o) in out.iter_mut().enumerate() {
            let mut nr = b.pr[i] * r - b.pi[i] * im;
            let mut ni = b.pr[i] * im + b.pi[i] * r;
            if b.form == Form::Delta {
                nr = r + nr;
                ni = im + ni;
            }
            if let Some(f) = force {
                nr = nr + b.g[i] * f[k];
            }
            r = nr;
            im = ni;
            *o = *o + r;
        }
        b.zr[i] = r;
        b.zi[i] = im;
    }
}

/// Plain loops: groups of `L` partials as `[T; L]` arrays, vectorised by the compiler for
/// whatever target features this code is compiled with. Partials left over after the last
/// full group (banks are padded to 16) go through groups of 16, or 8 when `L` is 8.
#[inline(always)]
pub fn plain<T, const L: usize, const DELTA: bool, const FORCE: bool>(
    b: &mut Bank<T>,
    force: &[T],
    out: &mut [T],
) where
    T: Real + Default + std::iter::Sum,
{
    let n = out.len();
    assert!(n <= MAX_BLOCK && (!FORCE || force.len() >= n));
    assert_eq!(b.form == Form::Delta, DELTA);
    let full = b.len() / L * L;
    plain_range::<T, L, DELTA, FORCE>(b, 0..full, force, out);
    if full < b.len() {
        assert!(L > PAD && L.is_multiple_of(PAD));
        plain_range::<T, PAD, DELTA, FORCE>(b, full..b.len(), force, out);
    }
}

#[inline(always)]
fn plain_range<T, const L: usize, const DELTA: bool, const FORCE: bool>(
    b: &mut Bank<T>,
    range: std::ops::Range<usize>,
    force: &[T],
    out: &mut [T],
) where
    T: Real + Default + std::iter::Sum,
{
    let n = out.len();
    let mut acc = [[T::default(); L]; MAX_BLOCK];
    let groups = b.zr[range.clone()]
        .as_chunks_mut::<L>()
        .0
        .iter_mut()
        .zip(b.zi[range.clone()].as_chunks_mut::<L>().0)
        .zip(b.pr[range.clone()].as_chunks::<L>().0)
        .zip(b.pi[range.clone()].as_chunks::<L>().0)
        .zip(b.g[range].as_chunks::<L>().0);
    for ((((zr, zi), pr), pi), g) in groups {
        let mut r: [T; L] = *zr;
        let mut im: [T; L] = *zi;
        for (k, a) in acc[..n].iter_mut().enumerate() {
            let f = if FORCE { force[k] } else { T::default() };
            for l in 0..L {
                let mut nr = pr[l] * r[l] - pi[l] * im[l];
                let mut ni = pr[l] * im[l] + pi[l] * r[l];
                if DELTA {
                    nr = r[l] + nr;
                    ni = im[l] + ni;
                }
                if FORCE {
                    nr = nr + g[l] * f;
                }
                r[l] = nr;
                im[l] = ni;
                a[l] = a[l] + nr;
            }
        }
        *zr = r;
        *zi = im;
    }
    for (o, a) in out.iter_mut().zip(&acc[..n]) {
        *o = *o + a.iter().copied().sum::<T>();
    }
}

/// [`plain`] run inside pulp's runtime dispatch, so the same loops are compiled for the best
/// instruction set the CPU has (AVX2+FMA or AVX-512 on x86-64, NEON on aarch64).
pub fn plain_dispatch<T, const L: usize, const DELTA: bool, const FORCE: bool>(
    arch: pulp::Arch,
    b: &mut Bank<T>,
    force: &[T],
    out: &mut [T],
) where
    T: Real + Default + std::iter::Sum,
{
    arch.dispatch(
        #[inline(always)]
        || plain::<T, L, DELTA, FORCE>(b, force, out),
    );
}

/// `wide::f32x8`, `K` vectors (8·K partials) in flight.
pub fn wide_f32<const K: usize, const FORCE: bool>(
    b: &mut Bank<f32>,
    force: &[f32],
    out: &mut [f32],
) {
    use wide::f32x8;
    const W: usize = 8;
    let n = out.len();
    assert!(n <= MAX_BLOCK && (!FORCE || force.len() >= n));
    assert_eq!(b.form, Form::Pole, "the wide kernel has the pole form only");
    let load = |s: &[f32]| f32x8::new(s.try_into().unwrap());
    let mut acc = [f32x8::ZERO; MAX_BLOCK];
    let len = b.len();
    let mut i = 0;
    while i < len {
        // K vectors where they fit, then single vectors for the rest
        let k_now = if i + K * W <= len { K } else { 1 };
        let mut r = [f32x8::ZERO; K];
        let mut im = [f32x8::ZERO; K];
        let mut pr = [f32x8::ZERO; K];
        let mut pi = [f32x8::ZERO; K];
        let mut g = [f32x8::ZERO; K];
        for j in 0..k_now {
            let s = i + j * W..i + (j + 1) * W;
            r[j] = load(&b.zr[s.clone()]);
            im[j] = load(&b.zi[s.clone()]);
            pr[j] = load(&b.pr[s.clone()]);
            pi[j] = -load(&b.pi[s.clone()]);
            g[j] = load(&b.g[s]);
        }
        // `-pi` is stored in `pi` above: nr = pr*r + (-pi)*im
        if k_now == K {
            wide_block::<K, FORCE>(&mut r, &mut im, &pr, &pi, &g, force, &mut acc[..n]);
        } else {
            let (mut r1, mut i1) = ([r[0]], [im[0]]);
            wide_block::<1, FORCE>(
                &mut r1,
                &mut i1,
                &[pr[0]],
                &[pi[0]],
                &[g[0]],
                force,
                &mut acc[..n],
            );
            r[0] = r1[0];
            im[0] = i1[0];
        }
        for j in 0..k_now {
            let s = i + j * W..i + (j + 1) * W;
            b.zr[s.clone()].copy_from_slice(&r[j].to_array());
            b.zi[s].copy_from_slice(&im[j].to_array());
        }
        i += k_now * W;
    }
    for (o, a) in out.iter_mut().zip(&acc[..n]) {
        *o += a.reduce_add();
    }
}

#[inline(always)]
fn wide_block<const K: usize, const FORCE: bool>(
    r: &mut [wide::f32x8; K],
    im: &mut [wide::f32x8; K],
    pr: &[wide::f32x8; K],
    npi: &[wide::f32x8; K],
    g: &[wide::f32x8; K],
    force: &[f32],
    acc: &mut [wide::f32x8],
) {
    for (k, a) in acc.iter_mut().enumerate() {
        let f = wide::f32x8::splat(if FORCE { force[k] } else { 0.0 });
        let mut sum = *a;
        for j in 0..K {
            let mut t = npi[j] * im[j];
            if FORCE {
                t = g[j].mul_add(f, t);
            }
            let nr = pr[j].mul_add(r[j], t);
            let ni = pr[j].mul_add(im[j], -npi[j] * r[j]);
            r[j] = nr;
            im[j] = ni;
            sum += nr;
        }
        *a = sum;
    }
}

macro_rules! pulp_kernel {
    ($name:ident, $op:ident, $step:ident, $t:ty, $ts:ident, $splat:ident, $add:ident,
     $mul:ident, $fma:ident, $neg:ident, $sum:ident, $as:ident, $as_mut:ident) => {
        struct $op<'a, const K: usize, const DELTA: bool, const FORCE: bool> {
            b: &'a mut Bank<$t>,
            force: &'a [$t],
            out: &'a mut [$t],
        }

        /// One block for `N` vectors held in registers. A generic `#[inline(always)]` fn (not
        /// a closure): it must inline into pulp's `#[target_feature]` context, or every SIMD
        /// op becomes a call (25× slower, measured).
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        fn $step<S: pulp::Simd, const N: usize, const DELTA: bool, const FORCE: bool>(
            s: S,
            r: &mut [S::$ts; N],
            im: &mut [S::$ts; N],
            vpr: &[S::$ts; N],
            vpi: &[S::$ts; N],
            vg: &[S::$ts; N],
            force: &[$t],
            acc: &mut [S::$ts],
        ) {
            let npi: [S::$ts; N] = std::array::from_fn(|j| s.$neg(vpi[j]));
            for (k, a) in acc.iter_mut().enumerate() {
                let f = s.$splat(if FORCE { force[k] } else { 0.0 });
                let mut sum = *a;
                for j in 0..N {
                    // pole:  nr = pr r - pi im (+ g f),      ni = pr im + pi r
                    // delta: nr = r + pr r - pi im (+ g f),  ni = im + pr im + pi r
                    let (mut t, u) = if DELTA {
                        (s.$fma(npi[j], im[j], r[j]), s.$fma(vpi[j], r[j], im[j]))
                    } else {
                        (s.$mul(npi[j], im[j]), s.$mul(vpi[j], r[j]))
                    };
                    if FORCE {
                        t = s.$fma(vg[j], f, t);
                    }
                    let nr = s.$fma(vpr[j], r[j], t);
                    let ni = s.$fma(vpr[j], im[j], u);
                    r[j] = nr;
                    im[j] = ni;
                    sum = s.$add(sum, nr);
                }
                *a = sum;
            }
        }

        impl<const K: usize, const DELTA: bool, const FORCE: bool> pulp::WithSimd
            for $op<'_, K, DELTA, FORCE>
        {
            type Output = ();

            #[inline(always)]
            fn with_simd<S: pulp::Simd>(self, s: S) {
                let n = self.out.len();
                let b = self.b;
                let (zr, zr_tail) = S::$as_mut(&mut b.zr);
                let (zi, _) = S::$as_mut(&mut b.zi);
                let (pr, _) = S::$as(&b.pr);
                let (pi, _) = S::$as(&b.pi);
                let (g, _) = S::$as(&b.g);
                // padding is a multiple of every vector width
                assert!(zr_tail.is_empty());
                let mut acc = [s.$splat(0.0); MAX_BLOCK];
                let len = zr.len();
                let mut i = 0;
                while i + K <= len {
                    let mut r: [S::$ts; K] = std::array::from_fn(|j| zr[i + j]);
                    let mut im: [S::$ts; K] = std::array::from_fn(|j| zi[i + j]);
                    let vpr = std::array::from_fn(|j| pr[i + j]);
                    let vpi = std::array::from_fn(|j| pi[i + j]);
                    let vg = std::array::from_fn(|j| g[i + j]);
                    $step::<S, K, DELTA, FORCE>(
                        s,
                        &mut r,
                        &mut im,
                        &vpr,
                        &vpi,
                        &vg,
                        self.force,
                        &mut acc[..n],
                    );
                    zr[i..i + K].copy_from_slice(&r);
                    zi[i..i + K].copy_from_slice(&im);
                    i += K;
                }
                while i < len {
                    let (mut r, mut im) = ([zr[i]], [zi[i]]);
                    $step::<S, 1, DELTA, FORCE>(
                        s,
                        &mut r,
                        &mut im,
                        &[pr[i]],
                        &[pi[i]],
                        &[g[i]],
                        self.force,
                        &mut acc[..n],
                    );
                    zr[i] = r[0];
                    zi[i] = im[0];
                    i += 1;
                }
                for (o, a) in self.out.iter_mut().zip(&acc[..n]) {
                    *o += s.$sum(*a);
                }
            }
        }

        /// pulp's `Simd` trait with runtime dispatch; `K` vectors in flight.
        pub fn $name<const K: usize, const DELTA: bool, const FORCE: bool>(
            arch: pulp::Arch,
            b: &mut Bank<$t>,
            force: &[$t],
            out: &mut [$t],
        ) {
            assert!(out.len() <= MAX_BLOCK && (!FORCE || force.len() >= out.len()));
            assert_eq!(b.form == Form::Delta, DELTA);
            arch.dispatch($op::<K, DELTA, FORCE> { b, force, out });
        }
    };
}

pulp_kernel!(
    pulp_f32,
    PulpF32,
    step_f32,
    f32,
    f32s,
    splat_f32s,
    add_f32s,
    mul_f32s,
    mul_add_e_f32s,
    neg_f32s,
    reduce_sum_f32s,
    as_simd_f32s,
    as_mut_simd_f32s
);
pulp_kernel!(
    pulp_f64,
    PulpF64,
    step_f64,
    f64,
    f64s,
    splat_f64s,
    add_f64s,
    mul_f64s,
    mul_add_e_f64s,
    neg_f64s,
    reduce_sum_f64s,
    as_simd_f64s,
    as_mut_simd_f64s
);

/// Every kernel variant, for benchmarks and the scenarios.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kernel {
    Plain8,
    Plain16,
    Plain32,
    Dispatch16,
    Dispatch32,
    Wide1,
    Wide2,
    Wide4,
    Pulp1,
    Pulp2,
    Pulp4,
    /// Delta form ([`Form::Delta`]); the others use the pole form.
    DeltaDispatch16,
    DeltaPulp2,
    DeltaPulp4,
    DeltaPulp6,
    DeltaPulp8,
}

impl Kernel {
    pub const ALL: [Kernel; 16] = [
        Kernel::Plain8,
        Kernel::Plain16,
        Kernel::Plain32,
        Kernel::Dispatch16,
        Kernel::Dispatch32,
        Kernel::Wide1,
        Kernel::Wide2,
        Kernel::Wide4,
        Kernel::Pulp1,
        Kernel::Pulp2,
        Kernel::Pulp4,
        Kernel::DeltaDispatch16,
        Kernel::DeltaPulp2,
        Kernel::DeltaPulp4,
        Kernel::DeltaPulp6,
        Kernel::DeltaPulp8,
    ];

    pub fn form(self) -> Form {
        match self {
            Kernel::DeltaDispatch16
            | Kernel::DeltaPulp2
            | Kernel::DeltaPulp4
            | Kernel::DeltaPulp6
            | Kernel::DeltaPulp8 => Form::Delta,
            _ => Form::Pole,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kernel::Plain8 => "plain L=8",
            Kernel::Plain16 => "plain L=16",
            Kernel::Plain32 => "plain L=32",
            Kernel::Dispatch16 => "plain+dispatch L=16",
            Kernel::Dispatch32 => "plain+dispatch L=32",
            Kernel::Wide1 => "wide f32x8 K=1",
            Kernel::Wide2 => "wide f32x8 K=2",
            Kernel::Wide4 => "wide f32x8 K=4",
            Kernel::Pulp1 => "pulp K=1",
            Kernel::Pulp2 => "pulp K=2",
            Kernel::Pulp4 => "pulp K=4",
            Kernel::DeltaDispatch16 => "delta, plain+dispatch L=16",
            Kernel::DeltaPulp2 => "delta, pulp K=2",
            Kernel::DeltaPulp4 => "delta, pulp K=4",
            Kernel::DeltaPulp6 => "delta, pulp K=6",
            Kernel::DeltaPulp8 => "delta, pulp K=8",
        }
    }

    /// One block of an `f32` bank. `force = None` selects the sustain kernel.
    pub fn run_f32(
        self,
        arch: pulp::Arch,
        b: &mut Bank<f32>,
        force: Option<&[f32]>,
        out: &mut [f32],
    ) {
        macro_rules! go {
            ($f:ident :: <$($g:tt),*>) => {
                match force {
                    Some(f) => $f::<$($g,)* true>(b, f, out),
                    None => $f::<$($g,)* false>(b, &[], out),
                }
            };
            (arch $f:ident :: <$($g:tt),*>) => {
                match force {
                    Some(f) => $f::<$($g,)* true>(arch, b, f, out),
                    None => $f::<$($g,)* false>(arch, b, &[], out),
                }
            };
        }
        match self {
            Kernel::Plain8 => go!(plain::<f32, 8, false>),
            Kernel::Plain16 => go!(plain::<f32, 16, false>),
            Kernel::Plain32 => go!(plain::<f32, 32, false>),
            Kernel::Dispatch16 => go!(arch plain_dispatch::<f32, 16, false>),
            Kernel::Dispatch32 => go!(arch plain_dispatch::<f32, 32, false>),
            Kernel::Wide1 => go!(wide_f32::<1>),
            Kernel::Wide2 => go!(wide_f32::<2>),
            Kernel::Wide4 => go!(wide_f32::<4>),
            Kernel::Pulp1 => go!(arch pulp_f32::<1, false>),
            Kernel::Pulp2 => go!(arch pulp_f32::<2, false>),
            Kernel::Pulp4 => go!(arch pulp_f32::<4, false>),
            Kernel::DeltaDispatch16 => go!(arch plain_dispatch::<f32, 16, true>),
            Kernel::DeltaPulp2 => go!(arch pulp_f32::<2, true>),
            Kernel::DeltaPulp4 => go!(arch pulp_f32::<4, true>),
            Kernel::DeltaPulp6 => go!(arch pulp_f32::<6, true>),
            Kernel::DeltaPulp8 => go!(arch pulp_f32::<8, true>),
        }
    }
}

/// Bank padding must stay a multiple of the widest vector (16 `f32` in AVX-512).
const _: () = assert!(PAD.is_multiple_of(16));

#[cfg(test)]
mod tests {
    use super::*;

    fn modes(n: usize) -> Vec<Mode> {
        (0..n)
            .map(|i| Mode {
                freq: 27.5 * (i + 1) as f64 * (1.0 + 3e-4 * ((i + 1) * (i + 1)) as f64).sqrt(),
                sigma: 0.3 + 1e-6 * (27.5 * (i + 1) as f64).powi(2),
                gain: 1.0 / (i + 1) as f64,
            })
            .collect()
    }

    fn force(n: usize) -> Vec<f32> {
        (0..n).map(|k| (k as f32 * 0.3).sin()).collect()
    }

    /// Runs a few blocks with and without force; returns output and final states.
    fn render(kernel: Option<Kernel>, form: Form, n_modes: usize) -> (Vec<f32>, Bank<f32>) {
        let arch = pulp::Arch::new();
        let mut b = Bank::<f32>::with_form(&modes(n_modes), 48_000.0, form);
        b.reset(0.5);
        let f = force(MAX_BLOCK);
        let mut all = Vec::new();
        for blk in 0..6 {
            let len = if blk == 3 { 17 } else { MAX_BLOCK };
            let mut out = vec![0.0f32; len];
            let fo = (blk % 2 == 0).then_some(&f[..len]);
            match kernel {
                Some(k) => k.run_f32(arch, &mut b, fo, &mut out),
                None => reference(&mut b, fo, &mut out),
            }
            all.extend(out);
        }
        (all, b)
    }

    #[test]
    fn padding_is_silent_and_bank_len_padded() {
        let b = Bank::<f32>::new(&modes(17), 48_000.0);
        assert_eq!(b.len(), 32);
        assert_eq!(b.modes, 17);
        assert!(b.pr[17..].iter().all(|&x| x == 0.0) && b.g[17..].iter().all(|&x| x == 0.0));
    }

    #[test]
    fn every_kernel_matches_the_reference() {
        // sizes that exercise the remainder paths (one PAD group, odd groups, K not dividing)
        for n_modes in [1, 16, 40, 100, 333] {
            let pole = render(None, Form::Pole, n_modes);
            let delta = render(None, Form::Delta, n_modes);
            // the two forms are the same resonator
            for (a, b) in pole.0.iter().zip(&delta.0) {
                assert!((a - b).abs() <= 1e-3 * a.abs().max(1.0), "{a} vs {b}");
            }
            for k in Kernel::ALL {
                let (want, wb) = if k.form() == Form::Delta {
                    &delta
                } else {
                    &pole
                };
                let scale = want.iter().fold(0f32, |m, x| m.max(x.abs())).max(1.0);
                let (got, gb) = render(Some(k), k.form(), n_modes);
                assert_eq!(got.len(), want.len());
                for (i, (g, w)) in got.iter().zip(want).enumerate() {
                    assert!(
                        (g - w).abs() <= 1e-4 * scale,
                        "{k:?} n={n_modes} sample {i}: {g} vs {w}"
                    );
                }
                for i in 0..wb.len() {
                    assert!(
                        (gb.zr[i] - wb.zr[i]).abs() < 1e-4 && (gb.zi[i] - wb.zi[i]).abs() < 1e-4
                    );
                }
            }
        }
    }

    #[test]
    fn f64_kernels_match_the_reference() {
        let arch = pulp::Arch::new();
        let mut want_b = Bank::<f64>::new(&modes(100), 48_000.0);
        want_b.reset(0.5);
        let (mut b1, mut b2, mut b3) = (want_b.clone(), want_b.clone(), want_b.clone());
        let mut want_d = Bank::<f64>::with_form(&modes(100), 48_000.0, Form::Delta);
        want_d.reset(0.5);
        let mut b4 = want_d.clone();
        let f: Vec<f64> = (0..MAX_BLOCK).map(|k| (k as f64 * 0.3).sin()).collect();
        for blk in 0..4 {
            let fo = (blk % 2 == 0).then_some(&f[..]);
            let mut want = vec![0.0; MAX_BLOCK];
            reference(&mut want_b, fo, &mut want);
            let mut want4 = vec![0.0; MAX_BLOCK];
            reference(&mut want_d, fo, &mut want4);
            let mut o4 = vec![0.0; MAX_BLOCK];
            let mut o1 = vec![0.0; MAX_BLOCK];
            let mut o2 = vec![0.0; MAX_BLOCK];
            let mut o3 = vec![0.0; MAX_BLOCK];
            match fo {
                Some(f) => {
                    plain::<f64, 8, false, true>(&mut b1, f, &mut o1);
                    pulp_f64::<2, false, true>(arch, &mut b2, f, &mut o2);
                    plain_dispatch::<f64, 16, false, true>(arch, &mut b3, f, &mut o3);
                    pulp_f64::<2, true, true>(arch, &mut b4, f, &mut o4);
                }
                None => {
                    plain::<f64, 8, false, false>(&mut b1, &[], &mut o1);
                    pulp_f64::<2, false, false>(arch, &mut b2, &[], &mut o2);
                    plain_dispatch::<f64, 16, false, false>(arch, &mut b3, &[], &mut o3);
                    pulp_f64::<2, true, false>(arch, &mut b4, &[], &mut o4);
                }
            }
            for k in 0..MAX_BLOCK {
                for o in [&o1, &o2, &o3] {
                    assert!((o[k] - want[k]).abs() < 1e-10, "block {blk} sample {k}");
                }
                assert!(
                    (o4[k] - want4[k]).abs() < 1e-10,
                    "delta, block {blk} sample {k}"
                );
            }
        }
    }
}
