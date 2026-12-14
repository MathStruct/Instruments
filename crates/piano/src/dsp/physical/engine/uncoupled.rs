//! The uncoupled physical strings (T-092, format v10, `strings = "uncoupled"`): the Rust
//! counterpart of `PhysicalPiano.step_uncoupled!`. Every key advances on its own with no bridge
//! velocity, each hammer contact is a scalar Hunt–Crossley solve with the compliance
//! `h/(2 m_H) + Σ c g²`, and only the sympathetic bridge couples the strings: the first
//! polarisation of the first string of every undamped key, through self-term-subtracted
//! coefficients (`refresh_eff`).
//!
//! Per chunk the keys fall into three classes:
//!
//! * *serial* keys — in hammer contact, or carrying live bass phantoms — advance sample by
//!   sample over their whole span (the hammer and the phantom slope need every mode's state);
//! * *bridge* keys — undamped keys while the sympathetic bridge runs — advance their short
//!   sympathetic prefix sample by sample, the bridge velocity being shared;
//! * every other range (the rest span of a bridge key, a whole damped or free key) is
//!   independent of everything else in the chunk and runs the block-outer SIMD kernel
//!   ([`kernel::uncoupled_block_simd`]), on the pool's workers when the work is large enough:
//!   one parallel pass and one join per chunk, no per-sample barrier.

use super::super::coeffs::{coeff_from_d_f32, coeff_trapezoid_f32};
use super::super::hammer;
use super::super::kernel::{self, RunDecay};
use super::{
    CHECK_INTERVAL, MAX_PHANTOM_MODES, PhysicalEngine, PhysicalKeyState, PhysicalStrings,
    RELEASE_POS, phantom_slope,
};
use crate::dsp::engine::PedalSettings;
use crate::dsp::parallel::{Executor, chunk_min_work};
use crate::dsp::physical::PhysicalCoeffSet;
use crate::dsp::resonator::MAX_BLOCK;
use crate::model_file::KEYS;

/// A range of one key's modes the block-outer kernel advances.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct BlockRange {
    k: usize,
    start: usize,
    len: usize,
    decay: RunDecay,
}

/// The uncoupled engine's own state: the sympathetic coefficients and the chunk's key lists.
#[derive(Clone, Debug, Default)]
pub(super) struct UncoupledState {
    /// Self-term-subtracted `a`, `b` and `c` of each key's prefix lanes while the bridge runs;
    /// the lanes that are not sympathetic carry their ordinary values.
    a_eff: Vec<f32>,
    b_eff: Vec<f32>,
    c_eff: Vec<f32>,
    /// The sympathetic coupling `α̃` (zero off the sympathetic modes) and `c_eff α̃`.
    alpha: Vec<f32>,
    c_alpha: Vec<f32>,
    /// `c g` of the chunk's contacts under the coefficients in use.
    c_g: Vec<f32>,
    /// The damping weight each key's effective coefficients were built for (−1: none yet).
    eff_w: Vec<f32>,
    eff_amount: f64,
    /// The scalar hammer compliance `h/(2 m_H) + Σ c g²` of the keys in contact.
    compliance: Vec<f64>,
    /// The phantoms' force of the chunk (before the amount's scaling).
    f_long: Vec<f64>,
    blocks: Vec<BlockRange>,
    phantom_blocks: Vec<BlockRange>,
    phantom_slots: Vec<[[f32; 4]; MAX_BLOCK]>,
    in_serial: Vec<bool>,
    serial: Vec<usize>,
    bridge: Vec<usize>,
}

impl UncoupledState {
    pub(super) fn new(strings: PhysicalStrings, total: usize) -> Self {
        if strings != PhysicalStrings::Uncoupled {
            return Self::default();
        }
        let z = || vec![0.0f32; total];
        Self {
            a_eff: z(),
            b_eff: z(),
            c_eff: z(),
            alpha: z(),
            c_alpha: z(),
            c_g: z(),
            eff_w: vec![-1.0; KEYS],
            eff_amount: -1.0,
            compliance: vec![0.0; KEYS],
            f_long: vec![0.0; MAX_BLOCK],
            blocks: vec![BlockRange::default(); KEYS],
            phantom_blocks: vec![BlockRange::default(); KEYS],
            phantom_slots: vec![[[0.0f32; 4]; MAX_BLOCK]; KEYS],
            in_serial: vec![false; KEYS],
            serial: vec![0; KEYS],
            bridge: vec![0; KEYS],
        }
    }

