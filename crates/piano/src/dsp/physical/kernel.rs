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

/// `delta = a p + b u` over a padded range (the uncoupled strings' free update).
#[inline(always)]
pub(super) fn delta_simd<S: Simd>(
    s: S,
    a: &[f32],
    b: &[f32],
    u: &[f32],
    p: &[f32],
    delta: &mut [f32],
) {
    let (a, _) = S::as_simd_f32s(a);
    let (b, _) = S::as_simd_f32s(b);
    let (u, _) = S::as_simd_f32s(u);
    let (p, _) = S::as_simd_f32s(p);
    let (delta, _) = S::as_mut_simd_f32s(delta);
    for i in 0..p.len() {
        delta[i] = s.mul_add_e_f32s(a[i], p[i], s.mul_f32s(b[i], u[i]));
    }
}

/// `Σ α (p + delta)` over a padded range: the sympathetic bridge's numerator share.
#[inline(always)]
pub(super) fn bridge_sum_simd<S: Simd>(s: S, alpha: &[f32], p: &[f32], delta: &[f32]) -> f64 {
    let (alpha, _) = S::as_simd_f32s(alpha);
    let (p, _) = S::as_simd_f32s(p);
    let (delta, _) = S::as_simd_f32s(delta);
    let mut sum = s.splat_f32s(0.0);
    for i in 0..p.len() {
        sum = s.mul_add_e_f32s(alpha[i], s.add_f32s(p[i], delta[i]), sum);
    }
    f64::from(s.reduce_sum_f32s(sum))
}

/// `delta -= c_alpha · vb` (the bridge's velocity drives the sympathetic modes).
#[inline(always)]
pub(super) fn bridge_apply_simd<S: Simd>(s: S, c_alpha: &[f32], vb: f32, delta: &mut [f32]) {
    let (c_alpha, _) = S::as_simd_f32s(c_alpha);
    let (delta, _) = S::as_mut_simd_f32s(delta);
    let neg = s.splat_f32s(-vb);
    for i in 0..delta.len() {
        delta[i] = s.mul_add_e_f32s(c_alpha[i], neg, delta[i]);
    }
}

/// `delta += c_g · force` (the felt force's drive of the strings).
#[inline(always)]
pub(super) fn force_add_simd<S: Simd>(s: S, c_g: &[f32], force: f32, delta: &mut [f32]) {
    let (c_g, _) = S::as_simd_f32s(c_g);
    let (delta, _) = S::as_mut_simd_f32s(delta);
    let force = s.splat_f32s(force);
    for i in 0..delta.len() {
        delta[i] = s.mul_add_e_f32s(c_g[i], force, delta[i]);
    }
}

/// The uncoupled advance of one sample: `w = p + delta`, `u += 2θ w`, `p += 2 delta`, and
/// returns `Σ γ w`, the strings' transverse force on the bridge.
#[inline(always)]
pub(super) fn advance_uncoupled_simd<S: Simd>(
    s: S,
    two_theta: &[f32],
    gamma: &[f32],
    delta: &[f32],
    u: &mut [f32],
    p: &mut [f32],
) -> f32 {
    let (tt, _) = S::as_simd_f32s(two_theta);
    let (gamma, _) = S::as_simd_f32s(gamma);
    let (delta, _) = S::as_simd_f32s(delta);
    let (u, _) = S::as_mut_simd_f32s(u);
    let (p, _) = S::as_mut_simd_f32s(p);
    let mut acc = s.splat_f32s(0.0);
    for i in 0..p.len() {
        let w = s.add_f32s(p[i], delta[i]);
        acc = s.mul_add_e_f32s(gamma[i], w, acc);
        u[i] = s.mul_add_e_f32s(tt[i], w, u[i]);
        p[i] = s.add_f32s(p[i], s.add_f32s(delta[i], delta[i]));
    }
    s.reduce_sum_f32s(acc)
}

/// Fused `delta = a p + b u` and `acc += α (p + delta)` over a padded sympathetic prefix.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub(super) fn bridge_free_simd<S: Simd>(
    s: S,
    a: &[f32],
    b: &[f32],
    alpha: &[f32],
    u: &[f32],
    p: &[f32],
    delta: &mut [f32],
    acc: &mut S::f32s,
) {
    let (a, _) = S::as_simd_f32s(a);
    let (b, _) = S::as_simd_f32s(b);
    let (alpha, _) = S::as_simd_f32s(alpha);
    let (u, _) = S::as_simd_f32s(u);
    let (p, _) = S::as_simd_f32s(p);
    let (delta, _) = S::as_mut_simd_f32s(delta);
    let mut sum = *acc;
    for i in 0..p.len() {
        let dp = s.mul_add_e_f32s(a[i], p[i], s.mul_f32s(b[i], u[i]));
        delta[i] = dp;
        sum = s.mul_add_e_f32s(alpha[i], s.add_f32s(p[i], dp), sum);
    }
    *acc = sum;
}

