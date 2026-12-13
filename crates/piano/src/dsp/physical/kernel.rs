//! The SIMD kernels of the physical engine (`pulp` runtime dispatch, `f32`): the strings'
//! trapezoidal advance, the hammer's force probe, and the feed-forward soundboard's block
//! advance. Every span is padded to [`PAD`] modes, so `S::as_simd_f32s` splits with an empty
//! scalar tail. The helpers inside `WithSimd::with_simd` are generic `#[inline(always)]`
//! functions, never closures: they must inline into the `#[target_feature]` context (Piano 13).

use pulp::Simd;

use super::super::resonator::MAX_BLOCK;
use super::coeffs::FfBank;

/// Feed-forward board vectors in flight per group (as the resonator's `K`).
const K: usize = 4;

/// Which coefficient slice a merged run of active keys uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RunDecay {
    #[default]
    Free,
    Damped,
    Blended,
}

/// A contiguous run of active keys sharing one damping mode.
#[derive(Clone, Copy, Debug, Default)]
pub struct ActiveRun {
    pub start: usize,
    pub end: usize,
    pub decay: RunDecay,
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub(super) fn free_force_simd<S: Simd>(
    s: S,
    a: &[f32],
    b: &[f32],
    gamma: &[f32],
    u: &[f32],
    p: &[f32],
    delta: &mut [f32],
    acc: &mut S::f32s,
) {
    let (a, _) = S::as_simd_f32s(a);
    let (b, _) = S::as_simd_f32s(b);
    let (gamma, _) = S::as_simd_f32s(gamma);
    let (u, _) = S::as_simd_f32s(u);
    let (p, _) = S::as_simd_f32s(p);
    let (delta, _) = S::as_mut_simd_f32s(delta);
    let mut sum = *acc;
    for i in 0..p.len() {
        let dp = s.mul_add_e_f32s(a[i], p[i], s.mul_f32s(b[i], u[i]));
        delta[i] = dp;
        sum = s.mul_add_e_f32s(gamma[i], s.add_f32s(p[i], dp), sum);
    }
    *acc = sum;
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub(super) fn advance_strings_free_simd<S: Simd>(
    s: S,
    two_theta: &[f32],
    c_gamma: &[f32],
    delta: &[f32],
    u: &mut [f32],
    p: &mut [f32],
    vbridge: f32,
) {
    let (tt, _) = S::as_simd_f32s(two_theta);
    let (cg, _) = S::as_simd_f32s(c_gamma);
    let (delta, _) = S::as_simd_f32s(delta);
    let (u, _) = S::as_mut_simd_f32s(u);
    let (p, _) = S::as_mut_simd_f32s(p);
    let negative_bridge = s.splat_f32s(-vbridge);
    for i in 0..p.len() {
        let dp = s.mul_add_e_f32s(cg[i], negative_bridge, delta[i]);
        u[i] = s.mul_add_e_f32s(tt[i], s.add_f32s(p[i], dp), u[i]);
        p[i] = s.add_f32s(p[i], s.add_f32s(dp, dp));
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub(super) fn advance_strings_contact_simd<S: Simd>(
    s: S,
    two_theta: &[f32],
    c_gamma: &[f32],
    c_g: &[f32],
    delta: &[f32],
    u: &mut [f32],
    p: &mut [f32],
    force: f32,
    vbridge: f32,
) {
    let (tt, _) = S::as_simd_f32s(two_theta);
    let (cg, _) = S::as_simd_f32s(c_gamma);
    let (c_g, _) = S::as_simd_f32s(c_g);
    let (delta, _) = S::as_simd_f32s(delta);
    let (u, _) = S::as_mut_simd_f32s(u);
    let (p, _) = S::as_mut_simd_f32s(p);
    let force = s.splat_f32s(force);
    let negative_bridge = s.splat_f32s(-vbridge);
    for i in 0..p.len() {
        let dp = s.mul_add_e_f32s(
            cg[i],
            negative_bridge,
            s.mul_add_e_f32s(c_g[i], force, delta[i]),
        );
        u[i] = s.mul_add_e_f32s(tt[i], s.add_f32s(p[i], dp), u[i]);
        p[i] = s.add_f32s(p[i], s.add_f32s(dp, dp));
    }
}

#[inline(always)]
pub(super) fn contact_probe_simd<S: Simd>(
    s: S,
    g: &[f32],
    gdisp: &[f32],
    u: &[f32],
    p: &[f32],
    delta: &[f32],
) -> (f64, f64) {
    let (g, _) = S::as_simd_f32s(g);
    let (gdisp, _) = S::as_simd_f32s(gdisp);
    let (u, _) = S::as_simd_f32s(u);
    let (p, _) = S::as_simd_f32s(p);
    let (delta, _) = S::as_simd_f32s(delta);
    let mut v = s.splat_f32s(0.0);
    let mut y = s.splat_f32s(0.0);
    for i in 0..p.len() {
        v = s.mul_add_e_f32s(g[i], s.add_f32s(p[i], delta[i]), v);
        y = s.mul_add_e_f32s(gdisp[i], u[i], y);
    }
    (
        f64::from(s.reduce_sum_f32s(v)),
        f64::from(s.reduce_sum_f32s(y)),
    )
}

/// Contiguous SIMD-friendly transverse slope accumulation for regular `(p, q, s)` bass keys
/// (T-060): computes `(e_k, o_k)` without indirect gathers or stack-spilled slot arrays.
#[inline(always)]
pub(super) fn phantom_slope_regular(w: &[f32], u: &[f32], stride: u8) -> (f64, f64) {
    match stride {
        4 => {
            let mut acc = [0.0f32; 16];
            for (wc, uc) in w.as_chunks::<16>().0.iter().zip(u.as_chunks::<16>().0) {
                for j in 0..16 {
                    acc[j] = wc[j].mul_add(uc[j], acc[j]);
                }
            }
            let odd_v = f64::from((acc[0] + acc[4]) + (acc[8] + acc[12]));
            let odd_h = f64::from((acc[1] + acc[5]) + (acc[9] + acc[13]));
            let even_v = f64::from((acc[2] + acc[6]) + (acc[10] + acc[14]));
            let even_h = f64::from((acc[3] + acc[7]) + (acc[11] + acc[15]));
            let e_k = even_v * even_v + odd_v * odd_v + even_h * even_h + odd_h * odd_h;
            let o_k = 2.0 * (even_v * odd_v + even_h * odd_h);
            (e_k, o_k)
        }
        8 => {
            let mut acc = [0.0f32; 16];
            for (wc, uc) in w.as_chunks::<16>().0.iter().zip(u.as_chunks::<16>().0) {
                for j in 0..16 {
                    acc[j] = wc[j].mul_add(uc[j], acc[j]);
                }
            }
            let (mut e_k, mut o_k) = (0.0f64, 0.0f64);
            for j in 0..4 {
                let so = f64::from(acc[j] + acc[j + 8]);
                let se = f64::from(acc[j + 4] + acc[j + 12]);
                e_k += se * se + so * so;
                o_k += se * so;
            }
            (e_k, 2.0 * o_k)
        }
        12 => {
            let mut acc = [0.0f32; 12];
            for (wc, uc) in w.as_chunks::<12>().0.iter().zip(u.as_chunks::<12>().0) {
                for j in 0..12 {
                    acc[j] = wc[j].mul_add(uc[j], acc[j]);
                }
            }
            let (mut e_k, mut o_k) = (0.0f64, 0.0f64);
            for j in 0..6 {
                let so = f64::from(acc[j]);
                let se = f64::from(acc[j + 6]);
                e_k += se * se + so * so;
                o_k += se * so;
            }
            (e_k, 2.0 * o_k)
        }
        _ => (0.0, 0.0),
    }
}

#[inline(always)]
pub(super) fn ff_board_block_simd<S: Simd>(
    s: S,
    ff: &FfBank,
    u: &mut [f32],
    p: &mut [f32],
    forces: [&[f32]; 2],
    left: &mut [f32],
    right: &mut [f32],
) {
    let n = left.len();
    if ff.len == 0 || n == 0 {
        return;
    }
    let zero = s.splat_f32s(0.0);
    let mut acc_l = [zero; MAX_BLOCK];
    let mut acc_r = [zero; MAX_BLOCK];
    let (acc_l, acc_r) = (&mut acc_l[..n], &mut acc_r[..n]);
    let (u, _) = S::as_mut_simd_f32s(u);
    let (p, _) = S::as_mut_simd_f32s(p);
    let a = [
        S::as_simd_f32s(&ff.a).0,
        S::as_simd_f32s(&ff.b).0,
        S::as_simd_f32s(&ff.theta).0,
        S::as_simd_f32s(&ff.drive).0,
        S::as_simd_f32s(&ff.re1).0,
        S::as_simd_f32s(&ff.im1).0,
        S::as_simd_f32s(&ff.re2).0,
        S::as_simd_f32s(&ff.im2).0,
    ];
    let transverse_end = S::as_simd_f32s(&ff.a[..ff.transverse_len]).0.len();
    let mut i = 0;
    for (end, force) in [transverse_end, u.len()].into_iter().zip(forces) {
        while i + K <= end {
            ff_group::<S, K>(s, a, u, p, i, force, acc_l, acc_r);
            i += K;
        }
        while i < end {
            ff_group::<S, 1>(s, a, u, p, i, force, acc_l, acc_r);
            i += 1;
        }
    }
    for (o, &acc) in left.iter_mut().zip(acc_l.iter()) {
        *o += s.reduce_sum_f32s(acc);
    }
    for (o, &acc) in right.iter_mut().zip(acc_r.iter()) {
        *o += s.reduce_sum_f32s(acc);
    }
}

/// One group's block step for `N` vectors held in registers: a generic `#[inline(always)]`
/// function (not a closure) so it inlines into the `#[target_feature]` context.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn ff_group<S: pulp::Simd, const N: usize>(
    s: S,
    a: [&[S::f32s]; 8],
    u: &mut [S::f32s],
    p: &mut [S::f32s],
    i: usize,
    f_board: &[f32],
    acc_l: &mut [S::f32s],
    acc_r: &mut [S::f32s],
) {
    let [a_c, b_c, theta, drive, re1, im1, re2, im2] = a;
    let mut u_vec: [S::f32s; N] = core::array::from_fn(|j| u[i + j]);
    let mut p_vec: [S::f32s; N] = core::array::from_fn(|j| p[i + j]);
    let a_c: [S::f32s; N] = core::array::from_fn(|j| a_c[i + j]);
    let b_c: [S::f32s; N] = core::array::from_fn(|j| b_c[i + j]);
    let theta: [S::f32s; N] = core::array::from_fn(|j| theta[i + j]);
    let drive: [S::f32s; N] = core::array::from_fn(|j| drive[i + j]);
    let re1: [S::f32s; N] = core::array::from_fn(|j| re1[i + j]);
    let im1: [S::f32s; N] = core::array::from_fn(|j| im1[i + j]);
    let re2: [S::f32s; N] = core::array::from_fn(|j| re2[i + j]);
    let im2: [S::f32s; N] = core::array::from_fn(|j| im2[i + j]);
    for t in 0..f_board.len() {
        let f = s.splat_f32s(f_board[t]);
        let mut out_l = acc_l[t];
        let mut out_r = acc_r[t];
        for j in 0..N {
            let dw = s.mul_add_e_f32s(
                a_c[j],
                p_vec[j],
                s.mul_add_e_f32s(b_c[j], u_vec[j], s.mul_f32s(drive[j], f)),
            );
            let w = s.add_f32s(p_vec[j], dw);
            let du = s.mul_f32s(theta[j], w);
            let u_mid = s.add_f32s(u_vec[j], du);
            out_l = s.mul_add_e_f32s(re1[j], w, s.mul_add_e_f32s(im1[j], u_mid, out_l));
            out_r = s.mul_add_e_f32s(re2[j], w, s.mul_add_e_f32s(im2[j], u_mid, out_r));
            p_vec[j] = s.add_f32s(p_vec[j], s.add_f32s(dw, dw));
            u_vec[j] = s.add_f32s(u_vec[j], s.add_f32s(du, du));
        }
        acc_l[t] = out_l;
        acc_r[t] = out_r;
    }
    u[i..i + N].copy_from_slice(&u_vec);
    p[i..i + N].copy_from_slice(&p_vec);
}

#[cfg(test)]
mod tests {
    use pulp::{Arch, WithSimd};

    use super::*;

    fn free_force(
        arch: Arch,
        a: &[f32],
        b: &[f32],
        gamma: &[f32],
        u: &[f32],
        p: &[f32],
        delta: &mut [f32],
    ) -> f64 {
        struct Run<'a>(
            &'a [f32],
            &'a [f32],
            &'a [f32],
            &'a [f32],
            &'a [f32],
            &'a mut [f32],
        );
        impl WithSimd for Run<'_> {
            type Output = f64;
            #[inline(always)]
            fn with_simd<S: Simd>(self, s: S) -> f64 {
                let mut acc = s.splat_f32s(0.0);
                free_force_simd(s, self.0, self.1, self.2, self.3, self.4, self.5, &mut acc);
                f64::from(s.reduce_sum_f32s(acc))
            }
        }
        arch.dispatch(Run(a, b, gamma, u, p, delta))
    }

    fn advance_strings_free(
        arch: Arch,
        two_theta: &[f32],
        c_gamma: &[f32],
        delta: &[f32],
        u: &mut [f32],
        p: &mut [f32],
        vbridge: f32,
    ) {
        struct Run<'a>(
            &'a [f32],
            &'a [f32],
            &'a [f32],
            &'a mut [f32],
            &'a mut [f32],
            f32,
        );
        impl WithSimd for Run<'_> {
            type Output = ();
            #[inline(always)]
            fn with_simd<S: Simd>(self, s: S) {
                advance_strings_free_simd(s, self.0, self.1, self.2, self.3, self.4, self.5);
            }
        }
        arch.dispatch(Run(two_theta, c_gamma, delta, u, p, vbridge));
    }

    #[allow(clippy::too_many_arguments)]
    fn advance_strings_contact(
        arch: Arch,
        two_theta: &[f32],
        c_gamma: &[f32],
        c_g: &[f32],
        delta: &[f32],
        u: &mut [f32],
        p: &mut [f32],
        force: f32,
        vbridge: f32,
    ) {
        struct Run<'a>(
            &'a [f32],
            &'a [f32],
            &'a [f32],
            &'a [f32],
            &'a mut [f32],
            &'a mut [f32],
            f32,
            f32,
        );
        impl WithSimd for Run<'_> {
            type Output = ();
            #[inline(always)]
            fn with_simd<S: Simd>(self, s: S) {
                advance_strings_contact_simd(
                    s, self.0, self.1, self.2, self.3, self.4, self.5, self.6, self.7,
                );
            }
        }
        arch.dispatch(Run(two_theta, c_gamma, c_g, delta, u, p, force, vbridge));
    }

    fn contact_probe(
        arch: Arch,
        g: &[f32],
        gdisp: &[f32],
        u: &[f32],
        p: &[f32],
        delta: &[f32],
    ) -> (f64, f64) {
        struct Run<'a>(&'a [f32], &'a [f32], &'a [f32], &'a [f32], &'a [f32]);
        impl WithSimd for Run<'_> {
            type Output = (f64, f64);
            #[inline(always)]
            fn with_simd<S: Simd>(self, s: S) -> (f64, f64) {
                contact_probe_simd(s, self.0, self.1, self.2, self.3, self.4)
            }
        }
        arch.dispatch(Run(g, gdisp, u, p, delta))
    }

    fn advance_ff_board_block(
        arch: Arch,
        ff: &FfBank,
        u: &mut [f32],
        p: &mut [f32],
        f_board: &[f32],
        left: &mut [f32],
        right: &mut [f32],
    ) {
        struct Run<'a>(
            &'a FfBank,
            &'a mut [f32],
            &'a mut [f32],
            &'a [f32],
            &'a mut [f32],
            &'a mut [f32],
        );
        impl WithSimd for Run<'_> {
            type Output = ();
            #[inline(always)]
            fn with_simd<S: Simd>(self, s: S) {
                ff_board_block_simd(s, self.0, self.1, self.2, [&[], self.3], self.4, self.5);
            }
        }
        arch.dispatch(Run(ff, u, p, f_board, left, right));
    }

    /// A deterministic generator (the resonator tests').
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    fn random(len: usize, seed: u64) -> Vec<f32> {
        let mut rng = Lcg(seed);
        (0..len).map(|_| (rng.next() - 0.5) as f32).collect()
    }

    const SPAN: usize = 48; // three vectors of 16

    fn trapezoid(i: usize) -> (f64, f64, f64, f64) {
        // (a, b, c, theta) of a plausible mode
        let f = 80.0 + 40.0 * i as f64;
        let sigma = 0.5 + 0.2 * (i % 7) as f64;
        let fs = 48_000.0;
        let theta = (core::f64::consts::PI * f / fs).tan();
        let t2 = theta * theta;
        let d = (1.0 + t2) * ((1.0 / fs) * sigma).tanh();
        let invden = 1.0 / (1.0 + t2 + d);
        (
            -(d + t2) * invden,
            -theta * invden,
            0.5 * invden / fs,
            theta,
        )
    }

    /// The scalar oracle of [`free_force`] and [`advance_strings_free`] in `f64`.
    #[test]
    fn free_force_and_advance_match_the_scalar_oracle() {
        let arch = Arch::new();
        let mut u = random(SPAN, 1);
        let mut p = random(SPAN, 2);
        let mut delta = vec![0.0; SPAN];
        let mut a = Vec::with_capacity(SPAN);
        let mut b = Vec::with_capacity(SPAN);
        let mut c = Vec::with_capacity(SPAN);
        let mut gamma = Vec::with_capacity(SPAN);
        let mut two_theta = Vec::with_capacity(SPAN);
        for i in 0..SPAN {
            let (ai, bi, ci, theta) = trapezoid(i);
            a.push(ai as f32);
            b.push(bi as f32);
            c.push(ci as f32);
            gamma.push((0.01 * (i + 1) as f64 * (1.0 + theta * theta).sqrt()) as f32);
            two_theta.push((2.0 * theta) as f32);
        }
        let (mut u_ref, mut p_ref) = (u.clone(), p.clone());
        let mut f_ref = 0.0f64;
        let mut delta_ref = vec![0.0f64; SPAN];
        for i in 0..SPAN {
            let dp = f64::from(a[i]) * f64::from(p_ref[i]) + f64::from(b[i]) * f64::from(u_ref[i]);
            delta_ref[i] = dp;
            f_ref += f64::from(gamma[i]) * (f64::from(p_ref[i]) + dp);
        }
        let f = free_force(arch, &a, &b, &gamma, &u, &p, &mut delta);
        assert!(
            (f - f_ref).abs() <= 1e-4 * f_ref.abs().max(1.0),
            "{f} vs {f_ref}"
        );
        let c_gamma: Vec<f32> = (0..SPAN)
            .map(|i| (f64::from(gamma[i]) * f64::from(c[i])) as f32)
            .collect();
        let vbridge = 0.37f32;
        advance_strings_free(arch, &two_theta, &c_gamma, &delta, &mut u, &mut p, vbridge);
        for i in 0..SPAN {
            let cg = f64::from(gamma[i]) * f64::from(c[i]);
            let dp = delta_ref[i] - cg * f64::from(vbridge);
            let u_want = f64::from(u_ref[i]) + 2.0 * trapezoid(i).3 * (f64::from(p_ref[i]) + dp);
            let p_want = f64::from(p_ref[i]) + 2.0 * dp;
            assert!(
                (f64::from(u[i]) - u_want).abs() <= 1e-4 * u_want.abs().max(1.0),
                "u[{i}]: {} vs {u_want}",
                u[i]
            );
            assert!(
                (f64::from(p[i]) - p_want).abs() <= 1e-4 * p_want.abs().max(1.0),
                "p[{i}]: {} vs {p_want}",
                p[i]
            );
            u_ref[i] = u_want as f32;
            p_ref[i] = p_want as f32;
        }
    }

    /// The scalar oracle of the contact advance and probe.
    #[test]
    fn contact_advance_and_probe_match_the_scalar_oracle() {
        let arch = Arch::new();
        let mut u = random(SPAN, 3);
        let mut p = random(SPAN, 4);
        let delta = random(SPAN, 5);
        let g = random(SPAN, 6);
        let gdisp = random(SPAN, 7);
        let c_g: Vec<f32> = (0..SPAN).map(|i| ((i % 5 + 1) as f32) * 0.001).collect();
        let c_gamma: Vec<f32> = (0..SPAN).map(|i| ((i % 3 + 1) as f32) * 0.01).collect();
        let two_theta: Vec<f32> = (0..SPAN).map(|i| (2.0 * trapezoid(i).3) as f32).collect();
        let (v, y) = contact_probe(arch, &g, &gdisp, &u, &p, &delta);
        let (mut v_ref, mut y_ref) = (0.0f64, 0.0f64);
        for i in 0..SPAN {
            v_ref += f64::from(g[i]) * f64::from(p[i] + delta[i]);
            y_ref += f64::from(gdisp[i]) * f64::from(u[i]);
        }
        assert!(
            (v - v_ref).abs() <= 1e-4 * v_ref.abs().max(1.0),
            "{v} vs {v_ref}"
        );
        assert!(
            (y - y_ref).abs() <= 1e-4 * y_ref.abs().max(1.0),
            "{y} vs {y_ref}"
        );
        let (force, vbridge) = (13.7f32, -0.4f32);
        let (u_ref, p_ref, delta_ref) = (u.clone(), p.clone(), delta.clone());
        advance_strings_contact(
            arch, &two_theta, &c_gamma, &c_g, &delta, &mut u, &mut p, force, vbridge,
        );
        for i in 0..SPAN {
            let dp = f64::from(delta_ref[i]) + f64::from(c_g[i]) * f64::from(force)
                - f64::from(c_gamma[i]) * f64::from(vbridge);
            let u_want = f64::from(u_ref[i]) + 2.0 * trapezoid(i).3 * (f64::from(p_ref[i]) + dp);
            let p_want = f64::from(p_ref[i]) + 2.0 * dp;
            assert!(
                (f64::from(u[i]) - u_want).abs() <= 1e-3 * u_want.abs().max(1.0),
                "u[{i}]"
            );
            assert!(
                (f64::from(p[i]) - p_want).abs() <= 1e-3 * p_want.abs().max(1.0),
                "p[{i}]"
            );
        }
    }

    /// The feed-forward board block matches a per-sample scalar oracle and is independent of
    /// the block size.
    #[test]
    fn ff_board_block_matches_the_oracle_at_every_block_size() {
        let len = 5 * 16; // whole group of K=4 AVX-512 vectors plus a remainder vector (PAD = 16)
        let mut ff = FfBank {
            len,
            transverse_len: 0,
            a: Vec::new(),
            b: Vec::new(),
            theta: Vec::new(),
            drive: Vec::new(),
            re1: Vec::new(),
            im1: Vec::new(),
            re2: Vec::new(),
            im2: Vec::new(),
        };
        let mut rng = Lcg(9);
        for array in [&mut ff.re1, &mut ff.im1, &mut ff.re2, &mut ff.im2] {
            for _ in 0..len {
                array.push((rng.next() - 0.5) as f32);
            }
        }
        for i in 0..len {
            let (a, b, _, theta) = trapezoid(i);
            ff.a.push(a as f32);
            ff.b.push(b as f32);
            ff.theta.push(theta as f32);
            ff.drive.push(0.001 * ((i % 7 + 1) as f32));
        }
        let arch = Arch::new();
        let total = 200usize;
        let f_board: Vec<f32> = (0..total)
            .map(|t| (0.5 * (0.05 * t as f64).sin()) as f32)
            .collect();

        // The scalar oracle, in f64, per sample.
        let mut u_o = vec![0.0f64; len];
        let mut p_o = vec![0.0f64; len];
        u_o[3] = 0.1;
        p_o[5] = -0.2;
        let (u0, p0) = (u_o.clone(), p_o.clone());
        let mut want = vec![[0.0f32; 2]; total];
        for (t, out) in want.iter_mut().enumerate() {
            let f = f64::from(f_board[t]);
            let (mut l, mut r) = (0.0f64, 0.0f64);
            for i in 0..len {
                let dw = f64::from(ff.a[i]) * p_o[i]
                    + f64::from(ff.b[i]) * u_o[i]
                    + f64::from(ff.drive[i]) * f;
                let w = p_o[i] + dw;
                let du = f64::from(ff.theta[i]) * w;
                let u_mid = u_o[i] + du;
                l += f64::from(ff.re1[i]) * w + f64::from(ff.im1[i]) * u_mid;
                r += f64::from(ff.re2[i]) * w + f64::from(ff.im2[i]) * u_mid;
                p_o[i] += 2.0 * dw;
                u_o[i] += 2.0 * du;
            }
            *out = [l as f32, r as f32];
        }

        // The kernel, in every block size, from the same initial state.
        for block in [1, 7, 64] {
            let mut u2: Vec<f32> = u0.iter().map(|&x| x as f32).collect();
            let mut p2: Vec<f32> = p0.iter().map(|&x| x as f32).collect();
            let mut got = vec![[0.0f32; 2]; total];
            let mut at = 0;
            while at < total {
                let end = (at + block).min(total);
                let mut left = vec![0.0f32; end - at];
                let mut right = vec![0.0f32; end - at];
                advance_ff_board_block(
                    arch,
                    &ff,
                    &mut u2,
                    &mut p2,
                    &f_board[at..end],
                    &mut left,
                    &mut right,
                );
                for (i, (l, r)) in left.iter().zip(&right).enumerate() {
                    got[at + i][0] += *l;
                    got[at + i][1] += *r;
                }
                at = end;
            }
            for (t, (got, want)) in got.iter().zip(&want).enumerate() {
                let scale = want[0].abs().max(want[1].abs()).max(1e-3);
                assert!(
                    (got[0] - want[0]).abs() <= 1e-3 * scale
                        && (got[1] - want[1]).abs() <= 1e-3 * scale,
                    "block {block}, sample {t}: {got:?} vs {want:?}"
                );
            }
            // every block size leaves the same state
            for i in 0..len {
                let scale = p_o[i].abs().max(1e-3);
                assert!(
                    (f64::from(p2[i]) - p_o[i]).abs() <= 1e-3 * scale,
                    "block {block}, state p[{i}]"
                );
            }
        }
    }

    #[test]
    fn phantom_slope_regular_matches_scalar_reference_for_all_string_counts() {
        let mut seed = 0x51A7_E060u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let u = ((seed >> 33) as f64) / ((1u64 << 31) as f64);
            2.0 * u - 1.0
        };
        for ns in 1usize..=3 {
            let stride = (4 * ns) as u8;
            let chunk = if ns == 3 { 12 } else { 16 };
            for n_partials in [1usize, 7, 17, 45, 60] {
                let n_real = n_partials * 2 * ns;
                let padded = n_real.div_ceil(chunk) * chunk;
                let mut w = vec![0.0f32; padded];
                let mut u = vec![0.0f32; padded];
                let mut sums = [0.0f64; 12];
                for p in 1..=n_partials {
                    for q in 0..2 {
                        for s in 0..ns {
                            let idx = (p - 1) * 2 * ns + q * ns + s;
                            // Exercise zero weights (muted / above-cutoff lanes) as well as active ones.
                            let wv = if p % 11 == 0 {
                                0.0
                            } else {
                                (0.2 + 0.8 * next().abs()) as f32
                            };
                            let uv = next() as f32;
                            w[idx] = wv;
                            u[idx] = uv;
                            let slot = s * 4 + q * 2 + (p & 1);
                            sums[slot] += f64::from(wv) * f64::from(uv);
                        }
                    }
                }
                // Fill padding lanes of `u` with non-zero junk to verify `w == 0` masks them out.
                for val in &mut u[n_real..padded] {
                    *val = 123.456;
                }
                let (mut want_e, mut want_o) = (0.0f64, 0.0f64);
                for sq in 0..6 {
                    let se = sums[2 * sq];
                    let so = sums[2 * sq + 1];
                    want_e += se * se + so * so;
                    want_o += se * so;
                }
                want_o *= 2.0;
                let (got_e, got_o) = phantom_slope_regular(&w, &u, stride);
                let scale = want_e.abs().max(want_o.abs()).max(1.0);
                assert!(
                    (got_e - want_e).abs() <= 1e-5 * scale
                        && (got_o - want_o).abs() <= 1e-5 * scale,
                    "ns={ns} n_partials={n_partials}: got=({got_e}, {got_o}) want=({want_e}, {want_o})"
                );
            }
        }
    }
}