    /// Forgets the effective coefficients (after a coefficient swap or a silence).
    pub(super) fn invalidate(&mut self) {
        self.eff_w.fill(-1.0);
        self.eff_amount = -1.0;
    }
}

impl PhysicalEngine {
    /// Builds key `k`'s sympathetic coefficients for damping weight `w` and bridge `amount`
    /// (`PhysicalPiano.sympathetic_coefficients!`): the coupling is capped so that 0.9 of the
    /// mode's own damping covers the bridge's self term, which the damping then gives back
    /// (`d_eff = d − h/2 Y₀ α̃² ≥ 0.1 d`), keeping the discrete update passive.
    fn refresh_eff(&mut self, k: usize, w: f32, amount: f64, y0: f64) {
        let coeff = &*self.coeff;
        let h = self.h;
        let s = coeff.spans[k].start;
        let e = s + coeff.symp_len[k];
        let unc = &mut self.unc;
        for i in s..e {
            if coeff.muted[i] {
                unc.a_eff[i] = 0.0;
                unc.b_eff[i] = 0.0;
                unc.c_eff[i] = 0.0;
                unc.alpha[i] = 0.0;
                unc.c_alpha[i] = 0.0;
                continue;
            }
            let theta = coeff.theta[i];
            let sigma =
                coeff.sigma_int[i] + f64::from(w) * (coeff.sigma_damped[i] - coeff.sigma_int[i]);
            let hy = h * y0;
            if coeff.symp_mode[i] && sigma > 0.0 && hy > 0.0 {
                let z = (h * sigma).tanh();
                let cap = (0.9 * 2.0 * z / hy).sqrt();
                let alpha = (coeff.raw_gamma[i] * amount.sqrt()).min(cap);
                let alpha_t = alpha * (1.0 + theta * theta).sqrt();
                let d_eff = ((1.0 + theta * theta) * z - 0.5 * hy * alpha_t * alpha_t).max(0.0);
                if alpha_t.is_finite() && d_eff.is_finite() {
                    let (a, b, c) = coeff_from_d_f32(theta, h, d_eff);
                    unc.a_eff[i] = a;
                    unc.b_eff[i] = b;
                    unc.c_eff[i] = c as f32;
                    unc.alpha[i] = alpha_t as f32;
                    unc.c_alpha[i] = (c * alpha_t) as f32;
                } else {
                    let (a, b, c) = coeff_trapezoid_f32(theta, h, sigma);
                    unc.a_eff[i] = a;
                    unc.b_eff[i] = b;
                    unc.c_eff[i] = c as f32;
                    unc.alpha[i] = 0.0;
                    unc.c_alpha[i] = 0.0;
                }
            } else {
                let (a, b, c) = coeff_trapezoid_f32(theta, h, sigma);
                unc.a_eff[i] = a;
                unc.b_eff[i] = b;
                unc.c_eff[i] = c as f32;
                unc.alpha[i] = 0.0;
                unc.c_alpha[i] = 0.0;
            }
        }
        unc.eff_w[k] = w;
    }