/// Fused bridge apply + uncoupled advance on a live sympathetic prefix:
/// `dp = delta - c_alpha * vb`, `w = p + dp`, `f_acc += gamma * w`, `u += 2θ w`, `p += 2 dp`.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub(super) fn bridge_advance_simd<S: Simd>(
    s: S,
    two_theta: &[f32],
    gamma: &[f32],
    c_alpha: &[f32],
    delta: &[f32],
    u: &mut [f32],
    p: &mut [f32],
    vb: f32,
    f_acc: &mut S::f32s,
) {
    let (tt, _) = S::as_simd_f32s(two_theta);
    let (gamma, _) = S::as_simd_f32s(gamma);
    let (ca, _) = S::as_simd_f32s(c_alpha);
    let (delta, _) = S::as_simd_f32s(delta);
    let (u, _) = S::as_mut_simd_f32s(u);
    let (p, _) = S::as_mut_simd_f32s(p);
    let neg_vb = s.splat_f32s(-vb);
    let mut acc = *f_acc;
    for i in 0..p.len() {
        let dp = s.mul_add_e_f32s(ca[i], neg_vb, delta[i]);
        let w = s.add_f32s(p[i], dp);
        acc = s.mul_add_e_f32s(gamma[i], w, acc);
        u[i] = s.mul_add_e_f32s(tt[i], w, u[i]);
        p[i] = s.add_f32s(p[i], s.add_f32s(dp, dp));
    }
    *f_acc = acc;
}

/// First-sample wake of a previously silent sympathetic prefix (`u = p = delta = 0`):
/// `dp = -c_alpha * vb`, `u = 2θ dp`, `p = 2 dp`, `f_acc += gamma * dp`.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub(super) fn bridge_wake_advance_simd<S: Simd>(
    s: S,
    two_theta: &[f32],
    gamma: &[f32],
    c_alpha: &[f32],
    u: &mut [f32],
    p: &mut [f32],
    vb: f32,
    f_acc: &mut S::f32s,
) {
    let (tt, _) = S::as_simd_f32s(two_theta);
    let (gamma, _) = S::as_simd_f32s(gamma);
    let (ca, _) = S::as_simd_f32s(c_alpha);
    let (u, _) = S::as_mut_simd_f32s(u);
    let (p, _) = S::as_mut_simd_f32s(p);
    let neg_vb = s.splat_f32s(-vb);
    let mut acc = *f_acc;
    for i in 0..p.len() {
        let dp = s.mul_f32s(ca[i], neg_vb);
        acc = s.mul_add_e_f32s(gamma[i], dp, acc);
        u[i] = s.mul_f32s(tt[i], dp);
        p[i] = s.add_f32s(dp, dp);
    }
    *f_acc = acc;
}

/// Two-slot (`q = 0` even/odd) SIMD dot product for an uncoupled bass key's sympathetic prefix.
#[inline(always)]
pub(super) fn phantom_slope_2_simd<S: Simd>(s: S, u: &[f32], w0: &[f32], w1: &[f32]) -> (f32, f32) {
    let (u, _) = S::as_simd_f32s(u);
    let (w0, _) = S::as_simd_f32s(w0);
    let (w1, _) = S::as_simd_f32s(w1);
    let mut a0 = s.splat_f32s(0.0);
    let mut a1 = s.splat_f32s(0.0);
    for i in 0..u.len() {
        a0 = s.mul_add_e_f32s(w0[i], u[i], a0);
        a1 = s.mul_add_e_f32s(w1[i], u[i], a1);
    }
    (s.reduce_sum_f32s(a0), s.reduce_sum_f32s(a1))
}

