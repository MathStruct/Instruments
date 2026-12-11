//! Banks of complex one-pole resonators in delta form, and the SIMD kernel that runs them
//! (Piano 13, T-011 *Decision*).
//!
//! Per mode, per sample: the output adds $\operatorname{Re}(G_c z)$ to channel $c$, then
//! $z \leftarrow z + c\,z$ with $c = p - 1 = e^{(-\sigma + 2\pi i f)/f_s} - 1$ (the *delta form*:
//! $c$ is small, so `f32` holds it with full relative precision and the decay stays exact).
//! The output of a sample is taken *before* the update, so an excitation applied at a sample is
//! heard at that sample, as in the Julia reference (`ReferencePiano.advance!`).
//!
//! Layout: structure of arrays over all keys. Rest spans are padded to [`PAD`] with silent
//! modes. Uncoupled spans in the sympathetic prefix may end in a scalar tail. The kernel
//! is pulp's runtime-dispatched SIMD (AVX-512 / AVX2+FMA / NEON / scalar) with [`K`] vectors in
//! flight; the loop over samples runs inside the loop over vector groups, so a group's states
//! stay in registers for the block, and the outputs are accumulated per sample as vectors and
//! summed horizontally once per block.
//!
//! Keys in hammer contact (T-042) run the *attack* kernel, [`process_attack`]: each mode also
//! carries its pending state $u$, advanced with the same coefficient, and after each sample's
//! update takes the key's share $r$ of it, $z \mathrel{+}= r\,u$, $u \mathrel{-}= r\,u$
//! ([`super::contact`]). [`process_attack_scalar`] is its test oracle.

/// Longest block the kernel accepts; longer renders are split by the engine.
pub const MAX_BLOCK: usize = 64;
/// A key's modes are padded to a multiple of this (one AVX-512 `f32` vector, a multiple of every
/// narrower width), so spans split into whole vectors on every target.
pub const PAD: usize = 16;
/// Vectors in flight per group (T-011: K = 4 fills the FMA pipelines).
pub const K: usize = 4;
/// Vectors in flight per group of the attack kernel (two states per mode: half of [`K`]).
pub const KA: usize = 2;

/// The delta-form coefficient $c = e^{(-\sigma + 2\pi i f)/f_s} - 1$ as `(re, im)`, computed
/// without cancellation (the same expression as the Julia reference's `coeff`).
pub fn delta_coeff(sigma: f64, freq: f64, fs: f64) -> (f64, f64) {
    let w = 2.0 * core::f64::consts::PI * freq / fs;
    let e1 = (-sigma / fs).exp_m1();
    let s = (w / 2.0).sin();
    (e1 * w.cos() - 2.0 * s * s, (1.0 + e1) * w.sin())
}

/// A contiguous run of modes (one key) in a [`Bank`], with the coefficient set it uses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Span {
    /// First mode.
    pub start: usize,
    /// Number of modes including any padding.
    pub len: usize,
    /// Which coefficients the span uses.
    pub decay: Decay,
}

impl Span {
    #[inline]
    pub fn range(self) -> core::ops::Range<usize> {
        self.start..self.start + self.len
    }
}

impl From<core::ops::Range<usize>> for Span {
    fn from(range: core::ops::Range<usize>) -> Self {
        Self {
            start: range.start,
            len: range.len(),
            decay: Decay::Free,
        }
    }
}

/// The coefficients a [`Span`] advances with (T-010 D5).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Decay {
    /// The free decay, [`Bank::cr`], [`Bank::ci`].
    #[default]
    Free,
    /// The damped decay, [`Bank::dr`], [`Bank::di`].
    Damped,
    /// A blend of the two for a partly damped key, [`ModeState::br`], [`ModeState::bi`].
    Blended,
}

impl Decay {
    /// The real and imaginary coefficients of `range`.
    #[inline(always)]
    fn of<'a>(
        self,
        bank: &'a Bank,
        br: &'a [f32],
        bi: &'a [f32],
        range: core::ops::Range<usize>,
        offset: usize,
    ) -> (&'a [f32], &'a [f32]) {
        match self {
            Self::Free => (
                &bank.cr[range.start + offset..range.end + offset],
                &bank.ci[range.start + offset..range.end + offset],
            ),
            Self::Damped => (
                &bank.dr[range.start + offset..range.end + offset],
                &bank.di[range.start + offset..range.end + offset],
            ),
            Self::Blended => (&br[range.clone()], &bi[range]),
        }
    }
}