    /// Renders one chunk of the uncoupled strings. Never allocates.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_chunk_uncoupled(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        sustain: f32,
        pedal_settings: &PedalSettings,
        sympathetic_amount: f64,
        phantom_amount: f64,
        executor: &mut Executor,
        min_work: usize,
    ) {
        let n = left.len();
        debug_assert_eq!(n, right.len());
        let rest = pedal_settings.rest(sustain);
        let amount = if sympathetic_amount.is_nan() {
            0.0
        } else {
            sympathetic_amount.clamp(0.0, 2.0)
        };
        let y0 = self.model.soundboard.y0;
        let possible = amount > 0.0 && y0 > 0.0 && self.coeff.quality.sympathetic_partials > 0;
        self.sympathetic = possible;
        let (active_n, contact_n) = self.prepare_chunk(rest, possible);
        let samples = n as u64;
        for ks in self.keys.iter_mut() {
            if ks.held {
                ks.hold_samples = ks.hold_samples.saturating_add(samples);
            }
        }
        if phantom_amount == 0.0 && self.phantom_live.iter().any(|&v| v) {
            *self.phantom_u = [[0.0; MAX_PHANTOM_MODES]; KEYS];
            *self.phantom_p = [[0.0; MAX_PHANTOM_MODES]; KEYS];
            *self.phantom_dc = [0.0; KEYS];
            self.phantom_live = [false; KEYS];
        }
        if !self.keys.iter().any(|k| k.live)
            && !self.board_live
            && !self.phantom_live.iter().any(|&v| v)
        {
            return;
        }

        // The bridge runs while at least two dampers are lifted and one such key vibrates.
        let n_undamped = self.w.iter().filter(|&&w| w < 1.0).count();
        let symp_on = possible
            && n_undamped >= 2
            && self.active[..active_n]
                .iter()
                .any(|&k| self.w[k] < 1.0 && self.keys[k].live);
        if self.unc.eff_amount != amount {
            self.unc.eff_w.fill(-1.0);
            self.unc.eff_amount = amount;
        }
        let mut den = 0.0f64;
        if symp_on {
            for idx in 0..active_n {
                let k = self.active[idx];
                let w = self.w[k];
                if w < 1.0 && self.coeff.has_symp[k] {
                    if self.unc.eff_w[k] != w {
                        self.refresh_eff(k, w, amount, y0);
                    }
                    let s = self.coeff.spans[k].start;
                    for i in s..s + self.coeff.symp_len[k] {
                        let a = f64::from(self.unc.alpha[i]);
                        den += f64::from(self.unc.c_eff[i]) * a * a;
                    }
                }
            }
        }

        // Scalar hammer compliance and `c g` of the keys in contact, under the coefficients in use.
        for idx in 0..contact_n {
            let k = self.contacts[idx];
            let w = self.w[k];
            let s = self.coeff.spans[k].start;
            let e = self.coeff.spans[k].end;
            let prefix_end = s + self.coeff.symp_len[k];
            let part = symp_on && w < 1.0 && self.coeff.has_symp[k];
            let mut compliance = 0.0f64;
            for i in s..e {
                let c = if part && i < prefix_end {
                    self.unc.c_eff[i]
                } else if w <= 0.0 {
                    self.coeff.c_free[i]
                } else if w >= 1.0 {
                    self.coeff.c_damped[i]
                } else {
                    self.c_blend[i]
                };
                let gi = self.g[i];
                self.unc.c_g[i] = c * gi;
                compliance += f64::from(c) * f64::from(gi) * f64::from(gi);
            }
            self.unc.compliance[k] = self.h / (2.0 * self.coeff.hammer_mass[k]) + compliance;
        }

        // Classify the active keys.
        let phantom_on = phantom_amount > 0.0 && self.coeff.phantom.has_phantom;
        let (mut serial_n, mut bridge_n, mut block_n, mut pblock_n) = (0, 0, 0, 0);
        let mut weights = [0usize; KEYS];
        self.unc.in_serial.fill(false);
        for idx in 0..active_n {
            let k = self.active[idx];
            let w = self.w[k];
            let live = self.keys[k].live;
            let s = self.coeff.spans[k].start;
            let prefix = self.coeff.symp_len[k];
            let len = self.active_len[k];
            let part = symp_on && w < 1.0 && self.coeff.has_symp[k];
            let has_ph = phantom_on && self.coeff.phantom.n_modes[k] > 0;
            let fast_ph = has_ph && self.coeff.phantom.slope_w4_start[k] != usize::MAX;
            let serial = self.keys[k].hammer.in_contact || (has_ph && live && !fast_ph);
            let decay = if w <= 0.0 {
                RunDecay::Free
            } else if w >= 1.0 {
                RunDecay::Damped
            } else {
                RunDecay::Blended
            };
            let mut block = None;
            if serial {
                self.unc.serial[serial_n] = k;
                self.unc.in_serial[k] = true;
                serial_n += 1;
            } else if part {
                self.unc.bridge[bridge_n] = k;
                bridge_n += 1;
                if live && len > prefix {
                    block = Some((s + prefix, len - prefix));
                }
            } else if live && len > 0 {
                block = Some((s, len));
            }
            if let Some((start, len)) = block {
                let range = BlockRange {
                    k,
                    start,
                    len,
                    decay,
                };
                if fast_ph {
                    self.unc.phantom_blocks[pblock_n] = range;
                    pblock_n += 1;
                } else {
                    self.unc.blocks[block_n] = range;
                    block_n += 1;
                    weights[k] = len;
                }
            }
        }
        if phantom_on {
            for &kb in &self.coeff.phantom.active_keys {
                let k = usize::from(kb);
                if self.coeff.phantom.slope_w4_start[k] != usize::MAX && !self.unc.in_serial[k] {
                    self.unc.phantom_slots[k][..n].fill([0.0; 4]);
                }
            }
        }

        // Share the block ranges with the pool: one pass, one join.
        let pool = match executor {
            Executor::Dedicated(pool) => Some(*pool).filter(|pool| {
                self.utasks
                    .plan(&weights, chunk_min_work(min_work, n), pool, &self.coeff)
            }),
            _ => None,
        };
        if pool.is_some() {
            for b in &self.unc.blocks[..block_n] {
                self.utasks.stage(
                    b.k,
                    b.start,
                    b.len,
                    b.decay,
                    &self.u,
                    &self.p,
                    &self.a_blend,
                    &self.b_blend,
                );
            }
        }

        self.f_transverse[..n].fill(0.0);
        self.unc.f_long[..n].fill(0.0);
        {
            let Self {
                utasks,
                coeff,
                keys,
                u,
                p,
                delta,
                g,
                gdisp,
                a_blend,
                b_blend,
                phantom_u,
                phantom_p,
                phantom_dc,
                phantom_live,
                f_transverse,
                active_len,
                w,
                unc,
                arch,
                h,
                ..
            } = self;
            let UncoupledState {
                a_eff,
                b_eff,
                alpha,
                c_alpha,
                c_g,
                compliance,
                f_long,
                blocks,
                phantom_blocks,
                phantom_slots,
                in_serial,
                serial,
                bridge,
                ..
            } = unc;
            let chunk = UncoupledChunk {
                coeff,
                keys,
                u,
                p,
                delta,
                g,
                gdisp,
                a_blend,
                b_blend,
                a_eff,
                b_eff,
                alpha,
                c_alpha,
                c_g,
                compliance,
                active_len,
                w,
                phantom_amount,
                phantom_u,
                phantom_p,
                phantom_dc,
                phantom_live,
                phantom_slots,
                in_serial,
                f_transverse: &mut f_transverse[..n],
                f_long: &mut f_long[..n],
                serial: &serial[..serial_n],
                bridge: &bridge[..bridge_n],
                phantom_blocks: &phantom_blocks[..pblock_n],
                // With workers the blocks run there; otherwise right after the serial part.
                blocks: if pool.is_some() {
                    &[]
                } else {
                    &blocks[..block_n]
                },
                symp_on,
                y0,
                den,
                h: *h,
            };
            if let Some(pool) = pool {
                struct Guard<'a> {
                    utasks: &'a mut super::super::tasks::UncoupledTasks,
                    pool: &'a crate::dsp::parallel::RealTimePool,
                }
                impl Drop for Guard<'_> {
                    fn drop(&mut self) {
                        self.utasks.finish(self.pool);
                    }
                }
                let guard = Guard { utasks, pool };
                guard.utasks.run(pool, n, || arch.dispatch(chunk));
                guard.utasks.add_forces(&mut f_transverse[..n]);
                for b in &blocks[..block_n] {
                    guard.utasks.read_back(b.k, u, p);
                }
                drop(guard);
            } else {
                arch.dispatch(chunk);
            }
        }

        // The soundboard: every mode is feed-forward (`nc == 0`), plus the direct radiation.
        {
            let Self {
                coeff,
                ff_u,
                ff_p,
                f_transverse,
                f_board,
                board_live,
                arch,
                unc,
                ..
            } = self;
            arch.dispatch(BoardStage {
                coeff,
                ff_u,
                ff_p,
                f_transverse: &f_transverse[..n],
                f_board: &mut f_board[..n],
                f_long: &unc.f_long[..n],
                phantom_amount,
                left,
                right,
                board_live,
            });
        }
        if let Some(board) = self
            .board_convolutions
            .at(self.coeff.rate_factor, self.coeff.oversample)
        {
            self.board_live = board.process(&self.f_board[..n], left, right);
        }
        self.since_check += n;
        if self.since_check >= CHECK_INTERVAL {
            self.since_check = 0;
            self.check_activity();
        }
    }
}