/// Block-outer SIMD kernel for an uncoupled single-string bass phantom key: advances `(u, p)`
/// in registers while accumulating `f[t] += Σ γ w` and the four slope slots `slots[t][0..4]`.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub(super) fn uncoupled_block_phantom_simd<S: Simd>(
    s: S,
    a: &[f32],
    b: &[f32],
    two_theta: &[f32],
    gamma: &[f32],
    w4: [&[f32]; 4],
    u: &mut [f32],
    p: &mut [f32],
    f: &mut [f32],
    slots: &mut [[f32; 4]],
) {
    let n = f.len();
    if n == 0 || p.is_empty() {
        return;
    }
    let zero = s.splat_f32s(0.0);
    let mut acc_f = [zero; MAX_BLOCK];
    let mut acc_s0 = [zero; MAX_BLOCK];
    let mut acc_s1 = [zero; MAX_BLOCK];
    let mut acc_s2 = [zero; MAX_BLOCK];
    let mut acc_s3 = [zero; MAX_BLOCK];
    let (u, _) = S::as_mut_simd_f32s(u);
    let (p, _) = S::as_mut_simd_f32s(p);
    let a = S::as_simd_f32s(a).0;
    let b = S::as_simd_f32s(b).0;
    let tt = S::as_simd_f32s(two_theta).0;
    let gamma = S::as_simd_f32s(gamma).0;
    let w0 = S::as_simd_f32s(w4[0]).0;
    let w1 = S::as_simd_f32s(w4[1]).0;
    let w2 = S::as_simd_f32s(w4[2]).0;
    let w3 = S::as_simd_f32s(w4[3]).0;
    for i in 0..p.len() {
        let mut uv = u[i];
        let mut pv = p[i];
        let av = a[i];
        let bv = b[i];
        let ttv = tt[i];
        let gv = gamma[i];
        let sw0 = w0[i];
        let sw1 = w1[i];
        let sw2 = w2[i];
        let sw3 = w3[i];
        for t in 0..n {
            let delta = s.mul_add_e_f32s(av, pv, s.mul_f32s(bv, uv));
            let w = s.add_f32s(pv, delta);
            acc_f[t] = s.mul_add_e_f32s(gv, w, acc_f[t]);
            uv = s.mul_add_e_f32s(ttv, w, uv);
            pv = s.add_f32s(pv, s.add_f32s(delta, delta));
            acc_s0[t] = s.mul_add_e_f32s(sw0, uv, acc_s0[t]);
            acc_s1[t] = s.mul_add_e_f32s(sw1, uv, acc_s1[t]);
            acc_s2[t] = s.mul_add_e_f32s(sw2, uv, acc_s2[t]);
            acc_s3[t] = s.mul_add_e_f32s(sw3, uv, acc_s3[t]);
        }
        u[i] = uv;
        p[i] = pv;
    }
    for t in 0..n {
        f[t] += s.reduce_sum_f32s(acc_f[t]);
        slots[t][0] += s.reduce_sum_f32s(acc_s0[t]);
        slots[t][1] += s.reduce_sum_f32s(acc_s1[t]);
        slots[t][2] += s.reduce_sum_f32s(acc_s2[t]);
        slots[t][3] += s.reduce_sum_f32s(acc_s3[t]);
    }
}

/// The block-outer kernel of independent uncoupled modes: groups of [`K`] vectors keep their
/// `u`, `p` and coefficients in registers for the whole chunk, and `f[t] += Σ γ w` is
/// accumulated per sample in vector accumulators that reduce once per block (the same shape as
/// [`ff_board_block_simd`] and the measured core's resonator kernel).
#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub(super) fn uncoupled_block_simd<S: Simd>(
    s: S,
    a: &[f32],
    b: &[f32],
    two_theta: &[f32],
    gamma: &[f32],
    u: &mut [f32],
    p: &mut [f32],
    f: &mut [f32],
) {
    let n = f.len();
    if n == 0 || p.is_empty() {
        return;
    }
    let zero = s.splat_f32s(0.0);
    let mut acc = [zero; MAX_BLOCK];
    let acc = &mut acc[..n];
    let (u, _) = S::as_mut_simd_f32s(u);
    let (p, _) = S::as_mut_simd_f32s(p);
    let c = [
        S::as_simd_f32s(a).0,
        S::as_simd_f32s(b).0,
        S::as_simd_f32s(two_theta).0,
        S::as_simd_f32s(gamma).0,
    ];
    let len = p.len();
    let mut i = 0;
    while i + K <= len {
        uncoupled_group::<S, K>(s, c, u, p, i, acc);
        i += K;
    }
    while i < len {
        uncoupled_group::<S, 1>(s, c, u, p, i, acc);
        i += 1;
    }
    for (o, &a) in f.iter_mut().zip(acc.iter()) {
        *o += s.reduce_sum_f32s(a);
    }
}