/// All modes of the engine in structure-of-arrays form. Gains are stored as
/// `(re, -im)` so that the output is two FMAs per channel.
#[derive(Debug, Clone, Default)]
pub struct Bank {
    /// Free decay coefficient $c$, real and imaginary part.
    pub cr: Vec<f32>,
    /// See `cr`.
    pub ci: Vec<f32>,
    /// Damped coefficient.
    pub dr: Vec<f32>,
    /// See `dr`.
    pub di: Vec<f32>,
    /// Left output gain, real part.
    pub g0r: Vec<f32>,
    /// Left output gain, negated imaginary part.
    pub g0n: Vec<f32>,
    /// Right output gain, real part.
    pub g1r: Vec<f32>,
    /// Right output gain, negated imaginary part.
    pub g1n: Vec<f32>,
}

impl Bank {
    /// A bank of `len` silent modes.
    pub fn zeros(len: usize) -> Self {
        let z = || vec![0.0; len];
        Self {
            cr: z(),
            ci: z(),
            dr: z(),
            di: z(),
            g0r: z(),
            g0n: z(),
            g1r: z(),
            g1n: z(),
        }
    }

    /// Number of modes including padding.
    #[inline]
    pub fn len(&self) -> usize {
        self.cr.len()
    }

    /// Whether the bank has no modes.
    pub fn is_empty(&self) -> bool {
        self.cr.is_empty()
    }
}

/// The ringing and pending hammer-contact states, in bank order.
#[derive(Debug, Clone, Default)]
pub struct ModeState {
    /// Bank index of local mode zero (per-key parallel scratch).
    pub bank_offset: usize,
    /// State, real part.
    pub zr: Vec<f32>,
    /// State, imaginary part.
    pub zi: Vec<f32>,
    /// Pending state (hammer contact), real part; zero outside a contact.
    pub ur: Vec<f32>,
    /// Pending state, imaginary part.
    pub ui: Vec<f32>,
    /// Blended coefficient of the spans that use [`Decay::Blended`], real part; written by the
    /// engine for the block (T-010 D5).
    pub br: Vec<f32>,
    /// See `br`.
    pub bi: Vec<f32>,
    /// Per-chunk coefficient real part for the coupled prefix.
    pub sc_r: Vec<f32>,
    /// Per-chunk coefficient imaginary part for the coupled prefix.
    pub sc_i: Vec<f32>,
    /// Per-mode coupling weights for the coupled prefix.
    pub s_alpha: Vec<f32>,
    /// Per-mode squared coupling terms for the coupled prefix.
    pub s_h_alpha2: Vec<f32>,
}

impl ModeState {
    /// A state bank with all its modes at rest.
    pub fn zeros(len: usize) -> Self {
        let z = || vec![0.0; len];
        Self {
            zr: z(),
            zi: z(),
            ur: z(),
            ui: z(),
            br: z(),
            bi: z(),
            ..Self::default()
        }
    }

    /// Allocates a state bank with extra coefficient and coupling storage for a prefix.
    pub fn with_sympathetic_prefix(len: usize, symp_total: usize) -> Self {
        Self {
            sc_r: vec![0.0; symp_total],
            sc_i: vec![0.0; symp_total],
            s_alpha: vec![0.0; symp_total],
            s_h_alpha2: vec![0.0; symp_total],
            ..Self::zeros(len)
        }
    }

    /// Writes the blend $c = (1 - w)\,c_\text{free} + w\,c_\text{damped}$ of `span` for
    /// [`Decay::Blended`]. Never allocates.
    #[inline]
    pub fn blend(&mut self, bank: &Bank, span: Span, w: f32) {
        let r = span.range();
        for (((b, &c), &d), (bi, (&ci, &di))) in self.br[r.clone()]
            .iter_mut()
            .zip(&bank.cr[r.clone()])
            .zip(&bank.dr[r.clone()])
            .zip(
                self.bi[r.clone()]
                    .iter_mut()
                    .zip(bank.ci[r.clone()].iter().zip(&bank.di[r])),
            )
        {
            // exact at both ends: `w = 0` gives `c`, `w = 1` gives `d`
            *b = (1.0 - w) * c + w * d;
            *bi = (1.0 - w) * ci + w * di;
        }
    }