/// The soundboard of one uncoupled chunk: `f_board = f_transverse + f_long`, the direct
/// radiation, and the feed-forward modes, in the dispatched SIMD target.
struct BoardStage<'a> {
    coeff: &'a PhysicalCoeffSet,
    ff_u: &'a mut [f32],
    ff_p: &'a mut [f32],
    f_transverse: &'a [f32],
    f_board: &'a mut [f32],
    f_long: &'a [f64],
    phantom_amount: f64,
    left: &'a mut [f32],
    right: &'a mut [f32],
    board_live: &'a mut bool,
}

impl pulp::WithSimd for BoardStage<'_> {
    type Output = ();

    #[inline(always)]
    fn with_simd<S: pulp::Simd>(self, simd: S) {
        let board = &self.coeff.board;
        for t in 0..self.left.len() {
            let f_rad = f64::from(self.f_transverse[t]) + self.f_long[t] * self.phantom_amount;
            self.f_board[t] = f_rad as f32;
            if f_rad != 0.0 {
                *self.board_live = true;
            }
            self.left[t] += (board.direct_gain[0] * f_rad) as f32;
            self.right[t] += (board.direct_gain[1] * f_rad) as f32;
        }
        kernel::ff_board_block_simd(
            simd,
            &board.ff,
            &mut self.ff_u[..board.ff.len],
            &mut self.ff_p[..board.ff.len],
            [self.f_transverse, self.f_board],
            self.left,
            self.right,
        );
    }
}

