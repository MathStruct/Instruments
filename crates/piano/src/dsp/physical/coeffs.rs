//! The physical coefficient set for one sample rate: the modal string bank in
//! structure-of-arrays form (free and damped, spans padded to [`PAD`] so the SIMD kernels need
//! no scalar tails), the hammer and una corda parameters, and the soundboard's coupled (scalar
//! `f64`) and feed-forward (SIMD `f32`) banks. Built off the audio thread.
//!
//! Modes tuned above the cutoff mute in place. Downward tuning can add a lane, which
//! changes the layout hash and uses the existing layout-swap path.

use super::super::attack::AttackBank;
use super::super::quality::QualityProfile;
use super::super::variant::Board;
use core::ops::Range;
use std::f64::consts::PI;
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::model_file::{KEYS, PhysicalStrings};

use super::super::coeffs::Settings;
use super::super::edits::{MAX_STRINGS, NoteEdits, NoteField, StringEdits, StringField};
use super::super::resonator::PAD;
use super::super::tuning::{KeyTargets, key_cents_from};
use super::model::{PhysicalMode, PhysicalModelData};

/// Most longitudinal (phantom) modes per key (T-060), as the format's
/// `phantom.max_modes` bound.
pub const MAX_PHANTOM_MODES: usize = crate::model_file::MAX_PHANTOM_MODES;

/// Everything rate-dependent the physical engine needs.
#[derive(Debug, Clone)]
pub struct PhysicalCoeffSet {
    pub(super) pulses: Option<super::hammer::PulseBank>,
    pub layout_hash: u64,
    pub real_mode_count: usize,
    pub quality: QualityProfile,
    pub engine_rate: f64,
    pub rate_factor: usize,
    pub oversample: usize,
    pub symp_rate_div: usize,
    pub replacement_noise: Option<Box<AttackBank>>,
    /// Built for offline rendering: installed at once, without the real-time crossfade (D7).
    pub offline: bool,
    /// Per key, the padded length of the leading sympathetic prefix (coupled: the first
    /// modes that join the bridge; uncoupled: exactly the eligible modes, laid out first).
    pub symp_len: [usize; KEYS],
    /// Whether the strings are uncoupled (T-092): each key's span is its sympathetic prefix
    /// (`symp_len`, padded) followed by the rest of its modes.
    pub uncoupled: bool,
    /// Per mode, the bridge coupling before the `√(1 + θ²)` compensation (`f64`).
    pub raw_gamma: Vec<f64>,
    /// Modes that join the uncoupled sympathetic bridge: the first string's first polarisation
    /// below the quality's partial and frequency limits, unmuted, with a positive coupling.
    pub symp_mode: Vec<bool>,
    /// Keys with at least one sympathetic mode.
    pub has_symp: [bool; KEYS],

    /// Each key's padded span in the bank.
    pub spans: Vec<Range<usize>>,
    /// Real (unpadded) modes per key.
    pub n_modes: Vec<usize>,
    /// Total bank length including padding.
    pub total: usize,
    /// Free coefficients `a` (per mode, `f32`).
    pub a_free: Vec<f32>,
    /// Free coefficients `b`.
    pub b_free: Vec<f32>,
    /// Free midpoint response to a unit force `c`.
    pub c_free: Vec<f32>,
    /// Free `c · γ` (bridge term of the advance).
    pub c_gamma_free: Vec<f32>,
    /// Damped coefficients, as `a_free` and friends.
    pub a_damped: Vec<f32>,
    /// Damped `b`.
    pub b_damped: Vec<f32>,
    /// Damped `c`.
    pub c_damped: Vec<f32>,
    /// Damped `c · γ`.
    pub c_gamma_damped: Vec<f32>,
    /// `2θ` of the advance (`f32`).
    pub two_theta: Vec<f32>,
    /// Bridge coupling `γ_b √(1 + θ²)` (`f32`; zero when muted).
    pub gamma: Vec<f32>,
    /// Per-mode contribution to the longitudinal drive (which can radiate even at zero bridge coupling).
    pub slope_weight: Vec<f32>,
    /// Per-mode weight of the partial culling's bound: the larger of `|γ|` and the slope
    /// weight, each relative to its key's largest, so both lie in `0..=1` and the bound stays
    /// in the strings' own units, comparable with the prune floor (review: physical cull
    /// bound). Zero on muted and pad lanes.
    pub cull_weight: Vec<f32>,
    /// The tuned `tan(π f / f_s)` (`f64`, zero when muted), for the half-pedal blend.
    pub theta: Vec<f64>,
    /// Effective intrinsic decay rate (settings applied, `f64`).
    pub sigma_int: Vec<f64>,
    /// Effective damped decay rate (settings applied, `f64`).
    pub sigma_damped: Vec<f64>,
    /// The strike shape `g` at una corda weights 1 (before the string weights; `f64`).
    pub base_g: Vec<f64>,
    /// The change of [`Self::base_g`] per shift of the strike position (as a part of the string).
    pub base_dg: Vec<f64>,
    /// The mode's string index (una corda weight's index).
    pub string_idx: Vec<u8>,
    /// How many strings' modes a resonator stands for: 1 for a separate string, `n` for the
    /// strings merged above `separate_string_partials` (review M9; the una corda weight of a
    /// merged resonator is the RMS of the merged strings' weights).
    pub merged_count: Vec<u8>,
    /// Modes muted by the tuning.
    pub muted: Vec<bool>,
    /// Per key, `Σ c γ²` of the free state (`f64`).
    pub gs_free: Vec<f64>,
    /// Per key, `Σ c γ²` of the damped state.
    pub gs_damped: Vec<f64>,
    /// Per key: strings, damper, hammer and voicing.
    pub n_strings: [u8; KEYS],
    pub has_damper: [bool; KEYS],
    pub hammer_mass: [f64; KEYS],
    pub felt_p: [f64; KEYS],
    pub felt_alpha: [f64; KEYS],
    pub uc_felt_scale: [f64; KEYS],
    /// The stiffness base `K` with brightness and contact applied (T-067 D4 a).
    pub felt_k: [f64; KEYS],
    /// The key's level edit (dB).
    pub level_db: [f64; KEYS],
    /// `10^(level_db/20)`.
    pub level_scale: [f64; KEYS],
    /// Samples after which a hammer contact ends whatever the force (`0.025 s`).
    pub max_contact_samples: u64,
    /// The longitudinal (phantom) resonators (T-060).
    pub phantom: PhantomCoeffs,
    /// The soundboard.
    pub board: BoardCoeffs,
}

/// The soundboard's coefficients: the low modes two-way coupled to the bridge (scalar `f64`,
/// advanced per sample) and the feed-forward rest (SIMD `f32`, advanced per block).
#[derive(Debug, Clone, Default)]
pub struct BoardCoeffs {
    /// The bridge admittance `Y_0 + Σ c μ² (1 + θ²)`.
    pub y: f64,
    /// Broadband direct bridge-to-mic gain per channel.
    pub direct_gain: [f64; 2],
    /// Coupled modes kept below `0.49 f_s`.
    pub nc: usize,
    pub theta: Vec<f64>,
    pub a: Vec<f64>,
    pub b: Vec<f64>,
    /// `c μ √(1 + θ²)` — the bridge force's drive of the mode.
    pub drive: Vec<f64>,
    /// `μ √(1 + θ²)` — the mode's force on the bridge.
    pub feedback: Vec<f64>,
    /// Radiation gains of the coupled modes, compensated by `√(1 + θ²)`.
    pub re1: Vec<f64>,
    pub im1: Vec<f64>,
    pub re2: Vec<f64>,
    pub im2: Vec<f64>,
    /// The feed-forward modes, padded to [`PAD`].
    pub ff: FfBank,
}

impl BoardCoeffs {
    /// The coupled modes' free velocity at the bridge.
    #[inline]
    pub(crate) fn free_velocity(&self, u: &[f64], p: &[f64]) -> f64 {
        let mut vfree = 0.0;
        for j in 0..self.nc {
            vfree += self.feedback[j] * (p[j] + (self.a[j] * p[j] + self.b[j] * u[j]));
        }
        vfree
    }
}

/// The feed-forward soundboard modes in `f32` structure-of-arrays form.
#[derive(Debug, Clone, Default)]
pub struct FfBank {
    /// Padded length.
    pub len: usize,
    /// Padded prefix driven by transverse bridge force alone.
    pub transverse_len: usize,
    pub a: Vec<f32>,
    pub b: Vec<f32>,
    pub theta: Vec<f32>,
    /// `c (1 + θ²)`, with the modal bridge gain μ folded in for formerly coupled modes.
    pub drive: Vec<f32>,
    pub re1: Vec<f32>,
    pub im1: Vec<f32>,
    pub re2: Vec<f32>,
    pub im2: Vec<f32>,
}