    /// Silences a span: its states and pending states to zero.
    #[inline]
    pub fn clear(&mut self, span: Span) {
        let r = span.range();
        self.zr[r.clone()].fill(0.0);
        self.zi[r].fill(0.0);
        self.clear_pending(span);
    }

    /// Sets a span's pending states to zero.
    #[inline]
    pub fn clear_pending(&mut self, span: Span) {
        let r = span.range();
        self.ur[r.clone()].fill(0.0);
        self.ui[r].fill(0.0);
    }
}

/// Advances every span by `out0.len()` samples (≤ [`MAX_BLOCK`]), **adding** the output to
/// `out0` (left) and `out1` (right). Never allocates.
#[inline]
pub fn process(
    arch: pulp::Arch,
    bank: &Bank,
    state: &mut ModeState,
    spans: &[Span],
    out0: &mut [f32],
    out1: &mut [f32],
) {
    assert!(out0.len() <= MAX_BLOCK && out0.len() == out1.len());
    if out0.is_empty() || spans.is_empty() {
        return;
    }
    arch.dispatch(Kernel {
        bank,
        state,
        spans,
        out0,
        out1,
    });
}

/// The scalar reference of [`process`]: one mode after another, one sample after another.
pub fn process_scalar(
    bank: &Bank,
    state: &mut ModeState,
    spans: &[Span],
    out0: &mut [f32],
    out1: &mut [f32],
) {
    for sp in spans {
        for i in sp.start..sp.start + sp.len {
            let (cr, ci) = match sp.decay {
                Decay::Free => (
                    bank.cr[i + state.bank_offset],
                    bank.ci[i + state.bank_offset],
                ),
                Decay::Damped => (
                    bank.dr[i + state.bank_offset],
                    bank.di[i + state.bank_offset],
                ),
                Decay::Blended => (state.br[i], state.bi[i]),
            };
            let (mut r, mut im) = (state.zr[i], state.zi[i]);
            for (o0, o1) in out0.iter_mut().zip(out1.iter_mut()) {
                *o0 += bank.g0r[i + state.bank_offset] * r + bank.g0n[i + state.bank_offset] * im;
                *o1 += bank.g1r[i + state.bank_offset] * r + bank.g1n[i + state.bank_offset] * im;
                let nr = r + (cr * r - ci * im);
                let ni = im + (cr * im + ci * r);
                r = nr;
                im = ni;
            }
            state.zr[i] = r;
            state.zi[i] = im;
        }
    }
}

/// Advances one span in hammer contact by `out0.len()` samples (≤ [`MAX_BLOCK`]), **adding**
/// its output to `out0` and `out1`; `shares[t]` is the key's share $r$ after sample `t`
/// (`shares.len() == out0.len()`). Never allocates.
#[inline]
pub fn process_attack(
    arch: pulp::Arch,
    bank: &Bank,
    state: &mut ModeState,
    span: Span,
    shares: &[f32],
    out0: &mut [f32],
    out1: &mut [f32],
) {
    assert!(out0.len() <= MAX_BLOCK && out0.len() == out1.len() && shares.len() == out0.len());
    if out0.is_empty() {
        return;
    }
    arch.dispatch(AttackKernel {
        bank,
        state,
        span,
        shares,
        out0,
        out1,
    });
}

/// The scalar reference of [`process_attack`], in the order of the Julia reference's `advance!`.
pub fn process_attack_scalar(
    bank: &Bank,
    state: &mut ModeState,
    span: Span,
    shares: &[f32],
    out0: &mut [f32],
    out1: &mut [f32],
) {
    for i in span.start..span.start + span.len {
        let (cr, ci) = match span.decay {
            Decay::Free => (
                bank.cr[i + state.bank_offset],
                bank.ci[i + state.bank_offset],
            ),
            Decay::Damped => (
                bank.dr[i + state.bank_offset],
                bank.di[i + state.bank_offset],
            ),
            Decay::Blended => (state.br[i], state.bi[i]),
        };
        let (mut r, mut im) = (state.zr[i], state.zi[i]);
        let (mut ur, mut ui) = (state.ur[i], state.ui[i]);
        for ((o0, o1), &q) in out0.iter_mut().zip(out1.iter_mut()).zip(shares) {
            *o0 += bank.g0r[i + state.bank_offset] * r + bank.g0n[i + state.bank_offset] * im;
            *o1 += bank.g1r[i + state.bank_offset] * r + bank.g1n[i + state.bank_offset] * im;
            let nr = r + (cr * r - ci * im);
            let ni = im + (cr * im + ci * r);
            let vr = ur + (cr * ur - ci * ui);
            let vi = ui + (cr * ui + ci * ur);
            r = nr + q * vr;
            im = ni + q * vi;
            ur = vr - q * vr;
            ui = vi - q * vi;
        }
        state.zr[i] = r;
        state.zi[i] = im;
        state.ur[i] = ur;
        state.ui[i] = ui;
    }
}