/// The ordinary (non-sympathetic) `a`, `b` of a key over `s..e` at damping weight `w`.
#[inline(always)]
fn ordinary<'a>(
    coeff: &'a PhysicalCoeffSet,
    a_blend: &'a [f32],
    b_blend: &'a [f32],
    w: f32,
    s: usize,
    e: usize,
) -> (&'a [f32], &'a [f32]) {
    if w <= 0.0 {
        (&coeff.a_free[s..e], &coeff.b_free[s..e])
    } else if w >= 1.0 {
        (&coeff.a_damped[s..e], &coeff.b_damped[s..e])
    } else {
        (&a_blend[s..e], &b_blend[s..e])
    }
}

/// One chunk's serial and bridge keys, and the block ranges not handed to workers.
struct UncoupledChunk<'a> {
    coeff: &'a PhysicalCoeffSet,
    keys: &'a mut [PhysicalKeyState; KEYS],
    u: &'a mut [f32],
    p: &'a mut [f32],
    delta: &'a mut [f32],
    g: &'a [f32],
    gdisp: &'a [f32],
    a_blend: &'a [f32],
    b_blend: &'a [f32],
    a_eff: &'a [f32],
    b_eff: &'a [f32],
    alpha: &'a [f32],
    c_alpha: &'a [f32],
    c_g: &'a [f32],
    compliance: &'a [f64],
    active_len: &'a [usize; KEYS],
    w: &'a [f32; KEYS],
    phantom_amount: f64,
    phantom_u: &'a mut [[f64; MAX_PHANTOM_MODES]; KEYS],
    phantom_p: &'a mut [[f64; MAX_PHANTOM_MODES]; KEYS],
    phantom_dc: &'a mut [f64; KEYS],
    phantom_live: &'a mut [bool; KEYS],
    phantom_slots: &'a mut [[[f32; 4]; MAX_BLOCK]],
    in_serial: &'a [bool],
    f_transverse: &'a mut [f32],
    f_long: &'a mut [f64],
    serial: &'a [usize],
    bridge: &'a [usize],
    phantom_blocks: &'a [BlockRange],
    blocks: &'a [BlockRange],
    symp_on: bool,
    y0: f64,
    den: f64,
    h: f64,
}