/// The longitudinal (phantom) resonators of the bass (T-060), `f64` per key as the Julia
/// reference's `PhantomBank`: the kept modes' trapezoidal coefficients, the DC blocker of the
/// even-parity drive, and the compact slope table into the key's span of the string bank (bank
/// index, 12-slot parity pair, weight `n · f₁ / f` of the tuned fundamental). Empty and inert
/// when the model has no `[phantom]`.
#[derive(Debug, Clone)]
pub struct PhantomCoeffs {
    /// Whether the model has `[phantom]`.
    pub has_phantom: bool,
    /// `1 − exp(−2π · dc_block_hz / f_s)`: the even drive's DC-block coefficient.
    pub alpha_dc: f64,
    /// Kept longitudinal modes (below `0.49 f_s`) per key.
    pub n_modes: [u8; KEYS],
    /// `θ = tan(π f / f_s)` of the kept longitudinal modes.
    pub theta: Box<[[f64; MAX_PHANTOM_MODES]; KEYS]>,
    /// Trapezoidal `a` of the kept longitudinal modes.
    pub a: Box<[[f64; MAX_PHANTOM_MODES]; KEYS]>,
    /// Trapezoidal `b`.
    pub b: Box<[[f64; MAX_PHANTOM_MODES]; KEYS]>,
    /// `c (1 + θ²)`: the drive's midpoint response to unit force.
    pub drive: Box<[[f64; MAX_PHANTOM_MODES]; KEYS]>,
    /// Radiated-force gain of each mode.
    pub gain: Box<[[f64; MAX_PHANTOM_MODES]; KEYS]>,
    /// 0: even (sum of squares), 1: odd (cross product).
    pub parity: Box<[[u8; MAX_PHANTOM_MODES]; KEYS]>,
    /// Keys that carry at least one kept longitudinal mode (compact list for the audio loop).
    pub active_keys: Vec<u8>,
    /// Regular `(p, q, s)` stride (`4`, `8`, or `12`) for the contiguous SIMD slope path, or `0`
    /// to use the general compact slope table.
    pub simd_stride: [u8; KEYS],
    /// Each regular phantom key's contiguous slice inside the string bank's `u`.
    pub simd_u_spans: [Range<usize>; KEYS],
    /// Matching contiguous slice inside [`Self::simd_w`].
    pub simd_w_spans: [Range<usize>; KEYS],
    /// Contiguous `f32` slope weights for regular phantom keys (`0.0` on muted/above-cutoff/pad lanes).
    pub simd_w: Vec<f32>,
    /// Each key's span in the compact slope table (fallback when `simd_stride[k] == 0`).
    pub slope_spans: [Range<usize>; KEYS],
    /// Bank index of the driving transverse mode.
    pub slope_mode_idx: Vec<u32>,
    /// `n · f₁_tuned / f_tuned` of the driving transverse mode.
    pub slope_weight: Vec<f64>,
    /// `s · 4 + q · 2 + (partial mod 2)`, one of the 12 (string, polarisation, parity) slots.
    pub slope_slot: Vec<u8>,
    /// For uncoupled single-string phantom keys (`T-092`): start offset of key `k`'s `spans[k]`
    /// inside [`Self::slope_w4`], or `usize::MAX` if not applicable.
    pub slope_w4_start: [usize; KEYS],
    /// Contiguous `f32` per-slot slope weights `[q0_even, q0_odd, q1_even, q1_odd]` aligned 1-to-1
    /// with each uncoupled single-string phantom key's span.
    pub slope_w4: [Vec<f32>; 4],
}

impl Default for PhantomCoeffs {
    fn default() -> Self {
        Self {
            has_phantom: false,
            alpha_dc: 0.0,
            n_modes: [0; KEYS],
            theta: Box::new([[0.0; MAX_PHANTOM_MODES]; KEYS]),
            a: Box::new([[0.0; MAX_PHANTOM_MODES]; KEYS]),
            b: Box::new([[0.0; MAX_PHANTOM_MODES]; KEYS]),
            drive: Box::new([[0.0; MAX_PHANTOM_MODES]; KEYS]),
            gain: Box::new([[0.0; MAX_PHANTOM_MODES]; KEYS]),
            parity: Box::new([[0; MAX_PHANTOM_MODES]; KEYS]),
            active_keys: Vec::new(),
            simd_stride: [0; KEYS],
            simd_u_spans: std::array::from_fn(|_| 0..0),
            simd_w_spans: std::array::from_fn(|_| 0..0),
            simd_w: Vec::new(),
            slope_spans: std::array::from_fn(|_| 0..0),
            slope_mode_idx: Vec::new(),
            slope_weight: Vec::new(),
            slope_slot: Vec::new(),
            slope_w4_start: [usize::MAX; KEYS],
            slope_w4: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
        }
    }
}

/// The trapezoidal prewarped coefficient triple of `PhysicalPiano.coeff!` in `f64`:
/// `θ = tan(π f/f_s)`, `d = (1 + θ²) tanh(h σ)`.
#[inline]
pub fn coeff_trapezoid(theta: f64, h: f64, sigma: f64) -> (f64, f64, f64) {
    let t2 = theta * theta;
    let d = (1.0 + t2) * (h * sigma).tanh();
    let invden = 1.0 / (1.0 + t2 + d);
    (-(d + t2) * invden, -theta * invden, 0.5 * h * invden)
}

/// Rounds `(a, b)` of [`coeff_trapezoid`] to `f32` while preserving discrete contractivity
/// `1 + 2 a - (2θ)_f32 · b <= 1` even when `σ = 0` (at most 1–2 ULPs downward on `a`).
#[inline]
pub fn coeff_trapezoid_f32(theta: f64, h: f64, sigma: f64) -> (f32, f32, f64) {
    let (a, b, c) = coeff_trapezoid(theta, h, sigma);
    let mut a32 = a as f32;
    let b32 = b as f32;
    let tt32 = (2.0 * theta) as f32;
    while 1.0 + 2.0 * f64::from(a32) - f64::from(tt32) * f64::from(b32) > 1.0 {
        a32 = a32.next_down();
    }
    (a32, b32, c)
}

/// The trapezoidal triple for a given effective damping term `d` (`f32`, contractive), the
/// self-term-subtracted `d_eff` of an uncoupled sympathetic mode (T-092).
#[inline]
pub fn coeff_from_d_f32(theta: f64, h: f64, d: f64) -> (f32, f32, f64) {
    let d = d.max(0.0);
    let t2 = theta * theta;
    let invden = 1.0 / (1.0 + t2 + d);
    let (a, b, c) = (-(d + t2) * invden, -theta * invden, 0.5 * h * invden);
    let mut a32 = a as f32;
    let b32 = b as f32;
    let tt32 = (2.0 * theta) as f32;
    while 1.0 + 2.0 * f64::from(a32) - f64::from(tt32) * f64::from(b32) > 1.0 {
        a32 = a32.next_down();
    }
    (a32, b32, c)
}