struct Kernel<'a> {
    bank: &'a Bank,
    state: &'a mut ModeState,
    spans: &'a [Span],
    out0: &'a mut [f32],
    out1: &'a mut [f32],
}

/// The coefficients and gains of `N` vectors, read once per block.
struct Coeffs<S: pulp::Simd, const N: usize> {
    cr: [S::f32s; N],
    ci: [S::f32s; N],
    nci: [S::f32s; N],
    g0r: [S::f32s; N],
    g0n: [S::f32s; N],
    g1r: [S::f32s; N],
    g1n: [S::f32s; N],
}

/// One block for `N` vectors held in registers. A generic `#[inline(always)]` fn, not a closure:
/// it must inline into pulp's `#[target_feature]` context, or every SIMD op becomes a call
/// (25× slower in T-011).
#[inline(always)]
fn step<S: pulp::Simd, const N: usize>(
    s: S,
    r: &mut [S::f32s; N],
    im: &mut [S::f32s; N],
    c: &Coeffs<S, N>,
    acc0: &mut [S::f32s],
    acc1: &mut [S::f32s],
) {
    for (a0, a1) in acc0.iter_mut().zip(acc1.iter_mut()) {
        let (mut o0, mut o1) = (*a0, *a1);
        for j in 0..N {
            o0 = s.mul_add_e_f32s(c.g0r[j], r[j], o0);
            o0 = s.mul_add_e_f32s(c.g0n[j], im[j], o0);
            o1 = s.mul_add_e_f32s(c.g1r[j], r[j], o1);
            o1 = s.mul_add_e_f32s(c.g1n[j], im[j], o1);
            // r + cr r - ci im,  im + cr im + ci r
            let t = s.mul_add_e_f32s(c.nci[j], im[j], r[j]);
            let u = s.mul_add_e_f32s(c.ci[j], r[j], im[j]);
            let nr = s.mul_add_e_f32s(c.cr[j], r[j], t);
            let ni = s.mul_add_e_f32s(c.cr[j], im[j], u);
            r[j] = nr;
            im[j] = ni;
        }
        *a0 = o0;
        *a1 = o1;
    }
}

/// Runs the modes `i..i + N` (in vectors) of one span for the block.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn group<S: pulp::Simd, const N: usize>(
    s: S,
    zr: &mut [S::f32s],
    zi: &mut [S::f32s],
    cr: &[S::f32s],
    ci: &[S::f32s],
    g: [&[S::f32s]; 4],
    i: usize,
    acc0: &mut [S::f32s],
    acc1: &mut [S::f32s],
) {
    let mut r: [S::f32s; N] = core::array::from_fn(|j| zr[i + j]);
    let mut im: [S::f32s; N] = core::array::from_fn(|j| zi[i + j]);
    let c = Coeffs::<S, N> {
        cr: core::array::from_fn(|j| cr[i + j]),
        ci: core::array::from_fn(|j| ci[i + j]),
        nci: core::array::from_fn(|j| s.neg_f32s(ci[i + j])),
        g0r: core::array::from_fn(|j| g[0][i + j]),
        g0n: core::array::from_fn(|j| g[1][i + j]),
        g1r: core::array::from_fn(|j| g[2][i + j]),
        g1n: core::array::from_fn(|j| g[3][i + j]),
    };
    step::<S, N>(s, &mut r, &mut im, &c, acc0, acc1);
    zr[i..i + N].copy_from_slice(&r);
    zi[i..i + N].copy_from_slice(&im);
}

