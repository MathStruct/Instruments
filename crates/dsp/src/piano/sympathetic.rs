//! Sample-by-sample resistive bridge on the undamped modes of the compact prefix.
//!
//! The pre-update bridge signal is a rank-one sum across all the coupled runs. Each mode's
//! self-term is subtracted from the bridge loss, since its measured decay already includes
//! the loss to the bridge. Hammer contact supplies pending energy after the ringing update.

use core::ops::Range;

use super::coeffs::CoeffSet;
use super::resonator::{Bank, MAX_BLOCK, ModeState};

/// Writes the effective coefficients and returns this key's contribution to Σα².
pub(super) fn prepare_run(
    set: &CoeffSet,
    state: &mut ModeState,
    range: Range<usize>,
    damping: f32,
    alpha_scale: f32,
    h: f32,
) -> f32 {
    let b = &set.bank;
    if damping <= 0.0 {
        state.sc_r[range.clone()].copy_from_slice(&b.cr[range.clone()]);
        state.sc_i[range.clone()].copy_from_slice(&b.ci[range.clone()]);
    } else {
        for i in range.clone() {
            state.sc_r[i] = (1.0 - damping) * b.cr[i] + damping * b.dr[i];
            state.sc_i[i] = (1.0 - damping) * b.ci[i] + damping * b.di[i];
        }
    }
    let mut sum = 0.0;
    for i in range {
        let alpha = alpha_scale * set.alpha_base[i];
        state.s_alpha[i] = alpha;
        state.s_h_alpha2[i] = h * alpha * alpha;
        sum += alpha * alpha;
    }
    sum
}

pub(super) struct Bridge<'a> {
    pub bank: &'a Bank,
    pub state: &'a mut ModeState,
    pub runs: &'a [Range<usize>],
    pub contacts: &'a [usize],
    pub key_ranges: &'a [Range<usize>],
    pub shares: &'a [[f32; MAX_BLOCK]],
    pub scale: f32,
    pub left: &'a mut [f32],
    pub right: &'a mut [f32],
}

impl pulp::WithSimd for Bridge<'_> {
    type Output = ();

    #[inline(always)]
    fn with_simd<S: pulp::Simd>(self, simd: S) {
        let lanes = core::mem::size_of::<S::f32s>() / size_of::<f32>();
        for t in 0..self.left.len() {
            let mut sums = [simd.splat_f32s(0.0); 3];
            let mut tails = [0.0; 3];
            for range in self.runs {
                let split = range.end - range.len() % lanes;
                sum_run(simd, self.bank, self.state, range.start..split, &mut sums);
                sum_run(
                    pulp::Scalar,
                    self.bank,
                    self.state,
                    split..range.end,
                    &mut tails,
                );
            }
            self.left[t] += simd.reduce_sum_f32s(sums[0]) + tails[0];
            self.right[t] += simd.reduce_sum_f32s(sums[1]) + tails[1];
            let bridge = (simd.reduce_sum_f32s(sums[2]) + tails[2]) * self.scale;

            for range in self.runs {
                let split = range.end - range.len() % lanes;
                advance_run(simd, self.state, range.start..split, bridge);
                advance_run(pulp::Scalar, self.state, split..range.end, bridge);
            }
            for &key in self.contacts {
                let range = &self.key_ranges[key];
                let split = range.end - range.len() % lanes;
                let share = self.shares[key][t];
                transfer_run(simd, self.state, range.start..split, share);
                transfer_run(pulp::Scalar, self.state, split..range.end, share);
            }
        }
    }
}

#[inline(always)]
fn sum_run<S: pulp::Simd>(
    s: S,
    bank: &Bank,
    state: &ModeState,
    r: Range<usize>,
    sum: &mut [S::f32s; 3],
) {
    let zr = S::as_simd_f32s(&state.zr[r.clone()]).0;
    let zi = S::as_simd_f32s(&state.zi[r.clone()]).0;
    let g0r = S::as_simd_f32s(&bank.g0r[r.clone()]).0;
    let g0n = S::as_simd_f32s(&bank.g0n[r.clone()]).0;
    let g1r = S::as_simd_f32s(&bank.g1r[r.clone()]).0;
    let g1n = S::as_simd_f32s(&bank.g1n[r.clone()]).0;
    let alpha = S::as_simd_f32s(&state.s_alpha[r]).0;
    for i in 0..zr.len() {
        sum[0] = s.mul_add_e_f32s(g0r[i], zr[i], sum[0]);
        sum[0] = s.mul_add_e_f32s(g0n[i], zi[i], sum[0]);
        sum[1] = s.mul_add_e_f32s(g1r[i], zr[i], sum[1]);
        sum[1] = s.mul_add_e_f32s(g1n[i], zi[i], sum[1]);
        sum[2] = s.mul_add_e_f32s(alpha[i], zr[i], sum[2]);
    }
}

#[inline(always)]
fn rotate<S: pulp::Simd>(
    s: S,
    re: S::f32s,
    im: S::f32s,
    cr: S::f32s,
    ci: S::f32s,
) -> (S::f32s, S::f32s) {
    let dr = s.mul_add_e_f32s(cr, re, s.neg_f32s(s.mul_f32s(ci, im)));
    let di = s.mul_add_e_f32s(cr, im, s.mul_f32s(ci, re));
    (s.add_f32s(re, dr), s.add_f32s(im, di))
}

#[inline(always)]
fn advance_run<S: pulp::Simd>(s: S, state: &mut ModeState, r: Range<usize>, bridge: f32) {
    let zr = S::as_mut_simd_f32s(&mut state.zr[r.clone()]).0;
    let zi = S::as_mut_simd_f32s(&mut state.zi[r.clone()]).0;
    let cr = S::as_simd_f32s(&state.sc_r[r.clone()]).0;
    let ci = S::as_simd_f32s(&state.sc_i[r.clone()]).0;
    let alpha = S::as_simd_f32s(&state.s_alpha[r.clone()]).0;
    let self_term = S::as_simd_f32s(&state.s_h_alpha2[r]).0;
    let negative_bridge = s.splat_f32s(-bridge);
    for i in 0..zr.len() {
        let shared = s.mul_add_e_f32s(alpha[i], negative_bridge, zr[i]);
        let re = s.mul_add_e_f32s(self_term[i], zr[i], shared);
        (zr[i], zi[i]) = rotate(s, re, zi[i], cr[i], ci[i]);
    }
}

#[inline(always)]
fn transfer_run<S: pulp::Simd>(s: S, state: &mut ModeState, r: Range<usize>, share: f32) {
    let zr = S::as_mut_simd_f32s(&mut state.zr[r.clone()]).0;
    let zi = S::as_mut_simd_f32s(&mut state.zi[r.clone()]).0;
    let ur = S::as_mut_simd_f32s(&mut state.ur[r.clone()]).0;
    let ui = S::as_mut_simd_f32s(&mut state.ui[r.clone()]).0;
    let cr = S::as_simd_f32s(&state.sc_r[r.clone()]).0;
    let ci = S::as_simd_f32s(&state.sc_i[r]).0;
    let q = s.splat_f32s(share);
    let nq = s.splat_f32s(-share);
    for i in 0..zr.len() {
        let (vr, vi) = rotate(s, ur[i], ui[i], cr[i], ci[i]);
        zr[i] = s.mul_add_e_f32s(q, vr, zr[i]);
        zi[i] = s.mul_add_e_f32s(q, vi, zi[i]);
        ur[i] = s.mul_add_e_f32s(nq, vr, vr);
        ui[i] = s.mul_add_e_f32s(nq, vi, vi);
    }
}

#[cfg(test)]
mod tests;