/// Julia's normalized `sinc`: `sin(πx) / (πx)`, 1 at zero.
#[inline]
fn sinc_norm(x: f64) -> f64 {
    if x == 0.0 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

/// The strike shape of a mode at una corda weights 1 (`PhysicalPiano.StringBank`'s `g`):
/// `sin(π n x_0) sinc(n w) cos/sin(φ) / √m`, and its derivative with respect to `x_0`.
fn base_g(
    mode: &PhysicalMode,
    hammer: &super::model::HammerParams,
    modal_mass_kg: f64,
) -> (f64, f64) {
    let n = f64::from(mode.partial);
    let pol = if mode.pol_idx == 0 {
        hammer.pol_angle.cos()
    } else {
        hammer.pol_angle.sin()
    };
    let shape = |sine: f64| sine * sinc_norm(n * hammer.width_ratio) * pol / modal_mass_kg.sqrt();
    let angle = PI * n * hammer.strike_pos;
    (shape(angle.sin()), PI * n * shape(angle.cos()))
}

impl Default for PhysicalCoeffSet {
    fn default() -> Self {
        Self {
            layout_hash: Default::default(),
            real_mode_count: Default::default(),
            quality: Default::default(),
            engine_rate: Default::default(),
            rate_factor: Default::default(),
            oversample: 1,
            symp_rate_div: Default::default(),
            replacement_noise: Default::default(),
            offline: false,
            symp_len: [0; KEYS],
            uncoupled: false,
            raw_gamma: Vec::new(),
            symp_mode: Vec::new(),
            has_symp: [false; KEYS],
            spans: Vec::new(),
            n_modes: Vec::new(),
            total: 0,
            a_free: Vec::new(),
            b_free: Vec::new(),
            c_free: Vec::new(),
            c_gamma_free: Vec::new(),
            a_damped: Vec::new(),
            b_damped: Vec::new(),
            c_damped: Vec::new(),
            c_gamma_damped: Vec::new(),
            two_theta: Vec::new(),
            gamma: Vec::new(),
            slope_weight: Vec::new(),
            cull_weight: Vec::new(),
            theta: Vec::new(),
            sigma_int: Vec::new(),
            sigma_damped: Vec::new(),
            base_g: Vec::new(),
            base_dg: Vec::new(),
            string_idx: Vec::new(),
            merged_count: Vec::new(),
            muted: Vec::new(),
            gs_free: vec![0.0; KEYS],
            gs_damped: vec![0.0; KEYS],
            n_strings: [1; KEYS],
            has_damper: [false; KEYS],
            hammer_mass: [0.0; KEYS],
            felt_p: [3.0; KEYS],
            felt_alpha: [0.0; KEYS],
            uc_felt_scale: [1.0; KEYS],
            felt_k: [0.0; KEYS],
            level_db: [0.0; KEYS],
            level_scale: [1.0; KEYS],
            max_contact_samples: 0,
            pulses: None,
            phantom: PhantomCoeffs::default(),
            board: BoardCoeffs::default(),
        }
    }
}

impl PhysicalCoeffSet {
    /// Builds for `fs` and `settings`. Modes tuned down into band can extend the layout. With neutral settings every value equals the raw model's. Allocates.
    pub fn build(
        model: &PhysicalModelData,
        fs: f64,
        settings: &Settings,
        targets: Option<&KeyTargets>,
        edits: Option<&NoteEdits>,
        string_edits: Option<&StringEdits>,
    ) -> Self {
        Self::build_for_board(
            model,
            Board::Modal,
            fs,
            settings,
            targets,
            edits,
            string_edits,
        )
    }

    pub(crate) fn build_for_board(
        model: &PhysicalModelData,
        board: Board,
        fs: f64,
        settings: &Settings,
        targets: Option<&KeyTargets>,
        edits: Option<&NoteEdits>,
        string_edits: Option<&StringEdits>,
    ) -> Self {
        let quality = settings.quality.resolve(false);
        let rate_factor = quality.engine_rate_cap.factor_for(fs);
        let oversample = quality.physical_oversample_for(fs);
        let fs = (fs / rate_factor as f64) * oversample as f64;
        let h = 1. / fs;
        let mut hash = DefaultHasher::new();
        fs.to_bits().hash(&mut hash);
        rate_factor.hash(&mut hash);
        oversample.hash(&mut hash);
        quality.is_reference().hash(&mut hash);
        let cap = quality.cutoff(0.49 * fs);
        let edit =
            |k: usize, field: NoteField| edits.map_or(field.neutral(), |e| e.key_value(k, field));
        let recorded = recorded_cents(&model.keys);
        let target = key_cents_from(model.log10_b.as_ref(), &recorded, settings);
        let a4 = f64::from(settings.a4_hz) / f64::from(Settings::A4_DEFAULT);

        // Keep existing lanes for upward tuning and admit sources tuned down into band.
        let mut spans = Vec::with_capacity(KEYS);
        let mut n_modes = Vec::with_capacity(KEYS);
        let mut total = 0usize;
        // Each resonator is a group of source modes: one for a separate string, the strings of
        // one (partial, polarisation) above `separate_string_partials` merged. The group keeps
        // its sources so each string's edits apply before the merge (review M8).
        let packed: Vec<Vec<Vec<PhysicalMode>>> = model
            .keys
            .iter()
            .enumerate()
            .map(|(k, key)| {
                // The tuning: the target's cents on the recorded fundamental, the external target's
                // ratio, and the note's tune edit — the same law as the measured model's.
                let shift = target[k] - recorded[k];
                let external = targets.and_then(|t| t.key_hz(k, f64::from(settings.a4_hz)));
                let mut ratio = if let Some(hz) = external {
                    hz / recorded_hz_from(&model.keys, k)
                } else if shift == 0.0 {
                    a4
                } else {
                    (shift / 1200.0).exp2() * a4
                };
                let cents = f64::from(edit(k, NoteField::Tune));
                if cents != 0.0 {
                    ratio *= (cents / 1200.0).exp2();
                }
                let mut stiffness = [None; MAX_STRINGS];
                let mut modes: Vec<Vec<PhysicalMode>> = Vec::new();
                for mut m in key.modes.iter().copied() {
                    if m.pol_idx > 0 && !quality.both_polarisations(m.partial) {
                        continue;
                    }
                    let s = usize::from(m.string_idx);
                    let local = |field: StringField| {
                        f64::from(
                            string_edits
                                .map_or(field.neutral(), |edits| edits.key_value(k, s, field)),
                        )
                    };
                    let mut tuned = m.freq_hz * ratio;
                    let detune = local(StringField::Detune);
                    if detune != 0.0 {
                        tuned *= (detune / 1200.0).exp2();
                    }
                    let inharm = local(StringField::Inharmonicity).max(0.0);
                    if inharm != 1.0 && m.partial > 1 {
                        let b = *stiffness[s].get_or_insert_with(|| {
                            model.log10_b.as_ref().map_or_else(
                                || estimated_b(&key.modes, m.string_idx),
                                |log| 10f64.powf(log[k]),
                            )
                        });
                        if b > 0.0 {
                            let n2 = f64::from(m.partial).powi(2);
                            tuned *= (((1.0 + b * inharm * n2) / (1.0 + b * n2))
                                * ((1.0 + b) / (1.0 + b * inharm)))
                                .sqrt();
                        }
                    }
                    if tuned >= cap && (m.freq_hz >= cap || !quality.separate(m.partial)) {
                        continue;
                    }
                    m.freq_hz = tuned;
                    (m.partial, m.pol_idx, m.string_idx).hash(&mut hash);
                    if !quality.separate(m.partial)
                        && let Some(group) = modes.last_mut()
                        && (group[0].partial, group[0].pol_idx) == (m.partial, m.pol_idx)
                    {
                        group.push(m);
                    } else {
                        modes.push(vec![m]);
                    }
                }
                modes.len().hash(&mut hash);
                for group in &modes {
                    let m = &group[0];
                    (m.partial, m.pol_idx, m.string_idx, group.len()).hash(&mut hash);
                }
                modes
            })
            .collect();
        // Uncoupled strings (T-092): each key's sympathetic modes lead its span, padded once,
        // and the rest follows, so the bridge reads a short prefix and the block kernel runs
        // over the rest. Unmuted and positive coupling are added per mode below.
        let uncoupled = model.strings == PhysicalStrings::Uncoupled;
        uncoupled.hash(&mut hash);
        let eligible = |group: &Vec<PhysicalMode>| {
            let m = &group[0];
            m.string_idx == 0
                && m.pol_idx == 0
                && m.partial <= quality.sympathetic_partials
                && group_hz(group) < f64::from(quality.sympathetic_fmax_hz)
        };
        let mut packed = packed;
        let mut symp_count = [0usize; KEYS];
        if uncoupled {
            for (k, modes) in packed.iter_mut().enumerate() {
                modes.sort_by_key(|group| !eligible(group));
                symp_count[k] = modes.iter().filter(|group| eligible(group)).count();
                for group in modes.iter() {
                    let m = &group[0];
                    (m.partial, m.pol_idx, m.string_idx, group.len()).hash(&mut hash);
                }
            }
        }
        for (k, modes) in packed.iter().enumerate() {
            let n = modes.len();
            let padded = if uncoupled {
                symp_count[k].div_ceil(PAD) * PAD + (n - symp_count[k]).div_ceil(PAD) * PAD
            } else {
                n.div_ceil(PAD) * PAD
            };
            spans.push(total..total + padded);
            n_modes.push(n);
            total += padded;
        }

        let mut set = Self {
            quality,
            rate_factor,
            oversample,
            engine_rate: fs,
            layout_hash: hash.finish(),
            replacement_noise: AttackBank::new(model.attack.as_ref(), model.noises.as_ref(), fs)
                .map(Box::new),
            offline: false,
            symp_rate_div: 1,
            real_mode_count: n_modes.iter().sum(),
            symp_len: [0; KEYS],
            uncoupled,
            raw_gamma: vec![0.0; total],
            symp_mode: vec![false; total],
            has_symp: [false; KEYS],
            spans,
            n_modes,
            total,
            a_free: vec![0.0; total],
            b_free: vec![0.0; total],
            c_free: vec![0.0; total],
            c_gamma_free: vec![0.0; total],
            a_damped: vec![0.0; total],
            b_damped: vec![0.0; total],
            c_damped: vec![0.0; total],
            c_gamma_damped: vec![0.0; total],
            two_theta: vec![0.0; total],
            gamma: vec![0.0; total],
            slope_weight: vec![0.; total],
            cull_weight: vec![0.; total],
            theta: vec![0.0; total],
            sigma_int: vec![0.0; total],
            sigma_damped: vec![0.0; total],
            base_g: vec![0.0; total],
            base_dg: vec![0.0; total],
            string_idx: vec![0; total],
            merged_count: vec![1; total],
            muted: vec![true; total],
            gs_free: vec![0.0; KEYS],
            gs_damped: vec![0.0; KEYS],
            n_strings: [1; KEYS],
            has_damper: [false; KEYS],
            hammer_mass: [0.0; KEYS],
            felt_p: [3.0; KEYS],
            felt_alpha: [0.0; KEYS],
            uc_felt_scale: [1.0; KEYS],
            felt_k: [0.0; KEYS],
            level_db: [0.0; KEYS],
            level_scale: [1.0; KEYS],
            max_contact_samples: (0.025 * fs).ceil() as u64,
            pulses: if quality.is_reference() {
                None
            } else {
                model
                    .pulses
                    .as_ref()
                    .map(|p| super::hammer::PulseBank::new(&p.0, fs))
            },
            phantom: PhantomCoeffs::default(),
            board: BoardCoeffs::default(),
        };

        // T-060: the longitudinal (phantom) resonators' slope table is collected during the
        // key loop below, from the tuned frequencies. Only keys with kept resonators get
        // entries; the transverse cutoff is `min(max_partial_hz, 0.24 f_s)`.
        let f_nl = model
            .phantom
            .as_ref()
            .map_or(f64::INFINITY, |ph| ph.max_partial_hz.min(0.24 * fs));
        let mut phantom_n = [0usize; KEYS];
        let phantom_max_midi = if quality.is_reference() {
            Some(u8::MAX)
        } else {
            quality.phantom_max_key.max_midi()
        };
        if let Some(ph) = &model.phantom {
            for (k, modes) in ph.keys.iter().take(KEYS).enumerate() {
                if phantom_max_midi.is_none_or(|max| k + 21 > usize::from(max)) {
                    continue;
                }
                phantom_n[k] = modes
                    .iter()
                    .filter(|m| m.freq_hz < 0.49 * fs)
                    .take(MAX_PHANTOM_MODES)
                    .count();
            }
        }
        let mut slope_mode_idx: Vec<u32> = Vec::new();
        let mut slope_weight: Vec<f64> = Vec::new();
        let mut slope_slot: Vec<u8> = Vec::new();
        let mut slope_spans: [Range<usize>; KEYS] = std::array::from_fn(|_| 0..0);
        let mut simd_stride = [0u8; KEYS];
        let mut simd_u_spans: [Range<usize>; KEYS] = std::array::from_fn(|_| 0..0);
        let mut simd_w_spans: [Range<usize>; KEYS] = std::array::from_fn(|_| 0..0);
        let mut simd_w: Vec<f32> = Vec::new();
        let mut slope_w4_start = [usize::MAX; KEYS];
        let mut slope_w4: [Vec<f32>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];

        for (k, key) in model.keys.iter().enumerate() {
            // The voicing (T-067 D4 a): neutral values keep the raw model exact.
            let sustain_k = f64::from(
                NoteField::Sustain.compose(settings.sustain, edit(k, NoteField::Sustain)),
            );
            let release_k = f64::from(
                NoteField::Release.compose(settings.release, edit(k, NoteField::Release)),
            );
            let hammer = key
                .hammer
                .voiced(model.velocity, settings, |field| edit(k, field));
            let level = f64::from(edit(k, NoteField::Level));
            set.n_strings[k] = key.n_strings;
            set.has_damper[k] = key.has_damper;
            set.hammer_mass[k] = hammer.mass_kg;
            set.felt_p[k] = hammer.felt_p;
            set.felt_alpha[k] = hammer.felt_alpha;
            set.uc_felt_scale[k] = hammer.uc_felt_scale;
            set.felt_k[k] = hammer.felt_k;
            set.level_db[k] = level;
            set.level_scale[k] = 10f64.powf(level / 20.0);

            // T-060: this key's entries in the compact slope table (only when it carries
            // kept longitudinal resonators).
            let slope = phantom_n[k] > 0;
            let slope_start = slope_mode_idx.len();
            let key_span_start = set.spans[k].start;
            let key_span_len = set.spans[k].len();
            let ns_k = usize::from(key.n_strings);
            let mut regular = slope && (1..=3).contains(&ns_k) && !uncoupled;
            let mut last_slope_rel = 0usize;
            let mut any_slope_mode = false;
            let mut f1 = [[0.0f64; 2]; MAX_STRINGS];
            if slope {
                for group in &packed[k] {
                    let mode = &group[0];
                    if mode.partial == 1 {
                        let tuned = group_hz(group);
                        if tuned < cap {
                            f1[usize::from(mode.string_idx)][usize::from(mode.pol_idx)] = tuned;
                        }
                    }
                }
            }
            let mut i = key_span_start;
            set.symp_len[k] = if uncoupled {
                symp_count[k].div_ceil(PAD) * PAD
            } else if quality.sympathetic_partials >= QualityProfile::SYMP_PARTIALS_MAX
                && quality.sympathetic_fmax_hz >= QualityProfile::SYMP_FMAX_MAX_HZ
            {
                key_span_len
            } else {
                packed[k]
                    .iter()
                    .take_while(|group| {
                        group[0].partial <= quality.sympathetic_partials
                            && group_hz(group) < f64::from(quality.sympathetic_fmax_hz)
                    })
                    .count()
                    .div_ceil(PAD)
                    * PAD
            };
            for (group_idx, group) in packed[k].iter().enumerate() {
                if uncoupled && group_idx == symp_count[k] {
                    i = key_span_start + set.symp_len[k];
                }
                let mode = &group[0];
                let n_merged = group.len();
                if regular {
                    let rel = i - key_span_start;
                    let expected = usize::from(mode.partial - 1) * (2 * ns_k)
                        + usize::from(mode.pol_idx) * ns_k
                        + usize::from(mode.string_idx);
                    if rel != expected {
                        regular = false;
                    }
                }
                let s = usize::from(mode.string_idx);
                // Each source string's own edits apply before the merge (review M8): its
                // tuning, decay and bridge coupling, then the group's mean frequency and decay
                // and the root-sum-square of its couplings.
                let (mut tuned_sum, mut sigma_int_sum, mut sigma_damped_sum) = (0.0, 0.0, 0.0);
                let (mut gamma_sq_sum, mut single_gamma, mut first_gamma) = (0.0, 0.0, 0.0);
                for (src_idx, src) in group.iter().enumerate() {
                    let s = usize::from(src.string_idx);
                    let local = |field: StringField| {
                        f64::from(
                            string_edits
                                .map_or(field.neutral(), |edits| edits.key_value(k, s, field)),
                        )
                    };
                    let tuned = src.freq_hz;
                    let sustain_s = (sustain_k * local(StringField::Sustain)).max(1e-6);
                    let release_s = (release_k * local(StringField::Release)).max(1e-6);
                    let sigma_int = src.sigma_int / sustain_s;
                    let sigma_damped = (src.sigma_damped / release_s).max(sigma_int);
                    let bridge = local(StringField::BridgeCoupling).max(0.0);
                    let pol = if src.pol_idx == 1 {
                        local(StringField::PolarisationCoupling).max(0.0)
                    } else {
                        1.0
                    };
                    let raw_gamma = if bridge == 1.0 && pol == 1.0 {
                        src.bridge_gamma
                    } else {
                        src.bridge_gamma * bridge * pol
                    };
                    tuned_sum += tuned;
                    sigma_int_sum += sigma_int;
                    sigma_damped_sum += sigma_damped;
                    gamma_sq_sum += raw_gamma * raw_gamma;
                    single_gamma = raw_gamma;
                    if src_idx == 0 {
                        first_gamma = raw_gamma;
                    }
                }
                let count = n_merged as f64;
                let tuned = tuned_sum / count;
                let sigma_int = sigma_int_sum / count;
                // each source's damped rate is at least its free one, so is their mean
                let sigma_damped = (sigma_damped_sum / count).max(sigma_int);
                let raw_gamma = if n_merged == 1 {
                    single_gamma
                } else {
                    gamma_sq_sum.sqrt()
                };
                let muted = tuned >= cap;
                set.muted[i] = muted;
                set.string_idx[i] = mode.string_idx;
                set.merged_count[i] = n_merged.min(usize::from(u8::MAX)) as u8;
                let (g, dg) = base_g(
                    mode,
                    &if !quality.both_polarisations(mode.partial) {
                        super::model::HammerParams {
                            pol_angle: 0.,
                            ..hammer
                        }
                    } else {
                        hammer
                    },
                    key.modal_mass_kg,
                );
                set.base_g[i] = g * count.sqrt();
                set.base_dg[i] = dg * count.sqrt();
                if muted {
                    i += 1;
                    continue;
                }
                set.raw_gamma[i] = first_gamma;
                if uncoupled && group_idx < symp_count[k] && first_gamma > 0.0 {
                    set.symp_mode[i] = true;
                    set.has_symp[k] = true;
                }
                if slope {
                    let q = usize::from(mode.pol_idx);
                    if mode.partial == 1 {
                        f1[s][q] = tuned;
                    }
                    let f1_sq = f1[s][q];
                    if f1_sq > 0.0 && tuned < f_nl {
                        slope_mode_idx.push(i as u32);
                        let weight = f64::from(mode.partial) * f1_sq / tuned;
                        slope_weight.push(weight);
                        set.slope_weight[i] = weight as f32;
                        slope_slot.push((s * 4 + q * 2 + usize::from(mode.partial & 1)) as u8);
                        last_slope_rel = i - key_span_start;
                        any_slope_mode = true;
                    }
                }
                let theta = (PI * tuned / fs).tan();
                let gamma = raw_gamma * (1.0 + theta * theta).sqrt();
                let (a, b, c) = coeff_trapezoid_f32(theta, h, sigma_int);
                let (ad, bd, cd) = coeff_trapezoid_f32(theta, h, sigma_damped);
                set.theta[i] = theta;
                set.sigma_int[i] = sigma_int;
                set.sigma_damped[i] = sigma_damped;
                set.a_free[i] = a;
                set.b_free[i] = b;
                set.c_free[i] = c as f32;
                set.c_gamma_free[i] = (c * gamma) as f32;
                set.a_damped[i] = ad;
                set.b_damped[i] = bd;
                set.c_damped[i] = cd as f32;
                set.c_gamma_damped[i] = (cd * gamma) as f32;
                set.two_theta[i] = (2.0 * theta) as f32;
                set.gamma[i] = gamma as f32;
                set.gs_free[k] += c * gamma * gamma;
                set.gs_damped[k] += cd * gamma * gamma;
                i += 1;
            }
            if slope {
                slope_spans[k] = slope_start..slope_mode_idx.len();
                if uncoupled && ns_k == 1 {
                    let base = slope_w4[0].len();
                    slope_w4_start[k] = base;
                    for w in &mut slope_w4 {
                        w.resize(base + key_span_len, 0.0);
                    }
                    for idx in slope_start..slope_mode_idx.len() {
                        let rel = slope_mode_idx[idx] as usize - key_span_start;
                        let slot = usize::from(slope_slot[idx]);
                        if slot < 4 {
                            slope_w4[slot][base + rel] = slope_weight[idx] as f32;
                        }
                    }
                }
                if regular && any_slope_mode {
                    let chunk = if ns_k == 3 { 12 } else { 16 };
                    let padded = (last_slope_rel + 1).div_ceil(chunk) * chunk;
                    if padded <= key_span_len {
                        let w_start = simd_w.len();
                        simd_w.resize(w_start + padded, 0.0);
                        for idx in slope_start..slope_mode_idx.len() {
                            let rel = slope_mode_idx[idx] as usize - key_span_start;
                            simd_w[w_start + rel] = slope_weight[idx] as f32;
                        }
                        simd_stride[k] = (4 * ns_k) as u8;
                        simd_u_spans[k] = key_span_start..(key_span_start + padded);
                        simd_w_spans[k] = w_start..(w_start + padded);
                    }
                }
            }
        }

        for span in &set.spans {
            let max_of = |c: &[f32]| c[span.clone()].iter().fold(0.0f32, |m, x| m.max(x.abs()));
            let (gamma_max, slope_max) = (max_of(&set.gamma), max_of(&set.slope_weight));
            let rel = |x: f32, max: f32| if max > 0.0 { x.abs() / max } else { 0.0 };
            for i in span.clone() {
                set.cull_weight[i] =
                    rel(set.gamma[i], gamma_max).max(rel(set.slope_weight[i], slope_max));
            }
        }
        set.phantom = phantom_coeffs(
            model.phantom.as_ref(),
            fs,
            &phantom_n,
            simd_stride,
            simd_u_spans,
            simd_w_spans,
            simd_w,
            slope_spans,
            slope_mode_idx,
            slope_weight,
            slope_slot,
            slope_w4_start,
            slope_w4,
        );
        phantom_n.hash(&mut hash);
        set.symp_len.hash(&mut hash);
        symp_count.hash(&mut hash);
        set.board = board_coeffs(&model.soundboard, board, fs, cap, &mut hash);
        set.layout_hash = hash.finish();
        set
    }
}

/// The tuned frequency of a group of merged modes: its sources' mean.
fn group_hz(group: &[PhysicalMode]) -> f64 {
    group.iter().map(|m| m.freq_hz).sum::<f64>() / group.len() as f64
}

pub(in crate::dsp) fn estimated_b(modes: &[PhysicalMode], string: u8) -> f64 {
    let freq = |partial| {
        modes
            .iter()
            .find(|m| m.string_idx == string && m.pol_idx == 0 && m.partial == partial)
            .map(|m| m.freq_hz)
    };
    let (Some(f1), Some(f2)) = (freq(1), freq(2)) else {
        return 0.0;
    };
    let r2 = (f2 / (2.0 * f1)).powi(2);
    if r2 > 1.0 && r2 < 4.0 {
        (r2 - 1.0) / (4.0 - r2)
    } else {
        0.0
    }
}

/// The longitudinal (phantom) resonators' coefficients (T-060), the Rust counterpart of the
/// Julia reference's `PhantomBank`: the kept modes' (below `0.49 f_s`) trapezoidal triples in
/// `f64`, the DC blocker's coefficient, and the compact slope table collected by
/// [`PhysicalCoeffSet::build`]. Neutral (empty) when the model has no `[phantom]`.
#[allow(clippy::too_many_arguments)]
fn phantom_coeffs(
    phantom: Option<&super::model::PhantomModelData>,
    fs: f64,
    phantom_n: &[usize; KEYS],
    simd_stride: [u8; KEYS],
    simd_u_spans: [Range<usize>; KEYS],
    simd_w_spans: [Range<usize>; KEYS],
    simd_w: Vec<f32>,
    slope_spans: [Range<usize>; KEYS],
    slope_mode_idx: Vec<u32>,
    slope_weight: Vec<f64>,
    slope_slot: Vec<u8>,
    slope_w4_start: [usize; KEYS],
    slope_w4: [Vec<f32>; 4],
) -> PhantomCoeffs {
    let mut out = PhantomCoeffs {
        simd_stride,
        simd_u_spans,
        simd_w_spans,
        simd_w,
        slope_spans,
        slope_mode_idx,
        slope_weight,
        slope_slot,
        slope_w4_start,
        slope_w4,
        ..PhantomCoeffs::default()
    };
    let Some(ph) = phantom else {
        return out;
    };
    let h = 1.0 / fs;
    out.has_phantom = true;
    out.alpha_dc = 1.0 - (-2.0 * PI * ph.dc_block_hz / fs).exp();
    for (k, modes) in ph.keys.iter().take(KEYS).enumerate() {
        out.n_modes[k] = phantom_n[k] as u8;
        if phantom_n[k] > 0 {
            out.active_keys.push(k as u8);
        }
        if phantom_n[k] == 0 {
            continue;
        }
        for (r, m) in modes
            .iter()
            .filter(|m| m.freq_hz < 0.49 * fs)
            .take(MAX_PHANTOM_MODES)
            .enumerate()
        {
            let theta = (PI * m.freq_hz / fs).tan();
            let (a, b, c) = coeff_trapezoid(theta, h, m.sigma);
            out.theta[k][r] = theta;
            out.a[k][r] = a;
            out.b[k][r] = b;
            out.drive[k][r] = c * (1.0 + theta * theta);
            out.gain[k][r] = m.gain;
            out.parity[k][r] = m.parity as u8;
        }
    }
    out
}

/// The soundboard's coefficients (`PhysicalPiano.BoardBank`): modes below `0.49 f_s`, the low
/// `n_coupled` ones two-way coupled with their radiation compensated by `√(1 + θ²)`, the rest
/// feed-forward. The feed-forward variant puts the low modes in a separate padded prefix
/// of the SIMD bank, keeping their modal radiation gain and transverse-only force input.
pub(super) fn board_coeffs(
    board: &super::model::SoundboardData,
    variant: Board,
    fs: f64,
    cap: f64,
    hash: &mut DefaultHasher,
) -> BoardCoeffs {
    let h = 1.0 / fs;
    let keep: Vec<usize> = (0..board.modes.len())
        .filter(|&j| variant != Board::Convolution && board.modes[j].freq_hz < 0.49 * fs)
        .collect();
    let low = keep.partition_point(|&j| j < board.n_coupled);
    let (low, high) = keep.split_at(low);
    let (coupled, transverse): (&[usize], &[usize]) = match variant {
        Board::Fitted | Board::Modal => (low, &[]),
        Board::FeedForward => (&[], low),
        Board::Convolution => (&[], &[]),
    };
    let feed: Vec<usize> = high
        .iter()
        .copied()
        .filter(|&j| board.modes[j].freq_hz < cap)
        .collect();
    let transverse_len = transverse.len().next_multiple_of(PAD);
    let len = transverse_len + feed.len().next_multiple_of(PAD);
    let nc = coupled.len();
    let mut out = BoardCoeffs {
        y: board.y0,
        direct_gain: if variant == Board::Convolution {
            [0.0; 2]
        } else {
            board.direct_gain
        },
        nc,
        theta: vec![0.0; nc],
        a: vec![0.0; nc],
        b: vec![0.0; nc],
        drive: vec![0.0; nc],
        feedback: vec![0.0; nc],
        re1: vec![0.0; nc],
        im1: vec![0.0; nc],
        re2: vec![0.0; nc],
        im2: vec![0.0; nc],
        ff: FfBank {
            len,
            transverse_len,
            a: vec![0.0; len],
            b: vec![0.0; len],
            theta: vec![0.0; len],
            drive: vec![0.0; len],
            re1: vec![0.0; len],
            im1: vec![0.0; len],
            re2: vec![0.0; len],
            im2: vec![0.0; len],
        },
    };
    for (i, &j) in coupled.iter().enumerate() {
        let mode = &board.modes[j];
        let theta = (PI * mode.freq_hz / fs).tan();
        let (a, b, c) = coeff_trapezoid(theta, h, mode.sigma);
        let feedback = mode.bridge_mu * (1.0 + theta * theta).sqrt();
        out.theta[i] = theta;
        out.a[i] = a;
        out.b[i] = b;
        out.feedback[i] = feedback;
        if feedback > 0.0 {
            // Compensate the output radiation for the coupled modes' passive √(1+θ²) drive
            // without altering passivity (PhysicalPiano.jl lines 290–296).
            out.drive[i] = c * feedback;
            let s = (1.0 + theta * theta).sqrt();
            out.re1[i] = mode.out[0] * s;
            out.im1[i] = mode.out[1] * s;
            out.re2[i] = mode.out[2] * s;
            out.im2[i] = mode.out[3] * s;
        } else {
            out.drive[i] = c * (1.0 + theta * theta);
            out.re1[i] = mode.out[0];
            out.im1[i] = mode.out[1];
            out.re2[i] = mode.out[2];
            out.im2[i] = mode.out[3];
        }
        out.y += out.drive[i] * out.feedback[i];
    }
    transverse_len.hash(hash);
    let indices = (0..transverse.len())
        .zip(transverse)
        .chain((transverse_len..).zip(&feed));
    for (i, &j) in indices {
        j.hash(hash);
        let mode = &board.modes[j];
        let theta = (PI * mode.freq_hz / fs).tan();
        let (a, b, c) = coeff_trapezoid_f32(theta, h, mode.sigma);
        let theta32 = theta as f32;
        let mut a32 = a;
        while 1.0 + 2.0 * f64::from(a32) - 2.0 * f64::from(theta32) * f64::from(b) > 1.0 {
            a32 = a32.next_down();
        }
        out.ff.a[i] = a32;
        out.ff.b[i] = b;
        out.ff.theta[i] = theta32;
        let gain = if i < transverse_len && mode.bridge_mu > 0.0 {
            mode.bridge_mu
        } else {
            1.0
        };
        out.ff.drive[i] = (gain * c * (1.0 + theta * theta)) as f32;
        out.ff.re1[i] = mode.out[0] as f32;
        out.ff.im1[i] = mode.out[1] as f32;
        out.ff.re2[i] = mode.out[2] as f32;
        out.ff.im2[i] = mode.out[3] as f32;
    }
    out
}

/// The recorded first-partial cents of every key, from the physical model's own fundamentals
/// (the same law as the measured model's `tuning::recorded_cents`).
pub(in crate::dsp) fn recorded_cents(keys: &[super::model::PhysicalKeyModel]) -> Vec<f64> {
    (0..keys.len())
        .map(|k| 1200.0 * (first_hz(keys, k) / equal_hz(k)).log2())
        .collect()
}

/// The key's recorded fundamental as the model holds it (12-TET without modes).
pub(in crate::dsp) fn recorded_hz_from(keys: &[super::model::PhysicalKeyModel], k: usize) -> f64 {
    first_hz(keys, k)
}

fn first_hz(keys: &[super::model::PhysicalKeyModel], k: usize) -> f64 {
    keys[k]
        .modes
        .first()
        .map_or_else(|| equal_hz(k), |m| m.freq_hz)
}

/// 12-TET at A4 = 440 of key `k` (0-based, A0 = 0).
fn equal_hz(k: usize) -> f64 {
    440.0 * ((k as f64 + f64::from(crate::model_file::FIRST_MIDI) - 69.0) / 12.0).exp2()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn model() -> PhysicalModelData {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../models/piano/salamander-c5-physical/2026-12-10");
        PhysicalModelData::new(&crate::model_file::PianoModelV8::load(&dir).unwrap()).unwrap()
    }

    #[test]
    fn physical_note_fields_are_isolated_and_neutral_overrides_are_exact() {
        let model = model();
        let settings = Settings {
            brightness: 1.5,
            contact: 0.8,
            ..Settings::default()
        };
        let build = |edits: Option<&NoteEdits>| {
            PhysicalCoeffSet::build(&model, 48_000.0, &settings, None, edits, None)
        };
        let plain = build(None);
        let fields = [
            (NoteField::HammerMass, 1.5),
            (NoteField::FeltStiffness, 2.0),
            (NoteField::FeltExponent, 0.5),
            (NoteField::StrikePosition, 1.3),
            (NoteField::HammerWidth, 2.0),
        ];
        let mut neutral = NoteEdits::default();
        for midi in 21..=108 {
            for (field, _) in fields {
                assert!(neutral.set(midi, field, field.neutral()));
            }
        }
        let unchanged = format!("{plain:?}");
        let neutral = build(Some(&neutral));
        // Compare the changed parameter lanes and the bank's numeric lanes bitwise.
        macro_rules! same_bits {
            ($($lane:ident),+ $(,)?) => {$(
                assert!(plain.$lane.iter().map(|x| x.to_bits())
                    .eq(neutral.$lane.iter().map(|x| x.to_bits())), stringify!($lane));
            )+};
        }
        same_bits!(
            raw_gamma,
            a_free,
            b_free,
            c_free,
            c_gamma_free,
            a_damped,
            b_damped,
            c_damped,
            c_gamma_damped,
            two_theta,
            gamma,
            slope_weight,
            cull_weight,
            theta,
            sigma_int,
            sigma_damped,
            base_g,
            base_dg,
            gs_free,
            gs_damped,
            hammer_mass,
            felt_p,
            felt_alpha,
            uc_felt_scale,
            felt_k,
            level_db,
            level_scale,
        );
        assert!(format!("{neutral:?}") == unchanged);
        let k = 39;
        for (field, value) in fields {
            let mut edits = NoteEdits::default();
            assert!(edits.set(60, field, value));
            assert!(!edits.set(60, field, f32::INFINITY));
            let mut changed = build(Some(&edits));
            match field {
                NoteField::HammerMass => {
                    assert_eq!(changed.hammer_mass[k], plain.hammer_mass[k] * 1.5);
                    changed.hammer_mass[k] = plain.hammer_mass[k];
                }
                NoteField::FeltStiffness => {
                    assert_eq!(changed.felt_k[k], plain.felt_k[k] * 2.0);
                    changed.felt_k[k] = plain.felt_k[k];
                }
                NoteField::FeltExponent => {
                    let p = plain.felt_p[k];
                    let v = super::super::hammer::hammer_speed(
                        model.velocity.v_min,
                        model.velocity.v_max,
                        model.velocity.gamma,
                        64.0,
                    );
                    let x = ((p + 1.0) * plain.hammer_mass[k] * v * v / (2.0 * plain.felt_k[k]))
                        .powf(1.0 / (p + 1.0));
                    let force = plain.felt_k[k] * x.powf(p);
                    assert_eq!(changed.felt_p[k], p + 0.5);
                    assert!(
                        (changed.felt_k[k] * x.powf(changed.felt_p[k]) / force - 1.0).abs() < 1e-9
                    );
                    changed.felt_p[k] = p;
                    changed.felt_k[k] = plain.felt_k[k];
                }
                NoteField::StrikePosition | NoteField::HammerWidth => {
                    let span = plain.spans[k].clone();
                    assert_ne!(changed.base_g[span.clone()], plain.base_g[span.clone()]);
                    changed.base_g[span.clone()].copy_from_slice(&plain.base_g[span.clone()]);
                    changed.base_dg[span.clone()].copy_from_slice(&plain.base_dg[span]);
                }
                _ => unreachable!(),
            }
            assert!(
                format!("{changed:?}") == unchanged,
                "{field:?} changed other coefficients"
            );
        }
    }

    #[test]
    fn physical_note_fields_clamp_the_resulting_shape_and_exponent() {
        let model = model();
        let base = model.keys[39].hammer;
        let mut edits = NoteEdits::default();
        for (strike, p, factor, offset, expected_strike, expected_p) in [
            (0.03, 1.8, 0.5, -1.0, 0.02, 1.5),
            (0.3, 4.8, 2.0, 1.0, 0.45, 5.0),
        ] {
            let raw = super::super::model::HammerParams {
                strike_pos: strike,
                felt_p: p,
                ..base
            };
            assert!(edits.set(60, NoteField::StrikePosition, factor));
            assert!(edits.set(60, NoteField::FeltExponent, offset));
            assert!(edits.set(60, NoteField::HammerWidth, -1.0));
            let hammer = raw.voiced(model.velocity, &Settings::default(), |field| {
                edits.value(60, field)
            });
            assert_eq!(hammer.strike_pos, expected_strike);
            assert_eq!(hammer.felt_p, expected_p);
            assert_eq!(hammer.width_ratio, 0.0);
        }
    }

    #[test]
    fn feed_forward_preserves_each_low_mode_radiation() {
        let mut soundboard = model().soundboard;
        assert_eq!(soundboard.n_coupled, 11);
        let bridge_mu = soundboard.modes[0].bridge_mu;
        for fs in [44_100.0, 48_000.0, 96_000.0] {
            for mu in [bridge_mu, 0.0] {
                soundboard.modes[0].bridge_mu = mu;
                let build = |variant| {
                    board_coeffs(
                        &soundboard,
                        variant,
                        fs,
                        0.49 * fs,
                        &mut DefaultHasher::new(),
                    )
                };
                let modal = build(Board::Modal);
                let ff = build(Board::FeedForward).ff;
                for j in 0..modal.nc {
                    // In each mic, compare the real and imaginary output components
                    // multiplied by the drive from a unit bridge force.
                    for (coupled_out, ff_out) in [
                        (modal.re1[j], ff.re1[j]),
                        (modal.im1[j], ff.im1[j]),
                        (modal.re2[j], ff.re2[j]),
                        (modal.im2[j], ff.im2[j]),
                    ] {
                        let want = modal.drive[j] * coupled_out;
                        let got = f64::from(ff.drive[j]) * f64::from(ff_out);
                        assert!(
                            (got - want).abs() <= 2.0 * f64::from(f32::EPSILON) * want.abs(),
                            "{fs} Hz, mode {j}: expected {want:e}, got {got:e}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn downward_cutoff_matches_in_band_control() {
        let mut m = model();
        let k = 39;
        m.keys[k].modes.truncate(1);
        let fs = 48_000.0;
        let mut settings = Settings::default();
        settings.quality.level = crate::dsp::QualityLevel::Low;
        let cap = settings.quality.resolve(false).cutoff(0.49 * fs);
        m.keys[k].modes[0].freq_hz = cap * 0.99;
        let control = PhysicalCoeffSet::build(&m, fs, &settings, None, None, None);
        m.keys[k].modes[0].freq_hz = cap * 1.01;
        let lowered = Settings {
            a4_hz: (440.0 * 0.99 / 1.01) as f32,
            ..settings
        };
        let tuned = PhysicalCoeffSet::build(&m, fs, &lowered, None, None, None);
        let audible = |set: &PhysicalCoeffSet| {
            let start = set.spans[k].start;
            set.muted[start..start + set.n_modes[k]]
                .iter()
                .filter(|&&m| !m)
                .count()
        };
        assert_eq!(audible(&control), 1);
        assert_eq!(audible(&tuned), audible(&control));
        let actual = tuned.theta[tuned.spans[k].start];
        let expected = control.theta[control.spans[k].start];
        assert!((actual / expected - 1.0).abs() < 1e-6);
    }

    /// At neutral settings the coefficients equal the raw model's values exactly, and no mode
    /// is muted: the tuned frequency is the recorded one.
    #[test]
    fn neutral_settings_reproduce_the_raw_model() {
        let m = model();
        let set = PhysicalCoeffSet::build(&m, 48_000.0, &Settings::default(), None, None, None);
        for k in 0..KEYS {
            let start = set.spans[k].start;
            let n = set.n_modes[k];
            assert!(set.muted[start..start + n].iter().all(|&m| !m), "key {k}");
            assert!(
                set.muted[start + n..set.spans[k].end].iter().all(|&m| m),
                "padding muted for key {k}"
            );
        }
        for k in 0..KEYS {
            let key = &m.keys[k];
            let mut i = set.spans[k].start;
            for mode in &key.modes {
                if mode.freq_hz >= 0.49 * 48_000.0 {
                    continue;
                }
                let theta = (PI * mode.freq_hz / 48_000.0).tan();
                assert_eq!(set.theta[i], theta, "key {k}");
                assert_eq!(set.sigma_int[i], mode.sigma_int, "key {k}");
                assert_eq!(set.sigma_damped[i], mode.sigma_damped, "key {k}");
                let gamma = mode.bridge_gamma * (1.0 + theta * theta).sqrt();
                assert_eq!(set.gamma[i], gamma as f32, "key {k}");
                let (a, b, c) = coeff_trapezoid_f32(theta, 1.0 / 48_000.0, mode.sigma_int);
                assert_eq!(set.a_free[i], a, "key {k}");
                assert_eq!(set.b_free[i], b, "key {k}");
                assert_eq!(set.c_free[i], c as f32, "key {k}");
                assert_eq!(set.c_gamma_free[i], (c * gamma) as f32, "key {k}");
                let (a, _, c) = coeff_trapezoid_f32(theta, 1.0 / 48_000.0, mode.sigma_damped);
                assert_eq!(set.a_damped[i], a, "key {k}");
                assert_eq!(set.c_damped[i], c as f32, "key {k}");
                i += 1;
            }
            assert_eq!(i, set.spans[k].start + set.n_modes[k]);
            let hammer = &key.hammer;
            assert_eq!(set.felt_k[k], hammer.felt_k);
            assert_eq!(set.hammer_mass[k], hammer.mass_kg);
            assert_eq!(set.level_scale[k], 1.0);
        }
        // spans are padded and the padding is silent
        for k in 0..KEYS {
            let span = &set.spans[k];
            assert_eq!(span.len() % PAD, 0);
            for &x in &set.a_free[span.start + set.n_modes[k]..span.end] {
                assert_eq!(x, 0.0);
            }
        }
    }

    /// Upward tuning at Ultra mutes separate lanes in place.
    #[test]
    fn upward_tuning_mutes_separate_lanes_in_place() {
        let m = model();
        let plain = PhysicalCoeffSet::build(&m, 44_100.0, &Settings::default(), None, None, None);
        let sharp = PhysicalCoeffSet::build(
            &m,
            44_100.0,
            &Settings {
                a4_hz: 466.0,
                ..Settings::default()
            },
            None,
            None,
            None,
        );
        assert_eq!(plain.total, sharp.total);
        for k in 0..KEYS {
            assert_eq!(plain.n_modes[k], sharp.n_modes[k]);
        }
        assert!(sharp.muted.iter().any(|&m| m));
        for k in 0..KEYS {
            let start = plain.spans[k].start;
            let n = plain.n_modes[k];
            for (&p, &s) in plain.muted[start..start + n]
                .iter()
                .zip(&sharp.muted[start..start + n])
            {
                assert!(!p || s, "tuning unmuted a mode that a4 440 muted");
            }
        }
        for i in 0..sharp.total {
            if sharp.muted[i] {
                assert_eq!(sharp.a_free[i], 0.0);
                assert_eq!(sharp.gamma[i], 0.0);
            }
        }
    }

    /// The voicing mappings of T-067 D4 a.
    #[test]
    fn voicing_maps_onto_the_physical_parameters() {
        let m = model();
        let plain = PhysicalCoeffSet::build(&m, 48_000.0, &Settings::default(), None, None, None);
        let build =
            |settings: &Settings| PhysicalCoeffSet::build(&m, 48_000.0, settings, None, None, None);
        let sustained = build(&Settings {
            sustain: 2.0,
            ..Settings::default()
        });
        for i in 0..plain.total {
            assert_eq!(sustained.sigma_int[i], 0.5 * plain.sigma_int[i]);
        }
        let released = build(&Settings {
            release: 2.0,
            ..Settings::default()
        });
        for i in 0..plain.total {
            assert!(released.sigma_damped[i] >= released.sigma_int[i]);
            assert!(released.sigma_damped[i] <= plain.sigma_damped[i]);
        }
        let bright = build(&Settings {
            brightness: 4.0,
            ..Settings::default()
        });
        for k in 0..KEYS {
            let want = m.keys[k].hammer.felt_k * 10.0;
            assert!((bright.felt_k[k] / want - 1.0).abs() < 1e-9, "key {k}");
        }
        let contacted = build(&Settings {
            contact: 2.0,
            ..Settings::default()
        });
        for k in 0..KEYS {
            let want = m.keys[k].hammer.felt_k * 2f64.powf(-(m.keys[k].hammer.felt_p + 1.0));
            assert!((contacted.felt_k[k] / want - 1.0).abs() < 1e-9, "key {k}");
        }
        // sustain never lifts the damped rate above the free one
        let long_release = build(&Settings {
            release: 4.0,
            ..Settings::default()
        });
        for i in 0..plain.total {
            assert!(long_release.sigma_damped[i] >= long_release.sigma_int[i]);
        }
    }

    /// Review regression (Opus #5): independently rounded f32 `(a, b, 2θ)` must never have
    /// discrete determinant `1 + 2a - 2θ·b > 1` even for lossless modes (`σ = 0`).
    #[test]
    fn f32_trapezoidal_rounding_remains_contractive_at_zero_damping() {
        let fs = 48_000.0;
        let h = 1.0 / fs;
        for idx in 1..=2000 {
            let f = 20.0 + (idx as f64) * 10.0;
            let theta = (PI * f / fs).tan();
            let (a, b, _c) = coeff_trapezoid_f32(theta, h, 0.0);
            let tt = (2.0 * theta) as f32;
            let det = 1.0 + 2.0 * f64::from(a) - f64::from(tt) * f64::from(b);
            assert!(
                det <= 1.0,
                "non-contractive f32 rounding at f = {f} Hz: det - 1 = {:e}",
                det - 1.0
            );
        }
    }

    /// Review M8: above `separate_string_partials` the merged resonator takes every merged
    /// string's edits, not only the first string's: decoupling string 3 lowers every merged
    /// coupling, decoupling string 1 silences none, and a longer sustain on string 3 slows the
    /// merged decays.
    #[test]
    fn merged_strings_apply_every_strings_edits() {
        use crate::dsp::{QualityLevel, QualityProfile, QualitySettings};
        let m = model();
        let settings = Settings {
            quality: QualitySettings {
                level: QualityLevel::Custom,
                custom: QualityProfile {
                    separate_string_partials: 4,
                    ..QualityProfile::ULTRA
                },
            },
            ..Settings::default()
        };
        let build = |edits: &StringEdits| {
            PhysicalCoeffSet::build(&m, 48_000.0, &settings, None, None, Some(edits))
        };
        let k = 39; // C4, MIDI 60
        let plain = build(&StringEdits::default());
        assert_eq!(plain.n_strings[k], 3, "fixture: C4 has three strings");
        let merged: Vec<usize> = plain.spans[k]
            .clone()
            .filter(|&i| !plain.muted[i] && plain.merged_count[i] == 3)
            .collect();
        assert!(!merged.is_empty(), "fixture: C4 merges its upper partials");
        // the layout does not depend on string edits
        let edited = |string: u8, field: StringField, value: f32| {
            let mut edits = StringEdits::default();
            edits.set(60, string, field, value);
            let set = build(&edits);
            assert_eq!(set.layout_hash, plain.layout_hash);
            set
        };

        let third_off = edited(2, StringField::BridgeCoupling, 0.0);
        let first_off = edited(0, StringField::BridgeCoupling, 0.0);
        let third_long = edited(2, StringField::Sustain, 2.0);
        for &i in &merged {
            assert!(
                third_off.gamma[i].abs() < 0.99 * plain.gamma[i].abs(),
                "mode {i}: string 3's coupling ignored ({} vs {})",
                third_off.gamma[i],
                plain.gamma[i]
            );
            assert!(
                first_off.gamma[i] != 0.0,
                "mode {i}: string 1's coupling decoupled the whole merged partial"
            );
            assert!(
                third_long.sigma_int[i] < plain.sigma_int[i],
                "mode {i}: string 3's sustain ignored"
            );
        }
    }

    /// Review (physical cull bound): the culling weights are the bridge coupling and the
    /// phantom slope weight each relative to its key's largest, so they lie in `0..=1` and a
    /// key's strongest radiator weighs 1, with or without phantom slope weights.
    #[test]
    fn cull_weights_are_relative_per_key() {
        let m = model();
        let set = PhysicalCoeffSet::build(&m, 48_000.0, &Settings::default(), None, None, None);
        for k in 0..KEYS {
            let span = set.spans[k].clone();
            let max = span
                .clone()
                .map(|i| set.cull_weight[i])
                .fold(0.0f32, f32::max);
            for i in span.clone() {
                assert!((0.0..=1.0).contains(&set.cull_weight[i]), "key {k}");
                if set.muted[i] {
                    assert_eq!(set.cull_weight[i], 0.0, "key {k}: muted lane");
                }
            }
            if span.clone().any(|i| set.gamma[i] != 0.0) {
                assert_eq!(max, 1.0, "key {k}");
            }
        }
    }

    /// T-068 review regression (GLM F1): direct `StringEdits::set` callers passing zero or
    /// negative factors must never produce non-finite or negative damping / NaN frequencies.
    #[test]
    fn non_positive_string_factors_never_produce_non_finite_or_negative_damping() {
        let m = model();
        for bad in [0.0f32, -0.5, -2.0] {
            let mut edits = StringEdits::default();
            edits.set(60, 0, StringField::Sustain, bad);
            edits.set(60, 0, StringField::Release, bad);
            edits.set(60, 0, StringField::Inharmonicity, bad);
            edits.set(60, 0, StringField::BridgeCoupling, bad);
            edits.set(60, 0, StringField::PolarisationCoupling, bad);
            let set = PhysicalCoeffSet::build(
                &m,
                48_000.0,
                &Settings::default(),
                None,
                None,
                Some(&edits),
            );
            let span = set.spans[39].clone();
            for i in span {
                assert!(
                    set.theta[i].is_finite(),
                    "bad={bad} mode {i}: non-finite theta"
                );
                assert!(
                    set.sigma_int[i].is_finite() && set.sigma_int[i] >= 0.0,
                    "bad={bad} mode {i}: sigma_int={}",
                    set.sigma_int[i]
                );
                assert!(
                    set.sigma_damped[i].is_finite() && set.sigma_damped[i] >= set.sigma_int[i],
                    "bad={bad} mode {i}: sigma_damped={} < sigma_int={}",
                    set.sigma_damped[i],
                    set.sigma_int[i]
                );
                assert!(set.gamma[i].is_finite() && set.gamma[i] >= 0.0);
                assert!(
                    set.a_free[i].is_finite()
                        && set.b_free[i].is_finite()
                        && set.c_free[i].is_finite()
                );
            }
        }
    }

    #[test]
    fn coeff_from_d_f32_clamps_negative_d_without_stalling() {
        let theta = (PI * 0.0001 / 48_000.0).tan();
        let (a, b, c) = coeff_from_d_f32(theta, 1.0 / 48_000.0, -1e-12);
        let tt = (2.0 * theta) as f32;
        assert!(a.is_finite() && b.is_finite() && c.is_finite() && a <= 0.0);
        assert!(1.0 + 2.0 * f64::from(a) - f64::from(tt) * f64::from(b) <= 1.0);
    }
}