impl pulp::WithSimd for Kernel<'_> {
    type Output = ();

    #[inline(always)]
    fn with_simd<S: pulp::Simd>(self, s: S) {
        let n = self.out0.len();
        let b = self.bank;
        let zero = s.splat_f32s(0.0);
        let mut acc0 = [zero; MAX_BLOCK];
        let mut acc1 = [zero; MAX_BLOCK];
        let (acc0, acc1) = (&mut acc0[..n], &mut acc1[..n]);
        for sp in self.spans {
            let range = sp.range();
            let (_, tail) = S::as_simd_f32s(&self.state.zr[range.clone()]);
            if !tail.is_empty() {
                let tail = Span {
                    start: range.end - tail.len(),
                    len: tail.len(),
                    decay: sp.decay,
                };
                process_scalar(b, self.state, &[tail], self.out0, self.out1);
            }
            let (cr, ci) = sp.decay.of(
                b,
                &self.state.br,
                &self.state.bi,
                range.clone(),
                self.state.bank_offset,
            );
            let (zr, _) = S::as_mut_simd_f32s(&mut self.state.zr[range.clone()]);
            let (zi, _) = S::as_mut_simd_f32s(&mut self.state.zi[range.clone()]);
            let (cr, _) = S::as_simd_f32s(cr);
            let (ci, _) = S::as_simd_f32s(ci);
            let range = range.start + self.state.bank_offset..range.end + self.state.bank_offset;
            let g = [
                S::as_simd_f32s(&b.g0r[range.clone()]).0,
                S::as_simd_f32s(&b.g0n[range.clone()]).0,
                S::as_simd_f32s(&b.g1r[range.clone()]).0,
                S::as_simd_f32s(&b.g1n[range]).0,
            ];
            let len = zr.len();
            let mut i = 0;
            while i + K <= len {
                group::<S, K>(s, zr, zi, cr, ci, g, i, acc0, acc1);
                i += K;
            }
            while i < len {
                group::<S, 1>(s, zr, zi, cr, ci, g, i, acc0, acc1);
                i += 1;
            }
        }
        for (o, a) in self.out0.iter_mut().zip(acc0.iter()) {
            *o += s.reduce_sum_f32s(*a);
        }
        for (o, a) in self.out1.iter_mut().zip(acc1.iter()) {
            *o += s.reduce_sum_f32s(*a);
        }
    }
}

struct AttackKernel<'a> {
    bank: &'a Bank,
    state: &'a mut ModeState,
    span: Span,
    shares: &'a [f32],
    out0: &'a mut [f32],
    out1: &'a mut [f32],
}

/// The attack kernel's block for `N` vectors: both states in registers, the share splatted
/// once per sample.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn attack_group<S: pulp::Simd, const N: usize>(
    s: S,
    st: [&mut [S::f32s]; 4],
    cr: &[S::f32s],
    ci: &[S::f32s],
    g: [&[S::f32s]; 4],
    shares: &[f32],
    i: usize,
    acc0: &mut [S::f32s],
    acc1: &mut [S::f32s],
) {
    let [zr, zi, ur, ui] = st;
    let mut r: [S::f32s; N] = core::array::from_fn(|j| zr[i + j]);
    let mut im: [S::f32s; N] = core::array::from_fn(|j| zi[i + j]);
    let mut pr: [S::f32s; N] = core::array::from_fn(|j| ur[i + j]);
    let mut pi: [S::f32s; N] = core::array::from_fn(|j| ui[i + j]);
    let c = Coeffs::<S, N> {
        cr: core::array::from_fn(|j| cr[i + j]),
        ci: core::array::from_fn(|j| ci[i + j]),
        nci: core::array::from_fn(|j| s.neg_f32s(ci[i + j])),
        g0r: core::array::from_fn(|j| g[0][i + j]),
        g0n: core::array::from_fn(|j| g[1][i + j]),
        g1r: core::array::from_fn(|j| g[2][i + j]),
        g1n: core::array::from_fn(|j| g[3][i + j]),
    };
    for ((a0, a1), &share) in acc0.iter_mut().zip(acc1.iter_mut()).zip(shares) {
        let q = s.splat_f32s(share);
        let nq = s.splat_f32s(-share);
        let (mut o0, mut o1) = (*a0, *a1);
        for j in 0..N {
            o0 = s.mul_add_e_f32s(c.g0r[j], r[j], o0);
            o0 = s.mul_add_e_f32s(c.g0n[j], im[j], o0);
            o1 = s.mul_add_e_f32s(c.g1r[j], r[j], o1);
            o1 = s.mul_add_e_f32s(c.g1n[j], im[j], o1);
            let t = s.mul_add_e_f32s(c.nci[j], im[j], r[j]);
            let u = s.mul_add_e_f32s(c.ci[j], r[j], im[j]);
            let nr = s.mul_add_e_f32s(c.cr[j], r[j], t);
            let ni = s.mul_add_e_f32s(c.cr[j], im[j], u);
            let t = s.mul_add_e_f32s(c.nci[j], pi[j], pr[j]);
            let u = s.mul_add_e_f32s(c.ci[j], pr[j], pi[j]);
            let vr = s.mul_add_e_f32s(c.cr[j], pr[j], t);
            let vi = s.mul_add_e_f32s(c.cr[j], pi[j], u);
            r[j] = s.mul_add_e_f32s(q, vr, nr);
            im[j] = s.mul_add_e_f32s(q, vi, ni);
            pr[j] = s.mul_add_e_f32s(nq, vr, vr);
            pi[j] = s.mul_add_e_f32s(nq, vi, vi);
        }
        *a0 = o0;
        *a1 = o1;
    }
    zr[i..i + N].copy_from_slice(&r);
    zi[i..i + N].copy_from_slice(&im);
    ur[i..i + N].copy_from_slice(&pr);
    ui[i..i + N].copy_from_slice(&pi);
}