/// One group's block step for `N` vectors held in registers (a generic `#[inline(always)]`
/// function, not a closure, so it inlines into the `#[target_feature]` context).
#[inline(always)]
fn uncoupled_group<S: Simd, const N: usize>(
    s: S,
    c: [&[S::f32s]; 4],
    u: &mut [S::f32s],
    p: &mut [S::f32s],
    i: usize,
    acc: &mut [S::f32s],
) {
    let [a, b, tt, gamma] = c;
    let mut u_vec: [S::f32s; N] = core::array::from_fn(|j| u[i + j]);
    let mut p_vec: [S::f32s; N] = core::array::from_fn(|j| p[i + j]);
    let a: [S::f32s; N] = core::array::from_fn(|j| a[i + j]);
    let b: [S::f32s; N] = core::array::from_fn(|j| b[i + j]);
    let tt: [S::f32s; N] = core::array::from_fn(|j| tt[i + j]);
    let gamma: [S::f32s; N] = core::array::from_fn(|j| gamma[i + j]);
    for slot in acc.iter_mut() {
        let mut out = *slot;
        for j in 0..N {
            let delta = s.mul_add_e_f32s(a[j], p_vec[j], s.mul_f32s(b[j], u_vec[j]));
            let w = s.add_f32s(p_vec[j], delta);
            out = s.mul_add_e_f32s(gamma[j], w, out);
            u_vec[j] = s.mul_add_e_f32s(tt[j], w, u_vec[j]);
            p_vec[j] = s.add_f32s(p_vec[j], s.add_f32s(delta, delta));
        }
        *slot = out;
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

    /// The block-outer uncoupled kernel (state in registers over the whole chunk) against a
    /// scalar `f64` oracle stepped sample by sample, and against the per-sample kernels the
    /// serial keys use, at block sizes that exercise the full groups and the single-vector tail.
    #[test]
    fn uncoupled_block_matches_the_scalar_oracle_at_every_block_size() {
        const LEN: usize = 144; // nine vectors of 16: two groups of K and a single
        let arch = Arch::new();
        for n in [1usize, 2, 7, 33, 64] {
            let u0 = random(LEN, 11);
            let p0 = random(LEN, 12);
            let (mut a, mut b, mut gamma, mut two_theta) = (vec![], vec![], vec![], vec![]);
            for i in 0..LEN {
                let (ai, bi, _, theta) = trapezoid(i);
                a.push(ai as f32);
                b.push(bi as f32);
                gamma.push((0.01 * (1 + i % 9) as f64) as f32);
                two_theta.push((2.0 * theta) as f32);
            }
            // block-outer
            let (mut u, mut p, mut f) = (u0.clone(), p0.clone(), vec![0.25f32; n]);
            {
                struct Run<'a>([&'a [f32]; 4], &'a mut [f32], &'a mut [f32], &'a mut [f32]);
                impl WithSimd for Run<'_> {
                    type Output = ();
                    #[inline(always)]
                    fn with_simd<S: Simd>(self, s: S) {
                        let [a, b, tt, gamma] = self.0;
                        uncoupled_block_simd(s, a, b, tt, gamma, self.1, self.2, self.3);
                    }
                }
                arch.dispatch(Run([&a, &b, &two_theta, &gamma], &mut u, &mut p, &mut f));
            }
            // per-sample kernels
            let (mut u_ps, mut p_ps, mut f_ps) = (u0.clone(), p0.clone(), vec![0.25f32; n]);
            let mut delta = vec![0.0f32; LEN];
            for out in f_ps.iter_mut() {
                struct Step<'a>([&'a [f32]; 4], &'a mut [f32], &'a mut [f32], &'a mut [f32]);
                impl WithSimd for Step<'_> {
                    type Output = f32;
                    #[inline(always)]
                    fn with_simd<S: Simd>(self, s: S) -> f32 {
                        let [a, b, tt, gamma] = self.0;
                        delta_simd(s, a, b, self.1, self.2, self.3);
                        advance_uncoupled_simd(s, tt, gamma, self.3, self.1, self.2)
                    }
                }
                *out += arch.dispatch(Step(
                    [&a, &b, &two_theta, &gamma],
                    &mut u_ps,
                    &mut p_ps,
                    &mut delta,
                ));
            }
            // scalar oracle
            let (mut uo, mut po): (Vec<f64>, Vec<f64>) = (
                u0.iter().map(|&x| f64::from(x)).collect(),
                p0.iter().map(|&x| f64::from(x)).collect(),
            );
            for t in 0..n {
                let mut force = 0.25f64;
                for i in 0..LEN {
                    let delta = f64::from(a[i]) * po[i] + f64::from(b[i]) * uo[i];
                    let w = po[i] + delta;
                    force += f64::from(gamma[i]) * w;
                    uo[i] += f64::from(two_theta[i]) * w;
                    po[i] += 2.0 * delta;
                }
                let close = |got: f32, want: f64, what: &str| {
                    assert!(
                        (f64::from(got) - want).abs() <= 1e-4 * want.abs().max(1.0),
                        "n={n} {what}: {got} vs {want}"
                    );
                };
                close(f[t], force, "block force");
                close(f_ps[t], force, "per-sample force");
            }
            for i in 0..LEN {
                for (got, want, what) in [(&u, &uo, "u"), (&p, &po, "p")] {
                    assert!(
                        (f64::from(got[i]) - want[i]).abs() <= 1e-4 * want[i].abs().max(1.0),
                        "n={n} block {what}[{i}]: {} vs {}",
                        got[i],
                        want[i]
                    );
                }
                assert_eq!(u[i].to_bits(), u_ps[i].to_bits(), "n={n} u[{i}] bits");
                assert_eq!(p[i].to_bits(), p_ps[i].to_bits(), "n={n} p[{i}] bits");
            }
        }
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