impl pulp::WithSimd for UncoupledChunk<'_> {
    type Output = ();

    #[inline(always)]
    fn with_simd<S: pulp::Simd>(self, simd: S) {
        let UncoupledChunk {
            coeff,
            keys,
            u,
            p,
            delta,
            g,
            gdisp,
            a_blend,
            b_blend,
            a_eff,
            b_eff,
            alpha,
            c_alpha,
            c_g,
            compliance,
            active_len,
            w,
            phantom_amount,
            phantom_u,
            phantom_p,
            phantom_dc,
            phantom_live,
            phantom_slots,
            in_serial,
            f_transverse,
            f_long,
            serial,
            bridge,
            phantom_blocks,
            blocks,
            symp_on,
            y0,
            den,
            h,
        } = self;
        let n = f_transverse.len();
        let ph = &coeff.phantom;
        let phantom_step = phantom_amount > 0.0 && ph.has_phantom;
        let bridge_on = symp_on && (!serial.is_empty() || !bridge.is_empty());
        let serial_phantoms = phantom_step
            && ph.active_keys.iter().any(|&kb| {
                let k = usize::from(kb);
                in_serial[k] || ph.slope_w4_start[k] == usize::MAX
            });
        if !serial.is_empty() || bridge_on || serial_phantoms {
            for t in 0..n {
                let mut num = 0.0f64;
                // The serial keys: the free update, the hammer's force and the bridge's numerator.
                for &k in serial {
                    let s = coeff.spans[k].start;
                    let len = active_len[k];
                    let e = s + len;
                    let prefix = coeff.symp_len[k].min(len);
                    let part = bridge_on && w[k] < 1.0 && coeff.has_symp[k];
                    let (oa, ob) = ordinary(coeff, a_blend, b_blend, w[k], s, e);
                    if part {
                        kernel::delta_simd(
                            simd,
                            &a_eff[s..s + prefix],
                            &b_eff[s..s + prefix],
                            &u[s..s + prefix],
                            &p[s..s + prefix],
                            &mut delta[s..s + prefix],
                        );
                        kernel::delta_simd(
                            simd,
                            &oa[prefix..],
                            &ob[prefix..],
                            &u[s + prefix..e],
                            &p[s + prefix..e],
                            &mut delta[s + prefix..e],
                        );
                    } else {
                        kernel::delta_simd(simd, oa, ob, &u[s..e], &p[s..e], &mut delta[s..e]);
                    }
                    if keys[k].hammer.in_contact {
                        let (v, y) = kernel::contact_probe_simd(
                            simd,
                            &g[s..e],
                            &gdisp[s..e],
                            &u[s..e],
                            &p[s..e],
                            &delta[s..e],
                        );
                        let hm = &mut keys[k].hammer;
                        let dv = hm.vel - v;
                        let deformation = hm.pos - y + h / 2.0 * dv;
                        hm.force = hammer::solve_hammer_force(
                            deformation,
                            dv,
                            h / 2.0 * compliance[k],
                            compliance[k],
                            hm.stiffness,
                            coeff.felt_p[k],
                            coeff.felt_alpha[k],
                        )
                        .0;
                    }
                    if keys[k].hammer.force != 0.0 {
                        kernel::force_add_simd(
                            simd,
                            &c_g[s..e],
                            keys[k].hammer.force as f32,
                            &mut delta[s..e],
                        );
                    }
                    if part {
                        num += kernel::bridge_sum_simd(
                            simd,
                            &alpha[s..s + prefix],
                            &p[s..s + prefix],
                            &delta[s..s + prefix],
                        );
                    }
                }
                // The bridge keys that vibrate: fused free update + numerator accumulation.
                if bridge_on {
                    let mut num_acc = simd.splat_f32s(0.0);
                    for &k in bridge {
                        if !keys[k].live {
                            continue;
                        }
                        let s = coeff.spans[k].start;
                        let e = s + coeff.symp_len[k];
                        kernel::bridge_free_simd(
                            simd,
                            &a_eff[s..e],
                            &b_eff[s..e],
                            &alpha[s..e],
                            &u[s..e],
                            &p[s..e],
                            &mut delta[s..e],
                            &mut num_acc,
                        );
                    }
                    num += f64::from(simd.reduce_sum_f32s(num_acc));
                }
                let vb = if bridge_on {
                    let raw = y0 / (1.0 + y0 * den) * num;
                    if raw.is_finite() { raw } else { 0.0 }
                } else {
                    0.0
                };
                let vb32 = if (vb as f32).is_finite() {
                    vb as f32
                } else {
                    0.0
                };
                let mut force = 0.0f32;
                for &k in serial {
                    let s = coeff.spans[k].start;
                    let len = active_len[k];
                    let e = s + len;
                    let prefix = coeff.symp_len[k].min(len);
                    if bridge_on && vb != 0.0 && w[k] < 1.0 && coeff.has_symp[k] {
                        kernel::bridge_apply_simd(
                            simd,
                            &c_alpha[s..s + prefix],
                            vb32,
                            &mut delta[s..s + prefix],
                        );
                        keys[k].live = true;
                    }
                    force += kernel::advance_uncoupled_simd(
                        simd,
                        &coeff.two_theta[s..e],
                        &coeff.gamma[s..e],
                        &delta[s..e],
                        &mut u[s..e],
                        &mut p[s..e],
                    );
                }
                if bridge_on {
                    let mut f_acc = simd.splat_f32s(0.0);
                    for &k in bridge {
                        let was_live = keys[k].live;
                        if !was_live && vb == 0.0 {
                            continue;
                        }
                        let s = coeff.spans[k].start;
                        let prefix = coeff.symp_len[k];
                        let e = s + prefix;
                        if was_live {
                            kernel::bridge_advance_simd(
                                simd,
                                &coeff.two_theta[s..e],
                                &coeff.gamma[s..e],
                                &c_alpha[s..e],
                                &delta[s..e],
                                &mut u[s..e],
                                &mut p[s..e],
                                vb32,
                                &mut f_acc,
                            );
                        } else {
                            keys[k].live = true;
                            kernel::bridge_wake_advance_simd(
                                simd,
                                &coeff.two_theta[s..e],
                                &coeff.gamma[s..e],
                                &c_alpha[s..e],
                                &mut u[s..e],
                                &mut p[s..e],
                                vb32,
                                &mut f_acc,
                            );
                        }
                        if phantom_step && ph.slope_w4_start[k] != usize::MAX {
                            let wb = ph.slope_w4_start[k];
                            let (s0, s1) = kernel::phantom_slope_2_simd(
                                simd,
                                &u[s..e],
                                &ph.slope_w4[0][wb..wb + prefix],
                                &ph.slope_w4[1][wb..wb + prefix],
                            );
                            phantom_slots[k][t][0] = s0;
                            phantom_slots[k][t][1] = s1;
                        }
                    }
                    force += simd.reduce_sum_f32s(f_acc);
                }
                f_transverse[t] = force;
                // The hammers' motion.
                for &k in serial {
                    let ks = &mut keys[k];
                    if ks.hammer.in_contact {
                        let dv = -h * ks.hammer.force / coeff.hammer_mass[k];
                        ks.hammer.pos += h * (ks.hammer.vel + dv / 2.0);
                        ks.hammer.vel += dv;
                        ks.hammer.count += 1;
                        if (ks.hammer.force == 0.0
                            && ks.hammer.vel < 0.0
                            && ks.hammer.pos < RELEASE_POS)
                            || ks.hammer.count >= coeff.max_contact_samples
                        {
                            ks.hammer.in_contact = false;
                            ks.hammer.force = 0.0;
                        }
                    }
                }
                // T-060: serial phantom keys (in hammer contact or multi-string fallback).
                if serial_phantoms {
                    let mut f_phantom = 0.0f64;
                    for &kb in &ph.active_keys {
                        let k = usize::from(kb);
                        if !in_serial[k] && ph.slope_w4_start[k] != usize::MAX {
                            continue;
                        }
                        if !keys[k].live && !phantom_live[k] {
                            continue;
                        }
                        let n_m = usize::from(ph.n_modes[k]);
                        let (e_k, o_k) = if keys[k].live {
                            phantom_slope(ph, k, u, 0)
                        } else {
                            (0.0, 0.0)
                        };
                        phantom_dc[k] += ph.alpha_dc * (e_k - phantom_dc[k]);
                        let e_ac = e_k - phantom_dc[k];
                        for r in 0..n_m {
                            let drive = if ph.parity[k][r] == 0 { e_ac } else { o_k };
                            let dw = ph.a[k][r] * phantom_p[k][r]
                                + ph.b[k][r] * phantom_u[k][r]
                                + ph.drive[k][r] * drive;
                            let wv = phantom_p[k][r] + dw;
                            let du = ph.theta[k][r] * wv;
                            f_phantom += ph.gain[k][r] * (phantom_u[k][r] + du);
                            phantom_p[k][r] += 2.0 * dw;
                            phantom_u[k][r] += 2.0 * du;
                        }
                        if keys[k].live {
                            phantom_live[k] = true;
                        }
                    }
                    f_long[t] += f_phantom;
                }
            }
        }
        // Block-outer bass phantom ranges: advance in registers and accumulate the four slope slots.
        for b in phantom_blocks {
            let (s, e) = (b.start, b.start + b.len);
            let rel = b.start - coeff.spans[b.k].start;
            let wb = ph.slope_w4_start[b.k] + rel;
            let we = wb + b.len;
            let (a, bb) = match b.decay {
                RunDecay::Free => (&coeff.a_free[s..e], &coeff.b_free[s..e]),
                RunDecay::Damped => (&coeff.a_damped[s..e], &coeff.b_damped[s..e]),
                RunDecay::Blended => (&a_blend[s..e], &b_blend[s..e]),
            };
            kernel::uncoupled_block_phantom_simd(
                simd,
                a,
                bb,
                &coeff.two_theta[s..e],
                &coeff.gamma[s..e],
                [
                    &ph.slope_w4[0][wb..we],
                    &ph.slope_w4[1][wb..we],
                    &ph.slope_w4[2][wb..we],
                    &ph.slope_w4[3][wb..we],
                ],
                &mut u[s..e],
                &mut p[s..e],
                f_transverse,
                &mut phantom_slots[b.k][..n],
            );
        }
        // Step the scalar f64 longitudinal resonators for all non-serial fast phantom keys.
        if phantom_step {
            for &kb in &ph.active_keys {
                let k = usize::from(kb);
                if in_serial[k] || ph.slope_w4_start[k] == usize::MAX {
                    continue;
                }
                if !keys[k].live && !phantom_live[k] {
                    continue;
                }
                let n_m = usize::from(ph.n_modes[k]);
                let live = keys[k].live;
                let slots = &phantom_slots[k][..n];
                for t in 0..n {
                    let (e_k, o_k) = if live {
                        let [s0, s1, s2, s3] = slots[t];
                        let (s0, s1, s2, s3) =
                            (f64::from(s0), f64::from(s1), f64::from(s2), f64::from(s3));
                        (
                            s0 * s0 + s1 * s1 + s2 * s2 + s3 * s3,
                            2.0 * (s0 * s1 + s2 * s3),
                        )
                    } else {
                        (0.0, 0.0)
                    };
                    phantom_dc[k] += ph.alpha_dc * (e_k - phantom_dc[k]);
                    let e_ac = e_k - phantom_dc[k];
                    let mut f_phantom = 0.0f64;
                    for r in 0..n_m {
                        let drive = if ph.parity[k][r] == 0 { e_ac } else { o_k };
                        let dw = ph.a[k][r] * phantom_p[k][r]
                            + ph.b[k][r] * phantom_u[k][r]
                            + ph.drive[k][r] * drive;
                        let wv = phantom_p[k][r] + dw;
                        let du = ph.theta[k][r] * wv;
                        f_phantom += ph.gain[k][r] * (phantom_u[k][r] + du);
                        phantom_p[k][r] += 2.0 * dw;
                        phantom_u[k][r] += 2.0 * du;
                    }
                    f_long[t] += f_phantom;
                }
                if live {
                    phantom_live[k] = true;
                }
            }
        }
        // The independent ranges, when no worker runs them: the block-outer kernel.
        for b in blocks {
            let (s, e) = (b.start, b.start + b.len);
            let (a, bb) = match b.decay {
                RunDecay::Free => (&coeff.a_free[s..e], &coeff.b_free[s..e]),
                RunDecay::Damped => (&coeff.a_damped[s..e], &coeff.b_damped[s..e]),
                RunDecay::Blended => (&a_blend[s..e], &b_blend[s..e]),
            };
            kernel::uncoupled_block_simd(
                simd,
                a,
                bb,
                &coeff.two_theta[s..e],
                &coeff.gamma[s..e],
                &mut u[s..e],
                &mut p[s..e],
                f_transverse,
            );
        }
    }
}