impl pulp::WithSimd for AttackKernel<'_> {
    type Output = ();

    #[inline(always)]
    fn with_simd<S: pulp::Simd>(self, s: S) {
        let n = self.out0.len();
        let b = self.bank;
        let sp = self.span;
        let zero = s.splat_f32s(0.0);
        let mut acc0 = [zero; MAX_BLOCK];
        let mut acc1 = [zero; MAX_BLOCK];
        let (acc0, acc1) = (&mut acc0[..n], &mut acc1[..n]);
        let range = sp.range();
        let (_, tail) = S::as_simd_f32s(&self.state.zr[range.clone()]);
        if !tail.is_empty() {
            let tail = Span {
                start: range.end - tail.len(),
                len: tail.len(),
                decay: sp.decay,
            };
            process_attack_scalar(b, self.state, tail, self.shares, self.out0, self.out1);
        }
        let (cr, ci) = sp.decay.of(
            b,
            &self.state.br,
            &self.state.bi,
            range.clone(),
            self.state.bank_offset,
        );
        let (zr, _) = S::as_mut_simd_f32s(&mut self.state.zr[range.clone()]);
        let (zi, _) = S::as_mut_simd_f32s(&mut self.state.zi[range.clone()]);
        let (ur, _) = S::as_mut_simd_f32s(&mut self.state.ur[range.clone()]);
        let (ui, _) = S::as_mut_simd_f32s(&mut self.state.ui[range.clone()]);
        let (cr, _) = S::as_simd_f32s(cr);
        let (ci, _) = S::as_simd_f32s(ci);
        let range = range.start + self.state.bank_offset..range.end + self.state.bank_offset;
        let g = [
            S::as_simd_f32s(&b.g0r[range.clone()]).0,
            S::as_simd_f32s(&b.g0n[range.clone()]).0,
            S::as_simd_f32s(&b.g1r[range.clone()]).0,
            S::as_simd_f32s(&b.g1n[range]).0,
        ];
        let len = zr.len();
        let mut i = 0;
        while i + KA <= len {
            let st = [&mut *zr, &mut *zi, &mut *ur, &mut *ui];
            attack_group::<S, KA>(s, st, cr, ci, g, self.shares, i, acc0, acc1);
            i += KA;
        }
        while i < len {
            let st = [&mut *zr, &mut *zi, &mut *ur, &mut *ui];
            attack_group::<S, 1>(s, st, cr, ci, g, self.shares, i, acc0, acc1);
            i += 1;
        }
        for (o, a) in self.out0.iter_mut().zip(acc0.iter()) {
            *o += s.reduce_sum_f32s(*a);
        }
        for (o, a) in self.out1.iter_mut().zip(acc1.iter()) {
            *o += s.reduce_sum_f32s(*a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small deterministic generator (no dependency).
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

    fn random_bank(spans: &[(usize, usize)], seed: u64) -> (Bank, ModeState) {
        let len = spans.iter().map(|&(s, l)| s + l).max().unwrap_or(0);
        let mut b = Bank::zeros(len);
        let mut state = ModeState::zeros(len);
        let mut rng = Lcg(seed);
        for &(start, l) in spans {
            // the last few modes of each span stay padding (silent)
            for i in start..start + l - 3 {
                let (cr, ci) = delta_coeff(
                    1.0 + 20.0 * rng.next(),
                    20.0 + 8000.0 * rng.next(),
                    48_000.0,
                );
                let (dr, di) = delta_coeff(
                    30.0 + 20.0 * rng.next(),
                    20.0 + 8000.0 * rng.next(),
                    48_000.0,
                );
                b.cr[i] = cr as f32;
                b.ci[i] = ci as f32;
                b.dr[i] = dr as f32;
                b.di[i] = di as f32;
                state.zr[i] = (rng.next() - 0.5) as f32;
                state.zi[i] = (rng.next() - 0.5) as f32;
                b.g0r[i] = (rng.next() - 0.5) as f32;
                b.g0n[i] = (rng.next() - 0.5) as f32;
                b.g1r[i] = (rng.next() - 0.5) as f32;
                b.g1n[i] = (rng.next() - 0.5) as f32;
            }
        }
        (b, state)
    }

    /// Free, damped and blended in turn.
    fn three(j: usize) -> Decay {
        [Decay::Free, Decay::Damped, Decay::Blended][j % 3]
    }

    #[test]
    fn blend_is_exact_at_its_ends_and_linear_between() {
        let layout = [(0, 16), (16, 48)];
        let (a, mut state) = random_bank(&layout, 3);
        let span = Span {
            start: 16,
            len: 48,
            decay: Decay::Blended,
        };
        for (w, expect) in [(0.0, (&a.cr, &a.ci)), (1.0, (&a.dr, &a.di))] {
            state.blend(&a, span, w);
            assert_eq!(state.br[16..64], expect.0[16..64]);
            assert_eq!(state.bi[16..64], expect.1[16..64]);
        }
        state.blend(&a, span, 0.25);
        for i in 16..64 {
            assert_eq!(state.br[i], 0.75 * a.cr[i] + 0.25 * a.dr[i]);
            assert_eq!(state.bi[i], 0.75 * a.ci[i] + 0.25 * a.di[i]);
        }
        // other spans untouched
        assert!(state.br[..16].iter().all(|&b| b == 0.0));
    }

    #[test]
    fn simd_kernel_matches_the_scalar_reference() {
        // spans of 1, 3, 5 and 6 vectors of 16: whole groups of K and remainders
        let layout = [(0, 16), (16, 48), (64, 80), (144, 96)];
        let spans: Vec<Span> = layout
            .iter()
            .enumerate()
            .map(|(j, &(start, len))| Span {
                start,
                len,
                decay: three(j),
            })
            .collect();
        let (a, mut state) = random_bank(&layout, 7);
        for sp in &spans {
            state.blend(&a, *sp, 0.3);
        }
        let mut reference = state.clone();
        let arch = pulp::Arch::new();
        for n in [1, 17, 64, 5] {
            let (mut l0, mut r0) = (vec![0.1; n], vec![-0.2; n]);
            let (mut l1, mut r1) = (l0.clone(), r0.clone());
            process(arch, &a, &mut state, &spans, &mut l0, &mut r0);
            process_scalar(&a, &mut reference, &spans, &mut l1, &mut r1);
            for (x, y) in l0.iter().chain(&r0).zip(l1.iter().chain(&r1)) {
                assert!((x - y).abs() <= 2e-5, "output {x} vs {y} (n = {n})");
            }
        }
        for (x, y) in state
            .zr
            .iter()
            .chain(&state.zi)
            .zip(reference.zr.iter().chain(&reference.zi))
        {
            assert!((x - y).abs() <= 1e-6, "state {x} vs {y}");
        }
        // padding modes stayed silent
        for sp in &layout {
            assert_eq!(state.zr[sp.0 + sp.1 - 1], 0.0);
        }
    }

    #[test]
    fn attack_kernel_matches_the_scalar_reference() {
        // spans of 1, 3 and 5 vectors of 16 (whole groups of KA and a remainder), free and
        // damped, with pending states and the shares of a contact that ends inside the block
        let layout = [(0, 16), (16, 48), (64, 80)];
        let (a, mut state) = random_bank(&layout, 11);
        let mut rng = Lcg(5);
        for i in 0..a.len() {
            if a.cr[i] != 0.0 {
                state.ur[i] = (rng.next() - 0.5) as f32;
                state.ui[i] = (rng.next() - 0.5) as f32;
            }
        }
        for &(start, len) in &layout {
            state.blend(
                &a,
                Span {
                    start,
                    len,
                    decay: Decay::Blended,
                },
                0.7,
            );
        }
        let mut reference = state.clone();
        let arch = pulp::Arch::new();
        let mut first = 0;
        for (j, n) in [1, 17, 64, 5, 64].into_iter().enumerate() {
            let mut shares = [0.0; MAX_BLOCK];
            crate::contact::shares(first, 120.0, &mut shares[..n]);
            first += n as u32;
            for (s, &(start, len)) in layout.iter().enumerate() {
                let span = Span {
                    start,
                    len,
                    decay: three(s + j),
                };
                let (mut l0, mut r0) = (vec![0.1; n], vec![-0.2; n]);
                let (mut l1, mut r1) = (l0.clone(), r0.clone());
                process_attack(arch, &a, &mut state, span, &shares[..n], &mut l0, &mut r0);
                process_attack_scalar(&a, &mut reference, span, &shares[..n], &mut l1, &mut r1);
                for (x, y) in l0.iter().chain(&r0).zip(l1.iter().chain(&r1)) {
                    assert!((x - y).abs() <= 2e-5, "output {x} vs {y} (n = {n})");
                }
            }
        }
        let states =
            |b: &ModeState| [b.zr.clone(), b.zi.clone(), b.ur.clone(), b.ui.clone()].concat();
        for (x, y) in states(&state).iter().zip(&states(&reference)) {
            assert!((x - y).abs() <= 1e-5, "state {x} vs {y}");
        }
        // the contact (120 samples) is over: nothing is pending
        assert!(state.ur.iter().chain(&state.ui).all(|&u| u == 0.0));
        for sp in &layout {
            assert_eq!(state.zr[sp.0 + sp.1 - 1], 0.0);
        }
    }

    /// Piano 13's precision rule: a 27.5 Hz partial with a 20 s T60 after 20 s keeps its
    /// frequency within 0.1 cent and its amplitude within 1 % at 44.1, 48 and 96 kHz.
    #[test]
    fn a0_keeps_frequency_and_decay_for_twenty_seconds() {
        let f = 27.5;
        let sigma = 3.0 * std::f64::consts::LN_10 / 20.0; // −60 dB in 20 s
        let arch = pulp::Arch::new();
        for fs in [44_100.0, 48_000.0, 96_000.0] {
            let mut b = Bank::zeros(PAD);
            let mut state = ModeState::zeros(PAD);
            let (cr, ci) = delta_coeff(sigma, f, fs);
            b.cr[0] = cr as f32;
            b.ci[0] = ci as f32;
            state.zr[0] = 1.0;
            let spans = [Span {
                start: 0,
                len: PAD,
                decay: Decay::Free,
            }];
            let n = (20.0 * fs) as usize;
            let (mut l, mut r) = ([0.0; MAX_BLOCK], [0.0; MAX_BLOCK]);
            let mut done = 0;
            while done < n {
                let m = (n - done).min(MAX_BLOCK);
                process(arch, &b, &mut state, &spans, &mut l[..m], &mut r[..m]);
                done += m;
            }
            let t = n as f64 / fs;
            let (zr, zi) = (f64::from(state.zr[0]), f64::from(state.zi[0]));
            let amp_err = (zr.hypot(zi) / (-sigma * t).exp() - 1.0).abs();
            let expected = 2.0 * std::f64::consts::PI * f * t;
            let mut dphi = zi.atan2(zr) - expected.rem_euclid(2.0 * std::f64::consts::PI);
            dphi = (dphi + std::f64::consts::PI).rem_euclid(2.0 * std::f64::consts::PI)
                - std::f64::consts::PI;
            let cents = 1200.0 * (1.0 + dphi / expected).log2();
            assert!(amp_err < 0.01, "fs {fs}: amplitude error {amp_err}");
            assert!(cents.abs() < 0.1, "fs {fs}: {cents} cent");
        }
    }
}
