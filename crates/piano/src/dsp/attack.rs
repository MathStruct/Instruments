//! The shared noise filterbank for the parametric attack (T-063) and mechanical noises (T-057).
//! Each voice follows a power envelope in third-octave bands. The same
//! definition as the Julia reference's `Attack` module and `ReferencePiano.render_events`:
//!
//! - one xorshift32 generator per channel and band ([`xorshift32`], seeds [`noise_seed`]),
//!   mapped to a uniform value of unit variance ([`noise_value`]);
//! - per band two identical RBJ band-pass sections (0 dB peak, $Q$ = [`attack_q`]) in transposed
//!   direct form II, `f64`, scaled to unit output power ([`BandFilter`]); bands whose upper edge
//!   reaches 0.45 of the rate are not played;
//! - each channel's and band's power is linear between the
//!   envelope's points `step` apart, with the attack multiplied by $C(n/L)^2$ over the key's hammer contact ($n$ samples
//!   since the strike, $L$ the contact's length, [`super::contact::hann_rise`]; T-065), and the
//!   voice is silent from the last point on; a band's gain is $\sqrt{\sum_\text{voices} p}$,
//!   applied after its filter;
//! - a sample at which no voice sounds advances nothing (no generator, no filter).

use crate::model_file::KEYS;

use super::contact::hann_rise;

/// Third-octave quality factor: $\sqrt{2^{1/3}}/(2^{1/3} - 1)$.
pub fn attack_q() -> f64 {
    let r = 2f64.powf(1.0 / 3.0);
    r.sqrt() / (r - 1.0)
}

/// One step of xorshift32 (13, 17, 5).
#[inline]
pub fn xorshift32(mut x: u32) -> u32 {
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    x
}

/// A generator state as a uniform value of unit variance: $(2x/2^{32} - 1)\sqrt 3$.
#[inline]
pub fn noise_value(x: u32) -> f64 {
    (2.0 * f64::from(x) / 4_294_967_296.0 - 1.0) * 3f64.sqrt()
}

/// The seed of channel `c` and band `b`, both 0-based; never zero.
pub fn noise_seed(c: usize, b: usize) -> u32 {
    let i = (64 * c + b + 1) as u64;
    ((0x9E37_79B9u64 * i + 0x7F4A_7C15) % (1u64 << 32)) as u32 | 1
}

/// Is a band centred on `fc` played at rate `fs`: its upper edge below 0.45 `fs`.
pub fn band_active(fc: f64, fs: f64) -> bool {
    fc * 2f64.powf(1.0 / 6.0) < 0.45 * fs
}

/// Two identical biquad band-pass sections ($b_1 = 0$, $b_2 = -b_0$) and the scale to unit
/// output power.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandFilter {
    b0: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    /// Output scale for unit power from unit-variance white input.
    pub scale: f64,
}

impl BandFilter {
    /// The RBJ band-pass (constant 0 dB peak) at `fc`, its `scale` from the impulse response's
    /// energy, summed until a tenth of a second adds less than 1e-15 of it (at most 20 s).
    pub fn new(fc: f64, fs: f64) -> Self {
        let w = core::f64::consts::TAU * fc / fs;
        let alpha = w.sin() / (2.0 * attack_q());
        let a0 = 1.0 + alpha;
        let mut f = Self {
            b0: alpha / a0,
            b2: -alpha / a0,
            a1: -2.0 * w.cos() / a0,
            a2: (1.0 - alpha) / a0,
            scale: 1.0,
        };
        let mut st = [0.0; 4];
        let (mut e, mut chunk) = (0.0, 0.0);
        let blk = ((fs.round() as i64) / 10).max(1);
        let mut x = 1.0;
        let mut n: i64 = 0;
        while (n as f64) < 20.0 * fs {
            let y = f.step(&mut st, x);
            x = 0.0;
            e += y * y;
            chunk += y * y;
            n += 1;
            if n % blk == 0 {
                if chunk < 1e-15 * e {
                    break;
                }
                chunk = 0.0;
            }
        }
        f.scale = 1.0 / e.sqrt();
        f
    }

    /// One sample through both sections, unscaled; `st` = the two sections' states.
    #[inline]
    pub fn step(&self, st: &mut [f64; 4], x: f64) -> f64 {
        let y = self.b0 * x + st[0];
        st[0] = -self.a1 * y + st[1];
        st[1] = self.b2 * x - self.a2 * y;
        let z = self.b0 * y + st[2];
        st[2] = -self.a1 * z + st[3];
        st[3] = self.b2 * y - self.a2 * z;
        z
    }
}

/// The attack's tables as the engine reads them (format v5 `attack.*`).
#[derive(Debug, Clone, PartialEq)]
pub struct AttackModel {
    /// The sampled keys (MIDI), strictly increasing.
    pub keys: Vec<u8>,
    /// Band centres, Hz.
    pub bands: Vec<f64>,
    /// Time between the envelope's points, s.
    pub step_s: f64,
    /// Points per envelope (T).
    pub points: usize,
    /// Channels (C).
    pub channels: usize,
    /// Layers (V).
    pub layers: usize,
    /// MIDI velocity knots, one per layer, strictly increasing.
    pub velocity_knots: Vec<f64>,
    /// Power in dB, `[V, K', C, B, T]` row-major.
    pub power_db: Vec<f32>,
}

fn key_interp(kn: &[u8], key: f64) -> (usize, usize, f64) {
    if key <= f64::from(kn[0]) {
        (0, 0, 0.0)
    } else if key >= f64::from(kn[kn.len() - 1]) {
        (kn.len() - 1, kn.len() - 1, 0.0)
    } else {
        let jk = kn.iter().rposition(|&x| f64::from(x) <= key).unwrap_or(0);
        let wk = (key - f64::from(kn[jk])) / (f64::from(kn[jk + 1]) - f64::from(kn[jk]));
        (jk, jk + 1, wk)
    }
}

impl AttackModel {
    pub(crate) fn from_model(model: &crate::model_file::PianoModelV8) -> Option<Self> {
        let attack = model.attack()?;
        let shape = attack.power_db().shape();
        let velocities = match attack.velocities() {
            Some(velocities) => velocities,
            None => model.measured()?.velocity_layers(),
        };
        Some(Self {
            keys: attack.keys().data().to_vec(),
            bands: attack
                .band_hz()
                .data()
                .iter()
                .map(|&f| f64::from(f))
                .collect(),
            step_s: model
                .manifest()
                .attack
                .as_ref()
                .map_or(0.01, |spec| spec.step_s),
            points: shape[4],
            channels: shape[2],
            layers: shape[0],
            velocity_knots: velocities.data().iter().map(|&v| f64::from(v)).collect(),
            power_db: attack.power_db().data().to_vec(),
        })
    }

    pub(crate) fn is_valid(&self) -> bool {
        let dimensions = [
            self.layers,
            self.keys.len(),
            self.channels,
            self.bands.len(),
            self.points,
        ];
        self.layers > 0
            && self.velocity_knots.len() == self.layers
            && self.velocity_knots.iter().all(|&v| v > 0.0 && v <= 127.0)
            && self.velocity_knots.windows(2).all(|pair| pair[0] < pair[1])
            && !self.keys.is_empty()
            && self.keys.windows(2).all(|pair| pair[0] < pair[1])
            && !self.bands.is_empty()
            && self.bands.iter().all(|f| f.is_finite() && *f > 0.0)
            && self.bands.windows(2).all(|pair| pair[0] < pair[1])
            && self.points >= 2
            && self.step_s.is_finite()
            && self.step_s > 0.0
            && dimensions.into_iter().try_fold(1usize, usize::checked_mul)
                == Some(self.power_db.len())
            && self
                .power_db
                .iter()
                .all(|&db| db.is_finite() && db <= crate::model_file::MAX_ATTACK_DB)
    }

    fn at(&self, v: usize, k: usize, i: usize) -> f64 {
        let per_key = self.channels * self.bands.len() * self.points;
        f64::from(self.power_db[(v * self.keys.len() + k) * per_key + i])
    }

    /// The power of `[C, B, T]` (row-major, linear) of MIDI `key` at layer weights `(j, w,
    /// below)` (as the excitation's: lower layer, weight of the upper, velocity steps below the
    /// first layer) with `slope_db` per step below it and `offset_db` added; into `out`.
    /// Linear in dB over the keys between the table's keys, held outside, then over the layers.
    pub fn power(
        &self,
        key: f64,
        (j, w, below): (usize, f64, f64),
        slope_db: f64,
        offset_db: f64,
        out: &mut [f64],
    ) {
        let (k0, k1, wk) = key_interp(&self.keys, key);
        let at_key = |v: usize, i: usize| -> f64 {
            if wk == 0.0 {
                self.at(v, k0, i)
            } else {
                (1.0 - wk) * self.at(v, k0, i) + wk * self.at(v, k1, i)
            }
        };
        for (i, o) in out.iter_mut().enumerate() {
            let db = if below < 0.0 {
                at_key(0, i) + slope_db * below
            } else if w > 0.0 {
                (1.0 - w) * at_key(j, i) + w * at_key(j + 1, i)
            } else {
                at_key(j, i)
            };
            *o = db_to_power(db + offset_db);
        }
    }
}

/// Mechanical noise envelopes and trigger settings from format v6.
#[derive(Debug, Clone, PartialEq)]
pub struct NoisesModel {
    pub bands: Vec<f64>,
    pub release_keys: Vec<u8>,
    pub step_s: f64,
    pub channels: usize,
    pub release_points: usize,
    /// Power in dB, `[Kr, C, B, Tr]` row-major.
    pub release_power_db: Vec<f32>,
    pub pedal_down_points: usize,
    /// Power in dB, `[C, B, Tpd]` row-major.
    pub pedal_down_power_db: Vec<f32>,
    pub pedal_up_points: usize,
    /// Power in dB, `[C, B, Tpu]` row-major.
    pub pedal_up_power_db: Vec<f32>,
    pub release_vel_track: f64,
    pub release_hold_decay_db_per_s: f64,
    pub release_max_hold_decay_db: f64,
    pub pedal_breath_rise_s: f64,
}

impl NoisesModel {
    #[inline]
    fn release_dyn_db(&self, velocity: f64, hold_s: f64, level_db: f64) -> f64 {
        let v = (velocity / 127.0).clamp(0.0, 1.0);
        let vt = self.release_vel_track;
        let amp_vel = (1.0 - vt) + vt * v * v;
        let hold_atten =
            (self.release_hold_decay_db_per_s * hold_s).min(self.release_max_hold_decay_db);
        20.0 * amp_vel.max(1e-12).log10() - hold_atten + level_db
    }

    #[inline]
    fn release_key_interp(&self, key: u8) -> (usize, usize, f64) {
        let keys = &self.release_keys;
        let upper = keys.partition_point(|&k| k <= key);
        let lo = upper.saturating_sub(1);
        let hi = upper.min(keys.len() - 1);
        let weight = if hi == lo {
            0.0
        } else {
            f64::from(key - keys[lo]) / f64::from(keys[hi] - keys[lo])
        };
        (lo, hi, weight)
    }

    #[cfg(test)]
    fn release_power(&self, key: u8, velocity: f64, hold_s: f64, level_db: f64, out: &mut [f64]) {
        let dyn_db = self.release_dyn_db(velocity, hold_s, level_db);
        let (lo, hi, weight) = self.release_key_interp(key);
        let stride = out.len();
        for (i, power) in out.iter_mut().enumerate() {
            let a = f64::from(self.release_power_db[lo * stride + i]);
            let b = f64::from(self.release_power_db[hi * stride + i]);
            *power = db_to_power((1.0 - weight) * a + weight * b + dyn_db);
        }
    }
}

#[inline]
fn db_to_power(db: f64) -> f64 {
    (db * (core::f64::consts::LN_10 / 10.0)).exp()
}

const CHUNK: usize = 64;
const _: () = assert!(CHUNK <= u8::MAX as usize);

#[inline]
fn live_samples(n0: i64, nend: f64, max_k: usize) -> usize {
    if max_k == 0 {
        return 0;
    }
    let mut rem = (nend - n0 as f64).ceil().clamp(1.0, max_k as f64) as usize;
    while rem > 1 && ((n0 + rem as i64 - 1) as f64) >= nend {
        rem -= 1;
    }
    while rem < max_k && ((n0 + rem as i64) as f64) < nend {
        rem += 1;
    }
    rem
}

#[derive(Debug, Clone, Copy, Default)]
struct Segment {
    t_start: u8,
    t_end: u8,
    m: usize,
    frac0: f64,
    clamped: bool,
}

#[inline]
fn next_segment(n0: i64, t: usize, live_k: usize, step_n: f64, points: usize) -> Segment {
    let n = n0 + t as i64;
    let u = n as f64 / step_n;
    let max_m = points - 2;
    let m = (u as usize).min(max_m);
    let frac0 = u - m as f64;
    if frac0 >= 1.0 {
        return Segment {
            t_start: t as u8,
            t_end: (t + 1) as u8,
            m,
            frac0: 1.0,
            clamped: true,
        };
    }
    let upper = ((m + 1) as f64 * step_n).ceil();
    let span = (upper - n as f64).clamp(1.0, (live_k - t) as f64) as usize;
    let mut t_end = t + span;
    while t_end > t + 1 {
        let u_prev = (n0 + t_end as i64 - 1) as f64 / step_n;
        if (u_prev as usize).min(max_m) == m && u_prev - m as f64 <= 1.0 {
            break;
        }
        t_end -= 1;
    }
    while t_end < live_k {
        let u_next = (n0 + t_end as i64) as f64 / step_n;
        if (u_next as usize).min(max_m) == m && u_next - m as f64 <= 1.0 {
            t_end += 1;
        } else {
            break;
        }
    }
    Segment {
        t_start: t as u8,
        t_end: t_end as u8,
        m,
        frac0,
        clamped: false,
    }
}

#[derive(Debug, Clone, Copy, Default)]
enum VoiceGroup {
    #[default]
    Attack,
    Release,
    PedalDown,
    PedalUp,
}

#[derive(Debug, Clone, Copy, Default)]
struct SpecialVoice {
    group: VoiceGroup,
    voice: usize,
    n0: i64,
    live_k: usize,
    base_gain: f64,
    gate_idx: Option<usize>,
    segs: [Segment; 2],
    /// 1 or 2 when `0..live_k` fits in at most 2 knot segments; 0 falls back to iterating `next_segment`.
    n_segs: u8,
}

/// Raw `[V, K', C, B, T]` attack dB table for lazy per-knot evaluation without build-time transpose.
#[derive(Debug, Clone)]
struct AttackTable {
    keys: Vec<u8>,
    layers: usize,
    channels: usize,
    nbands: usize,
    points: usize,
    power_db: Vec<f32>,
}

#[derive(Debug, Clone, Copy, Default)]
struct AttackVoiceSpec {
    k0: usize,
    k1: usize,
    wk: f64,
    j: usize,
    w: f64,
    below: f64,
    slope_db: f64,
    offset_db: f64,
}

impl AttackTable {
    fn from_model(model: &AttackModel) -> Self {
        Self {
            keys: model.keys.clone(),
            layers: model.layers,
            channels: model.channels,
            nbands: model.bands.len(),
            points: model.points,
            power_db: model.power_db.clone(),
        }
    }

    #[inline]
    fn spec_for(
        &self,
        key: f64,
        (j, w, below): (usize, f64, f64),
        slope_db: f64,
        offset_db: f64,
    ) -> AttackVoiceSpec {
        let (k0, k1, wk) = key_interp(&self.keys, key);
        AttackVoiceSpec {
            k0,
            k1,
            wk,
            j: j.min(self.layers.saturating_sub(1)),
            w,
            below,
            slope_db,
            offset_db,
        }
    }

    #[inline]
    fn vk_base(&self, v: usize, k: usize) -> usize {
        (v * self.keys.len() + k) * self.channels * self.nbands * self.points
    }

    fn eval_knot(&self, spec: &AttackVoiceSpec, m: usize, orig_bands: &[usize], out: &mut [f64]) {
        let ab = orig_bands.len();
        let ch_stride = self.nbands * self.points;
        let pts = self.points;
        let db = &self.power_db;
        if spec.below < 0.0 {
            let b0 = self.vk_base(0, spec.k0) + m;
            let add_db = spec.slope_db * spec.below + spec.offset_db;
            if spec.wk == 0.0 {
                for c in 0..self.channels {
                    let sc = b0 + c * ch_stride;
                    let dc = c * ab;
                    for (fi, &ob) in orig_bands.iter().enumerate() {
                        out[dc + fi] = db_to_power(f64::from(db[sc + ob * pts]) + add_db);
                    }
                }
            } else {
                let b1 = self.vk_base(0, spec.k1) + m;
                let wk0 = 1.0 - spec.wk;
                for c in 0..self.channels {
                    let sc0 = b0 + c * ch_stride;
                    let sc1 = b1 + c * ch_stride;
                    let dc = c * ab;
                    for (fi, &ob) in orig_bands.iter().enumerate() {
                        let off = ob * pts;
                        let v = wk0 * f64::from(db[sc0 + off]) + spec.wk * f64::from(db[sc1 + off]);
                        out[dc + fi] = db_to_power(v + add_db);
                    }
                }
            }
        } else if spec.w > 0.0 {
            let b00 = self.vk_base(spec.j, spec.k0) + m;
            let b10 = self.vk_base(spec.j + 1, spec.k0) + m;
            let w0 = 1.0 - spec.w;
            if spec.wk == 0.0 {
                for c in 0..self.channels {
                    let s00 = b00 + c * ch_stride;
                    let s10 = b10 + c * ch_stride;
                    let dc = c * ab;
                    for (fi, &ob) in orig_bands.iter().enumerate() {
                        let off = ob * pts;
                        let v = w0 * f64::from(db[s00 + off]) + spec.w * f64::from(db[s10 + off]);
                        out[dc + fi] = db_to_power(v + spec.offset_db);
                    }
                }
            } else {
                let b01 = self.vk_base(spec.j, spec.k1) + m;
                let b11 = self.vk_base(spec.j + 1, spec.k1) + m;
                let wk0 = 1.0 - spec.wk;
                for c in 0..self.channels {
                    let s00 = b00 + c * ch_stride;
                    let s01 = b01 + c * ch_stride;
                    let s10 = b10 + c * ch_stride;
                    let s11 = b11 + c * ch_stride;
                    let dc = c * ab;
                    for (fi, &ob) in orig_bands.iter().enumerate() {
                        let off = ob * pts;
                        let lo =
                            wk0 * f64::from(db[s00 + off]) + spec.wk * f64::from(db[s01 + off]);
                        let hi =
                            wk0 * f64::from(db[s10 + off]) + spec.wk * f64::from(db[s11 + off]);
                        out[dc + fi] = db_to_power(w0 * lo + spec.w * hi + spec.offset_db);
                    }
                }
            }
        } else {
            let b0 = self.vk_base(spec.j, spec.k0) + m;
            if spec.wk == 0.0 {
                for c in 0..self.channels {
                    let sc = b0 + c * ch_stride;
                    let dc = c * ab;
                    for (fi, &ob) in orig_bands.iter().enumerate() {
                        out[dc + fi] = db_to_power(f64::from(db[sc + ob * pts]) + spec.offset_db);
                    }
                }
            } else {
                let b1 = self.vk_base(spec.j, spec.k1) + m;
                let wk0 = 1.0 - spec.wk;
                for c in 0..self.channels {
                    let sc0 = b0 + c * ch_stride;
                    let sc1 = b1 + c * ch_stride;
                    let dc = c * ab;
                    for (fi, &ob) in orig_bands.iter().enumerate() {
                        let off = ob * pts;
                        let v = wk0 * f64::from(db[sc0 + off]) + spec.wk * f64::from(db[sc1 + off]);
                        out[dc + fi] = db_to_power(v + spec.offset_db);
                    }
                }
            }
        }
    }

    #[inline]
    fn eval_knot_row(
        &self,
        spec: &AttackVoiceSpec,
        m: usize,
        row: usize,
        orig_bands: &[usize],
    ) -> f64 {
        let ab = orig_bands.len();
        let c = row / ab;
        let ob = orig_bands[row % ab];
        let local = (c * self.nbands + ob) * self.points + m;
        let at =
            |v: usize, k: usize| -> f64 { f64::from(self.power_db[self.vk_base(v, k) + local]) };
        let at_key = |v: usize| -> f64 {
            if spec.wk == 0.0 {
                at(v, spec.k0)
            } else {
                (1.0 - spec.wk) * at(v, spec.k0) + spec.wk * at(v, spec.k1)
            }
        };
        let db = if spec.below < 0.0 {
            at_key(0) + spec.slope_db * spec.below
        } else if spec.w > 0.0 {
            (1.0 - spec.w) * at_key(spec.j) + spec.w * at_key(spec.j + 1)
        } else {
            at_key(spec.j)
        };
        db_to_power(db + spec.offset_db)
    }
}

/// Raw `[Kr, C, B, Tr]` release dB table for lazy per-knot evaluation (no build-time `exp` burst).
#[derive(Debug, Clone)]
struct ReleaseTable {
    channels: usize,
    nbands: usize,
    points: usize,
    power_db: Vec<f32>,
}

#[derive(Debug, Clone, Copy, Default)]
struct ReleaseVoiceSpec {
    lo: usize,
    hi: usize,
    weight: f64,
    dyn_db: f64,
}

impl ReleaseTable {
    fn from_model(model: &NoisesModel) -> Self {
        Self {
            channels: model.channels,
            nbands: model.bands.len(),
            points: model.release_points,
            power_db: model.release_power_db.clone(),
        }
    }

    fn eval_knot(&self, spec: &ReleaseVoiceSpec, m: usize, orig_bands: &[usize], out: &mut [f64]) {
        let ab = orig_bands.len();
        let ch_stride = self.nbands * self.points;
        let key_stride = self.channels * ch_stride;
        let pts = self.points;
        let db = &self.power_db;
        let lo_base = spec.lo * key_stride + m;
        if spec.weight == 0.0 {
            for c in 0..self.channels {
                let sc = lo_base + c * ch_stride;
                let dc = c * ab;
                for (fi, &ob) in orig_bands.iter().enumerate() {
                    out[dc + fi] = db_to_power(f64::from(db[sc + ob * pts]) + spec.dyn_db);
                }
            }
        } else {
            let hi_base = spec.hi * key_stride + m;
            let w0 = 1.0 - spec.weight;
            for c in 0..self.channels {
                let sc0 = lo_base + c * ch_stride;
                let sc1 = hi_base + c * ch_stride;
                let dc = c * ab;
                for (fi, &ob) in orig_bands.iter().enumerate() {
                    let off = ob * pts;
                    let v = w0 * f64::from(db[sc0 + off]) + spec.weight * f64::from(db[sc1 + off]);
                    out[dc + fi] = db_to_power(v + spec.dyn_db);
                }
            }
        }
    }

    #[inline]
    fn eval_knot_row(
        &self,
        spec: &ReleaseVoiceSpec,
        m: usize,
        row: usize,
        orig_bands: &[usize],
    ) -> f64 {
        let ab = orig_bands.len();
        let c = row / ab;
        let ob = orig_bands[row % ab];
        let key_stride = self.channels * self.nbands * self.points;
        let local = (c * self.nbands + ob) * self.points + m;
        let a = f64::from(self.power_db[spec.lo * key_stride + local]);
        let b = f64::from(self.power_db[spec.hi * key_stride + local]);
        db_to_power((1.0 - spec.weight) * a + spec.weight * b + spec.dyn_db)
    }
}

/// Release voices with a 3-slot ring cache `[KEYS, 3, active_rows]` populated lazily per knot.
#[derive(Debug, Clone)]
struct ReleaseVoices {
    n: [i64; KEYS],
    points: usize,
    active_rows: usize,
    step_n: f64,
    nend: f64,
    live: [usize; KEYS],
    live_count: usize,
    cache: Vec<f64>,
    cached_lo: [usize; KEYS],
    cached_len: [u8; KEYS],
    specs: [ReleaseVoiceSpec; KEYS],
    table: Option<ReleaseTable>,
}

impl ReleaseVoices {
    fn new(noises: Option<&NoisesModel>, active_rows: usize, fs: f64) -> Self {
        let points = noises.map_or(0, |n| n.release_points);
        let step_n = noises.map_or(1.0, |n| n.step_s * fs);
        Self {
            n: [-1; KEYS],
            points,
            active_rows,
            step_n,
            nend: (points as f64 - 1.0) * step_n,
            live: [0; KEYS],
            live_count: 0,
            cache: vec![0.0; KEYS * 3 * active_rows],
            cached_lo: [usize::MAX; KEYS],
            cached_len: [0; KEYS],
            specs: [ReleaseVoiceSpec::default(); KEYS],
            table: noises.map(ReleaseTable::from_model),
        }
    }

    fn start(&mut self, model: &NoisesModel, k: usize, velocity: f64, hold_s: f64, level_db: f64) {
        if self.points < 2 || self.table.is_none() {
            return;
        }
        let midi = crate::model_file::FIRST_MIDI + k as u8;
        let (lo, hi, weight) = model.release_key_interp(midi);
        let dyn_db = model.release_dyn_db(velocity, hold_s, level_db);
        self.specs[k] = ReleaseVoiceSpec {
            lo,
            hi,
            weight,
            dyn_db,
        };
        self.cached_lo[k] = usize::MAX;
        self.cached_len[k] = 0;
        self.n[k] = 0;
    }

    fn ensure_knots(&mut self, k: usize, m_lo: usize, m_hi: usize, orig_bands: &[usize]) {
        debug_assert!(m_lo <= m_hi && m_hi < self.points && m_hi - m_lo < 3);
        let old_lo = self.cached_lo[k];
        let old_len = self.cached_len[k] as usize;
        if old_len > 0 && m_lo >= old_lo && m_hi < old_lo + old_len {
            return;
        }
        if self.active_rows > 0
            && let Some(table) = &self.table
        {
            for m in m_lo..=m_hi {
                if old_len > 0 && m >= old_lo && m < old_lo + old_len {
                    continue;
                }
                let base = (k * 3 + (m % 3)) * self.active_rows;
                table.eval_knot(
                    &self.specs[k],
                    m,
                    orig_bands,
                    &mut self.cache[base..base + self.active_rows],
                );
            }
        }
        self.cached_lo[k] = m_lo;
        self.cached_len[k] = (m_hi - m_lo + 1) as u8;
    }

    #[inline]
    fn cached_knot_slice(&self, k: usize, m: usize) -> &[f64] {
        let base = (k * 3 + (m % 3)) * self.active_rows;
        &self.cache[base..base + self.active_rows]
    }

    #[inline]
    fn cached_knot_row(&self, k: usize, m: usize, row: usize) -> f64 {
        self.cache[(k * 3 + (m % 3)) * self.active_rows + row]
    }

    #[inline]
    fn eval_uncached_row(&self, k: usize, m: usize, row: usize, orig_bands: &[usize]) -> f64 {
        self.table
            .as_ref()
            .map_or(0.0, |t| t.eval_knot_row(&self.specs[k], m, row, orig_bands))
    }

    fn collect_live(&mut self) {
        self.live_count = 0;
        for (i, &n) in self.n.iter().enumerate() {
            if n >= 0 {
                self.live[self.live_count] = i;
                self.live_count += 1;
            }
        }
    }

    fn is_active(&self) -> bool {
        self.n.iter().any(|&n| n >= 0)
    }

    fn max_live(&self, max_k: usize) -> usize {
        let mut best = 0;
        for &i in &self.live[..self.live_count] {
            best = best.max(live_samples(self.n[i], self.nend, max_k));
            if best == max_k {
                break;
            }
        }
        best
    }

    fn advance_by(&mut self, k: usize) {
        let count = self.live_count;
        self.live_count = 0;
        let k_i64 = k as i64;
        for j in 0..count {
            let i = self.live[j];
            let next = self.n[i] + k_i64;
            if (next as f64) >= self.nend {
                self.n[i] = -1;
            } else {
                self.n[i] = next;
                self.live[self.live_count] = i;
                self.live_count += 1;
            }
        }
    }
}

/// Precomputed envelopes stored in `[voice][point][active_row]` order for cache-local reads.
#[derive(Debug, Clone)]
struct Voices<const N: usize> {
    n: [i64; N],
    /// `[N, points, active_rows]` row-major.
    powers: Vec<f64>,
    points: usize,
    active_rows: usize,
    step_n: f64,
    nend: f64,
    gain: [f64; N],
    /// In voice order. Compacted as envelopes end, between chunk calculations.
    live: [usize; N],
    live_count: usize,
}

impl<const N: usize> Voices<N> {
    fn new(active_rows: usize, points: usize, step_n: f64) -> Self {
        Self {
            n: [-1; N],
            powers: vec![0.0; N * points * active_rows],
            points,
            active_rows,
            step_n,
            nend: (points as f64 - 1.0) * step_n,
            gain: [1.0; N],
            live: [0; N],
            live_count: 0,
        }
    }

    #[inline]
    fn knot_slice(&self, voice: usize, m: usize) -> &[f64] {
        let base = (voice * self.points + m) * self.active_rows;
        &self.powers[base..base + self.active_rows]
    }

    #[inline]
    fn knot_row(&self, voice: usize, m: usize, row: usize) -> f64 {
        self.powers[(voice * self.points + m) * self.active_rows + row]
    }

    fn collect_live(&mut self) {
        self.live_count = 0;
        for (i, &n) in self.n.iter().enumerate() {
            if n >= 0 {
                self.live[self.live_count] = i;
                self.live_count += 1;
            }
        }
    }

    fn is_active(&self) -> bool {
        self.n.iter().any(|&n| n >= 0)
    }

    fn max_live(&self, max_k: usize) -> usize {
        let mut best = 0;
        for &i in &self.live[..self.live_count] {
            best = best.max(live_samples(self.n[i], self.nend, max_k));
            if best == max_k {
                break;
            }
        }
        best
    }

    fn advance_by(&mut self, k: usize) {
        let count = self.live_count;
        self.live_count = 0;
        let k_i64 = k as i64;
        for j in 0..count {
            let i = self.live[j];
            let next = self.n[i] + k_i64;
            if (next as f64) >= self.nend {
                self.n[i] = -1;
            } else {
                self.n[i] = next;
                self.live[self.live_count] = i;
                self.live_count += 1;
            }
        }
    }
}

/// Attack voices with a 3-slot ring cache `[KEYS, 3, active_rows]` populated lazily per knot.
#[derive(Debug, Clone)]
struct AttackVoices {
    n: [i64; KEYS],
    len: [f64; KEYS],
    points: usize,
    active_rows: usize,
    step_n: f64,
    nend: f64,
    live: [usize; KEYS],
    live_count: usize,
    /// 3-slot knot ring per voice: slot `m % 3` holds knot `m` for `m in cached_lo..cached_lo+cached_len`.
    cache: Vec<f64>,
    cached_lo: [usize; KEYS],
    cached_len: [u8; KEYS],
    specs: [AttackVoiceSpec; KEYS],
    manual: [bool; KEYS],
    /// Optional `[KEYS, C, B, T]` buffer allocated only when `AttackBank::powers_mut` is called.
    manual_powers: Option<Vec<f64>>,
    manual_stride: usize,
    table: Option<AttackTable>,
}

impl AttackVoices {
    fn new(
        attack: Option<&AttackModel>,
        orig_bands: &[usize],
        channels: usize,
        nbands: usize,
        fs: f64,
    ) -> Self {
        let points = attack.map_or(0, |a| a.points);
        let step_n = attack.map_or(1.0, |a| a.step_s * fs);
        let active_rows = channels * orig_bands.len();
        let manual_stride = channels * nbands * points;
        Self {
            n: [-1; KEYS],
            len: [0.0; KEYS],
            points,
            active_rows,
            step_n,
            nend: (points as f64 - 1.0) * step_n,
            live: [0; KEYS],
            live_count: 0,
            cache: vec![0.0; KEYS * 3 * active_rows],
            cached_lo: [usize::MAX; KEYS],
            cached_len: [0; KEYS],
            specs: [AttackVoiceSpec::default(); KEYS],
            manual: [false; KEYS],
            manual_powers: None,
            manual_stride,
            table: attack.map(AttackTable::from_model),
        }
    }

    fn powers_mut(&mut self, k: usize) -> &mut [f64] {
        let stride = self.manual_stride;
        let buf = self
            .manual_powers
            .get_or_insert_with(|| vec![0.0; KEYS * stride]);
        &mut buf[k * stride..(k + 1) * stride]
    }

    fn start_manual(&mut self, k: usize, len: f64) {
        self.manual[k] = true;
        self.cached_lo[k] = usize::MAX;
        self.cached_len[k] = 0;
        self.n[k] = 0;
        self.len[k] = len;
    }

    fn start_lazy(
        &mut self,
        k: usize,
        key: f64,
        weights: (usize, f64, f64),
        slope_db: f64,
        offset_db: f64,
        len: f64,
    ) {
        let Some(table) = &self.table else {
            return;
        };
        if self.points < 2 {
            return;
        }
        self.specs[k] = table.spec_for(key, weights, slope_db, offset_db);
        self.manual[k] = false;
        self.cached_lo[k] = usize::MAX;
        self.cached_len[k] = 0;
        self.n[k] = 0;
        self.len[k] = len;
    }

    fn ensure_knots(
        &mut self,
        k: usize,
        m_lo: usize,
        m_hi: usize,
        orig_bands: &[usize],
        channels: usize,
        nbands: usize,
    ) {
        debug_assert!(m_lo <= m_hi && m_hi < self.points && m_hi - m_lo < 3);
        let old_lo = self.cached_lo[k];
        let old_len = self.cached_len[k] as usize;
        if old_len > 0 && m_lo >= old_lo && m_hi < old_lo + old_len {
            return;
        }
        if self.active_rows > 0 {
            let ab = orig_bands.len();
            for m in m_lo..=m_hi {
                if old_len > 0 && m >= old_lo && m < old_lo + old_len {
                    continue;
                }
                let base = (k * 3 + (m % 3)) * self.active_rows;
                let dst = &mut self.cache[base..base + self.active_rows];
                if self.manual[k] {
                    if let Some(mp) = &self.manual_powers {
                        let v_base = k * self.manual_stride + m;
                        for c in 0..channels {
                            let row_off = c * nbands;
                            let dst_off = c * ab;
                            for (fi, &orig_b) in orig_bands.iter().enumerate() {
                                dst[dst_off + fi] = mp[v_base + (row_off + orig_b) * self.points];
                            }
                        }
                    } else {
                        dst.fill(0.0);
                    }
                } else if let Some(table) = &self.table {
                    table.eval_knot(&self.specs[k], m, orig_bands, dst);
                }
            }
        }
        self.cached_lo[k] = m_lo;
        self.cached_len[k] = (m_hi - m_lo + 1) as u8;
    }

    #[inline]
    fn cached_knot_slice(&self, k: usize, m: usize) -> &[f64] {
        let base = (k * 3 + (m % 3)) * self.active_rows;
        &self.cache[base..base + self.active_rows]
    }

    #[inline]
    fn cached_knot_row(&self, k: usize, m: usize, row: usize) -> f64 {
        self.cache[(k * 3 + (m % 3)) * self.active_rows + row]
    }

    #[inline]
    fn eval_uncached_row(
        &self,
        k: usize,
        m: usize,
        row: usize,
        orig_bands: &[usize],
        nbands: usize,
    ) -> f64 {
        if self.manual[k] {
            let Some(mp) = &self.manual_powers else {
                return 0.0;
            };
            let ab = orig_bands.len();
            let c = row / ab;
            let orig_b = orig_bands[row % ab];
            mp[k * self.manual_stride + (c * nbands + orig_b) * self.points + m]
        } else if let Some(table) = &self.table {
            table.eval_knot_row(&self.specs[k], m, row, orig_bands)
        } else {
            0.0
        }
    }

    fn collect_live(&mut self) {
        self.live_count = 0;
        for (i, &n) in self.n.iter().enumerate() {
            if n >= 0 {
                self.live[self.live_count] = i;
                self.live_count += 1;
            }
        }
    }

    fn is_active(&self) -> bool {
        self.n.iter().any(|&n| n >= 0)
    }

    fn max_live(&self, max_k: usize) -> usize {
        let mut best = 0;
        for &i in &self.live[..self.live_count] {
            best = best.max(live_samples(self.n[i], self.nend, max_k));
            if best == max_k {
                break;
            }
        }
        best
    }

    fn advance_by(&mut self, k: usize) {
        let count = self.live_count;
        self.live_count = 0;
        let k_i64 = k as i64;
        for j in 0..count {
            let i = self.live[j];
            let next = self.n[i] + k_i64;
            if (next as f64) >= self.nend {
                self.n[i] = -1;
            } else {
                self.n[i] = next;
                self.live[self.live_count] = i;
                self.live_count += 1;
            }
        }
    }
}

#[inline]
fn accumulate_linear_slice(
    p_lo: &[f64],
    p_hi: &[f64],
    frac0: f64,
    base_gain: f64,
    inv_step: f64,
    p0: &mut [f64],
    dp: &mut [f64],
) {
    let w0 = base_gain * (1.0 - frac0);
    let w1 = base_gain * frac0;
    let d_scale = base_gain * inv_step;
    for (((p0_dst, dp_dst), &lo), &hi) in p0.iter_mut().zip(dp).zip(p_lo).zip(p_hi) {
        *p0_dst += w0 * lo + w1 * hi;
        *dp_dst += d_scale * (hi - lo);
    }
}

#[inline]
fn add_segment_values(
    p_lo: f64,
    p_hi: f64,
    seg: Segment,
    base_gain: f64,
    inv_step: f64,
    gate: Option<&[f64]>,
    pw: &mut [f64],
) {
    let t_start = seg.t_start as usize;
    let t_end = seg.t_end as usize;
    if seg.clamped {
        let val = base_gain * p_hi;
        match gate {
            Some(g) => pw[t_start] += g[t_start] * val,
            None => pw[t_start] += val,
        }
        return;
    }
    let a = (base_gain * (1.0 - seg.frac0)) * p_lo + (base_gain * seg.frac0) * p_hi;
    let b = (base_gain * inv_step) * (p_hi - p_lo);
    match gate {
        Some(g) => {
            for dt in 0..(t_end - t_start) {
                let idx = t_start + dt;
                pw[idx] += g[idx] * (a + dt as f64 * b);
            }
        }
        None => {
            for dt in 0..(t_end - t_start) {
                pw[t_start + dt] += a + dt as f64 * b;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_special(
    group: VoiceGroup,
    voice: usize,
    n0: i64,
    live_k: usize,
    base_gain: f64,
    gate_idx: Option<usize>,
    step_n: f64,
    points: usize,
) -> SpecialVoice {
    let mut segs = [Segment::default(); 2];
    let s0 = next_segment(n0, 0, live_k, step_n, points);
    segs[0] = s0;
    let n_segs = if s0.t_end as usize == live_k {
        1
    } else {
        let s1 = next_segment(n0, s0.t_end as usize, live_k, step_n, points);
        segs[1] = s1;
        if s1.t_end as usize == live_k { 2 } else { 0 }
    };
    SpecialVoice {
        group,
        voice,
        n0,
        live_k,
        base_gain,
        gate_idx,
        segs,
        n_segs,
    }
}

#[repr(align(64))]
struct LaneBuf([f64; 16]);

struct SpecialCtx<'a> {
    nbands: usize,
    orig_bands: &'a [usize],
    attack: &'a AttackVoices,
    release: &'a ReleaseVoices,
    pedal_down: &'a Voices<1>,
    pedal_up: &'a Voices<1>,
    gates: &'a [[f64; CHUNK]],
}

struct FilterChunk<'a> {
    channels: usize,
    active_bands: usize,
    b0: &'a [f64],
    b2: &'a [f64],
    neg_a1: &'a [f64],
    neg_a2: &'a [f64],
    scale: &'a [f64],
    st0: &'a mut [f64],
    st1: &'a mut [f64],
    st2: &'a mut [f64],
    st3: &'a mut [f64],
    rng: &'a mut [u32],
    p0: &'a [f64],
    dp: &'a [f64],
    ctx: SpecialCtx<'a>,
    specials: &'a [SpecialVoice],
    left: &'a mut [f32],
    right: &'a mut [f32],
}

impl SpecialCtx<'_> {
    #[inline]
    fn add_special_row(&self, spec: &SpecialVoice, row: usize, pw: &mut [f64]) {
        let gate = spec.gate_idx.map(|g| &self.gates[g][..spec.live_k]);
        match spec.group {
            VoiceGroup::Attack => {
                let step_n = self.attack.step_n;
                let inv_step = 1.0 / step_n;
                if spec.n_segs > 0 {
                    for seg in &spec.segs[..spec.n_segs as usize] {
                        let p_lo = self.attack.cached_knot_row(spec.voice, seg.m, row);
                        let p_hi = self.attack.cached_knot_row(spec.voice, seg.m + 1, row);
                        add_segment_values(p_lo, p_hi, *seg, spec.base_gain, inv_step, gate, pw);
                    }
                } else {
                    let mut t = 0;
                    while t < spec.live_k {
                        let seg = next_segment(spec.n0, t, spec.live_k, step_n, self.attack.points);
                        let p_lo = self.attack.eval_uncached_row(
                            spec.voice,
                            seg.m,
                            row,
                            self.orig_bands,
                            self.nbands,
                        );
                        let p_hi = self.attack.eval_uncached_row(
                            spec.voice,
                            seg.m + 1,
                            row,
                            self.orig_bands,
                            self.nbands,
                        );
                        add_segment_values(p_lo, p_hi, seg, spec.base_gain, inv_step, gate, pw);
                        t = seg.t_end as usize;
                    }
                }
            }
            VoiceGroup::Release => {
                let step_n = self.release.step_n;
                let inv_step = 1.0 / step_n;
                if spec.n_segs > 0 {
                    for seg in &spec.segs[..spec.n_segs as usize] {
                        let p_lo = self.release.cached_knot_row(spec.voice, seg.m, row);
                        let p_hi = self.release.cached_knot_row(spec.voice, seg.m + 1, row);
                        add_segment_values(p_lo, p_hi, *seg, spec.base_gain, inv_step, gate, pw);
                    }
                } else {
                    let mut t = 0;
                    while t < spec.live_k {
                        let seg =
                            next_segment(spec.n0, t, spec.live_k, step_n, self.release.points);
                        let p_lo =
                            self.release
                                .eval_uncached_row(spec.voice, seg.m, row, self.orig_bands);
                        let p_hi = self.release.eval_uncached_row(
                            spec.voice,
                            seg.m + 1,
                            row,
                            self.orig_bands,
                        );
                        add_segment_values(p_lo, p_hi, seg, spec.base_gain, inv_step, gate, pw);
                        t = seg.t_end as usize;
                    }
                }
            }
            VoiceGroup::PedalDown => {
                self.add_precomputed_special(self.pedal_down, spec, row, gate, pw)
            }
            VoiceGroup::PedalUp => self.add_precomputed_special(self.pedal_up, spec, row, gate, pw),
        }
    }

    #[inline]
    fn add_precomputed_special<const N: usize>(
        &self,
        voices: &Voices<N>,
        spec: &SpecialVoice,
        row: usize,
        gate: Option<&[f64]>,
        pw: &mut [f64],
    ) {
        let inv_step = 1.0 / voices.step_n;
        if spec.n_segs > 0 {
            for seg in &spec.segs[..spec.n_segs as usize] {
                let p_lo = voices.knot_row(spec.voice, seg.m, row);
                let p_hi = voices.knot_row(spec.voice, seg.m + 1, row);
                add_segment_values(p_lo, p_hi, *seg, spec.base_gain, inv_step, gate, pw);
            }
        } else {
            let mut t = 0;
            while t < spec.live_k {
                let seg = next_segment(spec.n0, t, spec.live_k, voices.step_n, voices.points);
                let p_lo = voices.knot_row(spec.voice, seg.m, row);
                let p_hi = voices.knot_row(spec.voice, seg.m + 1, row);
                add_segment_values(p_lo, p_hi, seg, spec.base_gain, inv_step, gate, pw);
                t = seg.t_end as usize;
            }
        }
    }
}

impl pulp::WithSimd for FilterChunk<'_> {
    type Output = ();

    #[inline(always)]
    fn with_simd<S: pulp::Simd>(self, simd: S) -> Self::Output {
        let k = self.left.len();
        let ab = self.active_bands;
        if ab == 0 {
            return;
        }
        let lanes = core::mem::size_of::<S::f64s>() / core::mem::size_of::<f64>();
        debug_assert!(lanes <= 16);
        let zero = simd.splat_f64s(0.0);
        let one = simd.splat_f64s(1.0);
        let inv_2p31 = simd.splat_f64s(2.0 / 4_294_967_296.0);
        let sqrt3 = simd.splat_f64s(3f64.sqrt());

        let (b0_v, b0_t) = S::as_simd_f64s(self.b0);
        let (b2_v, b2_t) = S::as_simd_f64s(self.b2);
        let (na1_v, na1_t) = S::as_simd_f64s(self.neg_a1);
        let (na2_v, na2_t) = S::as_simd_f64s(self.neg_a2);
        let (sc_v, sc_t) = S::as_simd_f64s(self.scale);
        let n_simd = b0_v.len();
        let tail_start = n_simd * lanes;
        let has_specials = !self.specials.is_empty();

        for c in 0..self.channels {
            let row_off = c * ab;
            let mut acc_vec = [zero; CHUNK];
            let mut acc_tail = [0.0f64; CHUNK];

            let (st0_v, st0_t) = S::as_mut_simd_f64s(&mut self.st0[row_off..row_off + ab]);
            let (st1_v, st1_t) = S::as_mut_simd_f64s(&mut self.st1[row_off..row_off + ab]);
            let (st2_v, st2_t) = S::as_mut_simd_f64s(&mut self.st2[row_off..row_off + ab]);
            let (st3_v, st3_t) = S::as_mut_simd_f64s(&mut self.st3[row_off..row_off + ab]);
            let (p0_v, p0_t) = S::as_simd_f64s(&self.p0[row_off..row_off + ab]);
            let (dp_v, dp_t) = S::as_simd_f64s(&self.dp[row_off..row_off + ab]);
            let ch_rng = &mut self.rng[row_off..row_off + ab];

            for g in 0..n_simd {
                let base = g * lanes;
                let b0 = b0_v[g];
                let b2 = b2_v[g];
                let na1 = na1_v[g];
                let na2 = na2_v[g];
                let sc = sc_v[g];
                let mut s0 = st0_v[g];
                let mut s1 = st1_v[g];
                let mut s2 = st2_v[g];
                let mut s3 = st3_v[g];
                let rng_chunk = &mut ch_rng[base..base + lanes];

                if !has_specials {
                    let p0 = p0_v[g];
                    let dp = dp_v[g];
                    let mut tf = zero;
                    for acc in &mut acc_vec[..k] {
                        let mut x_buf = LaneBuf([0.0; 16]);
                        for l in 0..lanes {
                            let r = xorshift32(rng_chunk[l]);
                            rng_chunk[l] = r;
                            x_buf.0[l] = f64::from(r);
                        }
                        let xf = S::as_simd_f64s(&x_buf.0[..lanes]).0[0];
                        let x =
                            simd.mul_f64s(simd.sub_f64s(simd.mul_f64s(xf, inv_2p31), one), sqrt3);
                        let y = simd.mul_add_e_f64s(b0, x, s0);
                        s0 = simd.mul_add_e_f64s(na1, y, s1);
                        s1 = simd.mul_add_e_f64s(b2, x, simd.mul_f64s(na2, y));
                        let z = simd.mul_add_e_f64s(b0, y, s2);
                        s2 = simd.mul_add_e_f64s(na1, z, s3);
                        s3 = simd.mul_add_e_f64s(b2, y, simd.mul_f64s(na2, z));
                        let pw = simd.mul_add_e_f64s(tf, dp, p0);
                        let amp = simd.sqrt_f64s(simd.max_f64s(pw, zero));
                        *acc = simd.mul_add_e_f64s(simd.mul_f64s(amp, sc), z, *acc);
                        tf = simd.add_f64s(tf, one);
                    }
                } else {
                    let mut pw_lanes = [[0.0f64; CHUNK]; 16];
                    for (l, lane_pw) in pw_lanes[..lanes].iter_mut().enumerate() {
                        let row = row_off + base + l;
                        let p0_s = self.p0[row];
                        let dp_s = self.dp[row];
                        for (t, dst) in lane_pw[..k].iter_mut().enumerate() {
                            *dst = p0_s + t as f64 * dp_s;
                        }
                        for spec in self.specials {
                            self.ctx.add_special_row(spec, row, &mut lane_pw[..k]);
                        }
                    }
                    for (t, acc) in acc_vec[..k].iter_mut().enumerate() {
                        let mut x_buf = LaneBuf([0.0; 16]);
                        let mut pw_buf = LaneBuf([0.0; 16]);
                        for l in 0..lanes {
                            let r = xorshift32(rng_chunk[l]);
                            rng_chunk[l] = r;
                            x_buf.0[l] = f64::from(r);
                            pw_buf.0[l] = pw_lanes[l][t];
                        }
                        let xf = S::as_simd_f64s(&x_buf.0[..lanes]).0[0];
                        let x =
                            simd.mul_f64s(simd.sub_f64s(simd.mul_f64s(xf, inv_2p31), one), sqrt3);
                        let y = simd.mul_add_e_f64s(b0, x, s0);
                        s0 = simd.mul_add_e_f64s(na1, y, s1);
                        s1 = simd.mul_add_e_f64s(b2, x, simd.mul_f64s(na2, y));
                        let z = simd.mul_add_e_f64s(b0, y, s2);
                        s2 = simd.mul_add_e_f64s(na1, z, s3);
                        s3 = simd.mul_add_e_f64s(b2, y, simd.mul_f64s(na2, z));
                        let pw = S::as_simd_f64s(&pw_buf.0[..lanes]).0[0];
                        let amp = simd.sqrt_f64s(simd.max_f64s(pw, zero));
                        *acc = simd.mul_add_e_f64s(simd.mul_f64s(amp, sc), z, *acc);
                    }
                }

                st0_v[g] = s0;
                st1_v[g] = s1;
                st2_v[g] = s2;
                st3_v[g] = s3;
            }

            for ti in 0..b0_t.len() {
                let b_idx = tail_start + ti;
                let row = row_off + b_idx;
                let b0 = b0_t[ti];
                let b2 = b2_t[ti];
                let na1 = na1_t[ti];
                let na2 = na2_t[ti];
                let sc = sc_t[ti];
                let mut s0 = st0_t[ti];
                let mut s1 = st1_t[ti];
                let mut s2 = st2_t[ti];
                let mut s3 = st3_t[ti];
                let mut rng = ch_rng[b_idx];
                let mut pw = [0.0f64; CHUNK];
                let (p0_s, dp_s) = (p0_t[ti], dp_t[ti]);
                for (t, dst) in pw[..k].iter_mut().enumerate() {
                    *dst = p0_s + t as f64 * dp_s;
                }
                for spec in self.specials {
                    self.ctx.add_special_row(spec, row, &mut pw[..k]);
                }
                for t in 0..k {
                    rng = xorshift32(rng);
                    let x = noise_value(rng);
                    let y = b0 * x + s0;
                    s0 = na1 * y + s1;
                    s1 = b2 * x + na2 * y;
                    let z = b0 * y + s2;
                    s2 = na1 * z + s3;
                    s3 = b2 * y + na2 * z;
                    acc_tail[t] += pw[t].max(0.0).sqrt() * sc * z;
                }
                st0_t[ti] = s0;
                st1_t[ti] = s1;
                st2_t[ti] = s2;
                st3_t[ti] = s3;
                ch_rng[b_idx] = rng;
            }

            if c == 0 {
                for t in 0..k {
                    self.left[t] += (simd.reduce_sum_f64s(acc_vec[t]) + acc_tail[t]) as f32;
                }
            }
            if c == self.channels - 1 {
                for t in 0..k {
                    self.right[t] += (simd.reduce_sum_f64s(acc_vec[t]) + acc_tail[t]) as f32;
                }
            }
        }
    }
}

/// Shared parametric attack and mechanical noise filterbank at one sample rate.
/// Voice buffers, filters and generator state are allocated during preparation.
#[derive(Debug, Clone)]
pub struct AttackBank {
    // When the strike uses a different band grid, its filters and RNG are independent.
    separate_attack: Option<Box<Self>>,
    attack: AttackVoices,
    release: ReleaseVoices,
    pedal_down: Voices<1>,
    pedal_up: Voices<1>,
    channels: usize,
    nbands: usize,
    /// Original band indices for the active filters (for RNG seeds and `powers_mut` transposes).
    orig_bands: Vec<usize>,
    /// Filter coefficients in SoA layout of length `orig_bands.len()`.
    b0: Vec<f64>,
    b2: Vec<f64>,
    neg_a1: Vec<f64>,
    neg_a2: Vec<f64>,
    scale: Vec<f64>,
    /// Filter states and RNG in SoA layout of length `channels * orig_bands.len()`.
    st0: Vec<f64>,
    st1: Vec<f64>,
    st2: Vec<f64>,
    st3: Vec<f64>,
    rng: Vec<u32>,
    arch: pulp::Arch,
    // Pre-allocated chunk scratch buffers (never resized in `process`).
    p0: Vec<f64>,
    dp: Vec<f64>,
    gates: Vec<[f64; CHUNK]>,
    specials: Vec<SpecialVoice>,
}

impl AttackBank {
    /// Prepares a bank when the model includes at least one set of noise tables.
    pub fn new(
        attack: Option<&AttackModel>,
        noises: Option<&NoisesModel>,
        fs: f64,
    ) -> Option<Self> {
        let (attack, separate_attack) = match (attack, noises) {
            (Some(a), Some(n)) if a.bands != n.bands || a.channels != n.channels => {
                (None, Self::new(Some(a), None, fs).map(Box::new))
            }
            _ => (attack, None),
        };
        let (bands, channels) = attack
            .map(|a| (&a.bands, a.channels))
            .or_else(|| noises.map(|n| (&n.bands, n.channels)))?;
        let nbands = bands.len();
        let mut orig_bands = Vec::new();
        let (mut b0, mut b2, mut neg_a1, mut neg_a2, mut scale) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (i, &fc) in bands.iter().enumerate() {
            if band_active(fc, fs) {
                let f = BandFilter::new(fc, fs);
                orig_bands.push(i);
                b0.push(f.b0);
                b2.push(f.b2);
                neg_a1.push(-f.a1);
                neg_a2.push(-f.a2);
                scale.push(f.scale);
            }
        }
        let active_bands = orig_bands.len();
        let active_rows = channels * active_bands;
        let noise_step = noises.map_or(1.0, |n| n.step_s * fs);
        let mut bank = Self {
            separate_attack,
            attack: AttackVoices::new(attack, &orig_bands, channels, nbands, fs),
            release: ReleaseVoices::new(noises, active_rows, fs),
            pedal_down: Voices::new(
                active_rows,
                noises.map_or(0, |n| n.pedal_down_points),
                noise_step,
            ),
            pedal_up: Voices::new(
                active_rows,
                noises.map_or(0, |n| n.pedal_up_points),
                noise_step,
            ),
            channels,
            nbands,
            orig_bands,
            b0,
            b2,
            neg_a1,
            neg_a2,
            scale,
            st0: vec![0.0; active_rows],
            st1: vec![0.0; active_rows],
            st2: vec![0.0; active_rows],
            st3: vec![0.0; active_rows],
            rng: vec![0; active_rows],
            arch: pulp::Arch::new(),
            p0: vec![0.0; active_rows],
            dp: vec![0.0; active_rows],
            gates: vec![[0.0; CHUNK]; KEYS],
            specials: vec![SpecialVoice::default(); 2 * KEYS + 2],
        };
        if let Some(n) = noises {
            let ab = bank.orig_bands.len();
            for (voice, db, pts) in [
                (
                    &mut bank.pedal_down,
                    &n.pedal_down_power_db,
                    n.pedal_down_points,
                ),
                (&mut bank.pedal_up, &n.pedal_up_power_db, n.pedal_up_points),
            ] {
                for m in 0..pts {
                    let dst_base = m * active_rows;
                    for c in 0..channels {
                        let src_c = c * nbands * pts;
                        let dst_c = dst_base + c * ab;
                        for (fi, &orig_b) in bank.orig_bands.iter().enumerate() {
                            voice.powers[dst_c + fi] =
                                db_to_power(f64::from(db[src_c + orig_b * pts + m]));
                        }
                    }
                }
            }
        }
        bank.silence();
        Some(bank)
    }

    /// Key `k`'s attack buffer `[C, B, T]`, to fill before starting the attack via [`Self::start`].
    /// Allocates the manual power buffer on first call (not real-time safe on first use; the
    /// engine uses `start_attack` on the audio thread).
    pub fn powers_mut(&mut self, k: usize) -> &mut [f64] {
        if let Some(bank) = &mut self.separate_attack {
            bank.powers_mut(k)
        } else {
            self.attack.powers_mut(k)
        }
    }

    /// Starts key `k`'s attack from [`Self::powers_mut`], rising over a hammer contact of `len` samples.
    pub fn start(&mut self, k: usize, len: f64) {
        if let Some(bank) = &mut self.separate_attack {
            bank.start(k, len);
        } else {
            self.attack.start_manual(k, len);
        }
    }

    /// Starts key `k`'s attack directly from the bank's attack table without eager `exp()` work.
    pub(crate) fn start_attack(
        &mut self,
        k: usize,
        key: f64,
        weights: (usize, f64, f64),
        slope_db: f64,
        offset_db: f64,
        len: f64,
    ) {
        if let Some(bank) = &mut self.separate_attack {
            bank.start_attack(k, key, weights, slope_db, offset_db, len);
        } else {
            self.attack
                .start_lazy(k, key, weights, slope_db, offset_db, len);
        }
    }

    pub(crate) fn start_release(
        &mut self,
        model: &NoisesModel,
        k: usize,
        velocity: f64,
        hold_s: f64,
        level_db: f64,
    ) {
        self.release.start(model, k, velocity, hold_s, level_db);
    }

    pub(crate) fn start_pedal_down(&mut self, speed_gain: f64) {
        if self.pedal_down.points < 2 {
            return;
        }
        self.pedal_down.n[0] = 0;
        self.pedal_down.gain[0] = speed_gain * speed_gain;
    }

    pub(crate) fn start_pedal_up(&mut self, speed_gain: f64) {
        if self.pedal_up.points < 2 {
            return;
        }
        self.pedal_up.n[0] = 0;
        self.pedal_up.gain[0] = speed_gain * speed_gain;
    }

    /// Silences every voice and restores the initial filter and generator states.
    pub fn silence(&mut self) {
        if let Some(bank) = &mut self.separate_attack {
            bank.silence();
        }
        self.attack.n.fill(-1);
        self.attack.cached_lo.fill(usize::MAX);
        self.attack.cached_len.fill(0);
        self.release.n.fill(-1);
        self.release.cached_lo.fill(usize::MAX);
        self.release.cached_len.fill(0);
        self.pedal_down.n.fill(-1);
        self.pedal_up.n.fill(-1);
        self.st0.fill(0.0);
        self.st1.fill(0.0);
        self.st2.fill(0.0);
        self.st3.fill(0.0);
        let ab = self.orig_bands.len();
        for c in 0..self.channels {
            for (fi, &orig_b) in self.orig_bands.iter().enumerate() {
                self.rng[c * ab + fi] = noise_seed(c, orig_b);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn contact_len(&self, k: usize) -> f64 {
        self.separate_attack
            .as_ref()
            .map_or(self.attack.len[k], |bank| bank.contact_len(k))
    }

    /// Chokes the key's attack and release.
    pub fn stop_key(&mut self, k: usize) {
        if let Some(bank) = &mut self.separate_attack {
            bank.stop_key(k);
        }
        self.attack.n[k] = -1;
        self.release.n[k] = -1;
    }

    pub(crate) fn stop_pedal_down(&mut self) {
        self.pedal_down.n[0] = -1;
    }

    #[inline]
    fn is_active_local(&self, release_amount: f64, pedal_amount: f64) -> bool {
        self.attack.is_active()
            || (release_amount * release_amount > 0.0 && self.release.is_active())
            || (pedal_amount * pedal_amount > 0.0
                && (self.pedal_down.is_active() || self.pedal_up.is_active()))
    }

    /// Whether any voice can contribute at the current noise amounts.
    pub fn is_active(&self, release_amount: f64, pedal_amount: f64) -> bool {
        self.is_active_local(release_amount, pedal_amount)
            || self
                .separate_attack
                .as_ref()
                .is_some_and(|bank| bank.is_active(0.0, 0.0))
    }

    /// Mode-equivalent work estimate for balancing parallel overlap with `render_modes`.
    pub(crate) fn work_estimate(&self, release_amount: f64, pedal_amount: f64) -> usize {
        let mut work = self
            .separate_attack
            .as_ref()
            .map_or(0, |b| b.work_estimate(0.0, 0.0));
        if !self.is_active_local(release_amount, pedal_amount) {
            return work;
        }
        let active_rows = self.channels * self.orig_bands.len();
        let mut voices = self.attack.n.iter().filter(|&&n| n >= 0).count();
        if release_amount * release_amount > 0.0 {
            voices += self.release.n.iter().filter(|&&n| n >= 0).count();
        }
        if pedal_amount * pedal_amount > 0.0 {
            voices += usize::from(self.pedal_down.n[0] >= 0) + usize::from(self.pedal_up.n[0] >= 0);
        }
        work += active_rows * 8 + voices * 16;
        work
    }

    /// Adds the shared noise to the first and last output channels.
    pub fn process(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        release_amount: f64,
        pedal_amount: f64,
    ) {
        if let Some(bank) = &mut self.separate_attack {
            bank.process(left, right, 0.0, 0.0);
        }
        let total = left.len().min(right.len());
        if total == 0 {
            return;
        }
        let release_gain = release_amount * release_amount;
        let pedal_gain = pedal_amount * pedal_amount;
        self.attack.collect_live();
        self.release.collect_live();
        self.pedal_down.collect_live();
        self.pedal_up.collect_live();

        let mut offset = 0;
        while offset < total {
            let rem = total - offset;
            let att_len = self.attack.max_live(rem);
            let rel_len = self.release.max_live(rem);
            let pd_len = self.pedal_down.max_live(rem);
            let pu_len = self.pedal_up.max_live(rem);
            let any_len = att_len.max(rel_len).max(pd_len).max(pu_len);
            if any_len == 0 {
                return;
            }
            let enabled_len = att_len
                .max(if release_gain > 0.0 { rel_len } else { 0 })
                .max(if pedal_gain > 0.0 {
                    pd_len.max(pu_len)
                } else {
                    0
                });
            if enabled_len == 0 {
                self.attack.advance_by(any_len);
                self.release.advance_by(any_len);
                self.pedal_down.advance_by(any_len);
                self.pedal_up.advance_by(any_len);
                offset += any_len;
                continue;
            }

            let k = enabled_len.min(CHUNK);
            self.process_chunk(
                &mut left[offset..offset + k],
                &mut right[offset..offset + k],
                release_gain,
                pedal_gain,
            );
            offset += k;
        }
    }

    fn process_chunk(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        release_gain: f64,
        pedal_gain: f64,
    ) {
        let k = left.len();
        self.p0.fill(0.0);
        self.dp.fill(0.0);
        let mut special_count = 0usize;
        let mut gate_count = 0usize;

        Self::prepare_attack(
            &mut self.attack,
            &self.orig_bands,
            self.channels,
            self.nbands,
            k,
            &mut self.p0,
            &mut self.dp,
            &mut self.gates,
            &mut gate_count,
            &mut self.specials,
            &mut special_count,
        );
        if release_gain > 0.0 {
            Self::prepare_release(
                &mut self.release,
                &self.orig_bands,
                release_gain,
                k,
                &mut self.p0,
                &mut self.dp,
                &mut self.specials,
                &mut special_count,
            );
        }
        if pedal_gain > 0.0 {
            Self::prepare_group(
                &self.pedal_down,
                VoiceGroup::PedalDown,
                pedal_gain,
                k,
                &mut self.p0,
                &mut self.dp,
                &mut self.specials,
                &mut special_count,
            );
            Self::prepare_group(
                &self.pedal_up,
                VoiceGroup::PedalUp,
                pedal_gain,
                k,
                &mut self.p0,
                &mut self.dp,
                &mut self.specials,
                &mut special_count,
            );
        }

        self.arch.dispatch(FilterChunk {
            channels: self.channels,
            active_bands: self.orig_bands.len(),
            b0: &self.b0,
            b2: &self.b2,
            neg_a1: &self.neg_a1,
            neg_a2: &self.neg_a2,
            scale: &self.scale,
            st0: &mut self.st0,
            st1: &mut self.st1,
            st2: &mut self.st2,
            st3: &mut self.st3,
            rng: &mut self.rng,
            p0: &self.p0,
            dp: &self.dp,
            ctx: SpecialCtx {
                nbands: self.nbands,
                orig_bands: &self.orig_bands,
                attack: &self.attack,
                release: &self.release,
                pedal_down: &self.pedal_down,
                pedal_up: &self.pedal_up,
                gates: &self.gates[..gate_count],
            },
            specials: &self.specials[..special_count],
            left,
            right,
        });

        self.attack.advance_by(k);
        self.release.advance_by(k);
        self.pedal_down.advance_by(k);
        self.pedal_up.advance_by(k);
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_attack(
        voices: &mut AttackVoices,
        orig_bands: &[usize],
        channels: usize,
        nbands: usize,
        k: usize,
        p0: &mut [f64],
        dp: &mut [f64],
        gates: &mut [[f64; CHUNK]],
        gate_count: &mut usize,
        specials: &mut [SpecialVoice],
        special_count: &mut usize,
    ) {
        if voices.live_count == 0 {
            return;
        }
        let max_m = voices.points - 2;
        let inv_step = 1.0 / voices.step_n;
        for idx in 0..voices.live_count {
            let i = voices.live[idx];
            let n0 = voices.n[i];
            let live_k = live_samples(n0, voices.nend, k);
            let contact_len = voices.len[i];
            let in_contact = contact_len > 0.0 && (n0 as f64) < contact_len;
            if live_k == k && !in_contact {
                let u0 = n0 as f64 / voices.step_n;
                let m0 = (u0 as usize).min(max_m);
                let u_last = (n0 + k as i64 - 1) as f64 / voices.step_n;
                let m_last = (u_last as usize).min(max_m);
                if m0 == m_last && u_last - m0 as f64 <= 1.0 {
                    voices.ensure_knots(i, m0, m0 + 1, orig_bands, channels, nbands);
                    let p_lo = voices.cached_knot_slice(i, m0);
                    let p_hi = voices.cached_knot_slice(i, m0 + 1);
                    accumulate_linear_slice(p_lo, p_hi, u0 - m0 as f64, 1.0, inv_step, p0, dp);
                    continue;
                }
            }
            let gate_idx = if in_contact {
                let g = *gate_count;
                *gate_count += 1;
                let dst = &mut gates[g][..live_k];
                for (t, slot) in dst.iter_mut().enumerate() {
                    let nf = (n0 + t as i64) as f64;
                    *slot = if nf < contact_len {
                        let r = hann_rise(nf / contact_len);
                        r * r
                    } else {
                        1.0
                    };
                }
                Some(g)
            } else {
                None
            };
            let spec = build_special(
                VoiceGroup::Attack,
                i,
                n0,
                live_k,
                1.0,
                gate_idx,
                voices.step_n,
                voices.points,
            );
            if spec.n_segs == 1 {
                let m = spec.segs[0].m;
                voices.ensure_knots(i, m, m + 1, orig_bands, channels, nbands);
            } else if spec.n_segs == 2 {
                let m_lo = spec.segs[0].m;
                let m_hi = spec.segs[1].m + 1;
                if m_hi - m_lo < 3 {
                    voices.ensure_knots(i, m_lo, m_hi, orig_bands, channels, nbands);
                } else {
                    // Disjoint >2-knot span within 2 segments (only possible if step_n < 1); fall back to uncached.
                    specials[*special_count] = SpecialVoice { n_segs: 0, ..spec };
                    *special_count += 1;
                    continue;
                }
            }
            specials[*special_count] = spec;
            *special_count += 1;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_release(
        voices: &mut ReleaseVoices,
        orig_bands: &[usize],
        group_gain: f64,
        k: usize,
        p0: &mut [f64],
        dp: &mut [f64],
        specials: &mut [SpecialVoice],
        special_count: &mut usize,
    ) {
        if voices.live_count == 0 {
            return;
        }
        let max_m = voices.points - 2;
        let inv_step = 1.0 / voices.step_n;
        for idx in 0..voices.live_count {
            let i = voices.live[idx];
            let n0 = voices.n[i];
            let live_k = live_samples(n0, voices.nend, k);
            if live_k == k {
                let u0 = n0 as f64 / voices.step_n;
                let m0 = (u0 as usize).min(max_m);
                let u_last = (n0 + k as i64 - 1) as f64 / voices.step_n;
                let m_last = (u_last as usize).min(max_m);
                if m0 == m_last && u_last - m0 as f64 <= 1.0 {
                    voices.ensure_knots(i, m0, m0 + 1, orig_bands);
                    let p_lo = voices.cached_knot_slice(i, m0);
                    let p_hi = voices.cached_knot_slice(i, m0 + 1);
                    accumulate_linear_slice(
                        p_lo,
                        p_hi,
                        u0 - m0 as f64,
                        group_gain,
                        inv_step,
                        p0,
                        dp,
                    );
                    continue;
                }
            }
            let spec = build_special(
                VoiceGroup::Release,
                i,
                n0,
                live_k,
                group_gain,
                None,
                voices.step_n,
                voices.points,
            );
            if spec.n_segs == 1 {
                let m = spec.segs[0].m;
                voices.ensure_knots(i, m, m + 1, orig_bands);
            } else if spec.n_segs == 2 {
                let m_lo = spec.segs[0].m;
                let m_hi = spec.segs[1].m + 1;
                if m_hi - m_lo < 3 {
                    voices.ensure_knots(i, m_lo, m_hi, orig_bands);
                } else {
                    specials[*special_count] = SpecialVoice { n_segs: 0, ..spec };
                    *special_count += 1;
                    continue;
                }
            }
            specials[*special_count] = spec;
            *special_count += 1;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_group<const N: usize>(
        voices: &Voices<N>,
        group: VoiceGroup,
        group_gain: f64,
        k: usize,
        p0: &mut [f64],
        dp: &mut [f64],
        specials: &mut [SpecialVoice],
        special_count: &mut usize,
    ) {
        if voices.live_count == 0 {
            return;
        }
        let max_m = voices.points - 2;
        let inv_step = 1.0 / voices.step_n;
        for &i in &voices.live[..voices.live_count] {
            let n0 = voices.n[i];
            let live_k = live_samples(n0, voices.nend, k);
            let base_gain = group_gain * voices.gain[i];
            if live_k == k {
                let u0 = n0 as f64 / voices.step_n;
                let m0 = (u0 as usize).min(max_m);
                let u_last = (n0 + k as i64 - 1) as f64 / voices.step_n;
                let m_last = (u_last as usize).min(max_m);
                if m0 == m_last && u_last - m0 as f64 <= 1.0 {
                    let p_lo = voices.knot_slice(i, m0);
                    let p_hi = voices.knot_slice(i, m0 + 1);
                    accumulate_linear_slice(
                        p_lo,
                        p_hi,
                        u0 - m0 as f64,
                        base_gain,
                        inv_step,
                        p0,
                        dp,
                    );
                    continue;
                }
            }
            specials[*special_count] = build_special(
                group,
                i,
                n0,
                live_k,
                base_gain,
                None,
                voices.step_n,
                voices.points,
            );
            *special_count += 1;
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn noise_matches_the_reference() {
        // the Julia tests' values
        assert_eq!(xorshift32(1), 270_369);
        assert!((noise_value(u32::MAX) - 3f64.sqrt()).abs() < 1e-8);
        let seeds: Vec<u32> = (0..2)
            .flat_map(|c| (0..28).map(move |b| noise_seed(c, b)))
            .collect();
        assert!(seeds.iter().all(|&s| s != 0));
        let mut sorted = seeds.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), seeds.len());
        let (mut x, mut sum, mut sq) = (12345u32, 0.0, 0.0);
        for _ in 0..200_000 {
            x = xorshift32(x);
            let v = noise_value(x);
            sum += v;
            sq += v * v;
        }
        assert!((sum / 200_000.0).abs() < 0.01);
        assert!((sq / 200_000.0 - 1.0).abs() < 0.01);
    }

    #[test]
    fn band_filter_has_unit_output_power() {
        for fc in [100.0, 1000.0, 8000.0] {
            let f = BandFilter::new(fc, 48_000.0);
            let (mut st, mut x, mut e) = ([0.0; 4], noise_seed(0, 2), 0.0);
            let n = 400_000;
            for i in 0..n {
                x = xorshift32(x);
                let y = f.scale * f.step(&mut st, noise_value(x));
                if i >= 48_000 {
                    e += y * y;
                }
            }
            let p = e / f64::from(n - 48_000);
            assert!((p - 1.0).abs() < 0.05, "{fc} Hz: {p}");
        }
        assert!(band_active(16_000.0, 48_000.0) && !band_active(20_000.0, 48_000.0));
    }

    fn model() -> AttackModel {
        let (v, k, c, b, t) = (2, 2, 2, 2, 4);
        let mut power_db = Vec::new();
        for vi in 0..v {
            for ki in 0..k {
                for ci in 0..c {
                    for bi in 0..b {
                        for ti in 0..t {
                            power_db.push(if ti == t - 1 {
                                -200.0
                            } else {
                                -40.0
                                    - 3.0 * vi as f32
                                    - ki as f32
                                    - 2.0 * ci as f32
                                    - 4.0 * bi as f32
                                    - 3.0 * ti as f32
                            });
                        }
                    }
                }
            }
        }
        AttackModel {
            keys: vec![57, 63],
            bands: vec![1000.0, 4000.0],
            step_s: 0.002,
            points: t,
            channels: c,
            layers: v,
            velocity_knots: vec![30.0, 100.0],
            power_db,
        }
    }

    #[test]
    fn power_interpolates_keys_then_layers() {
        let m = model();
        let mut out = vec![0.0; 16];
        m.power(60.0, (0, 0.5, 0.0), 0.36, 0.0, &mut out);
        // key halfway (−0.5 dB), layers halfway (−1.5 dB): first entry −42 dB
        assert!((10.0 * out[0].log10() + 42.0).abs() < 1e-9);
        m.power(50.0, (0, 0.0, -10.0), 0.36, 2.0, &mut out);
        assert!((10.0 * out[0].log10() - (-40.0 - 3.6 + 2.0)).abs() < 1e-9);
    }

    #[test]
    fn a_voice_plays_its_envelope_and_ends() {
        let m = model();
        let mut bank = AttackBank::new(Some(&m), None, 48_000.0).unwrap();
        m.power(57.0, (0, 0.0, 0.0), 0.36, 0.0, bank.powers_mut(36));
        bank.start(36, 0.0);
        let (mut l, mut r) = (vec![0.0f32; 512], vec![0.0f32; 512]);
        bank.process(&mut l, &mut r, 1.0, 1.0);
        // 3 · 2 ms = 288 samples, then silence
        assert!(l[..288].iter().any(|&x| x != 0.0) && r[..288].iter().any(|&x| x != 0.0));
        assert!(l[288..].iter().all(|&x| x == 0.0));
        assert!(!bank.is_active(1.0, 1.0));
        // silenced, it starts over: the same strike renders the same samples
        bank.silence();
        m.power(57.0, (0, 0.0, 0.0), 0.36, 0.0, bank.powers_mut(36));
        bank.start(36, 0.0);
        let (mut l2, mut r2) = (vec![0.0f32; 512], vec![0.0f32; 512]);
        bank.process(&mut l2, &mut r2, 1.0, 1.0);
        assert_eq!((l, r), (l2, r2));
    }

    /// T-065: a voice rises with the hammer contact: over a contact `L` samples long its
    /// amplitude is $C(n/L)$ times the voice's without contact (the same noise, the same
    /// filters), silent at the strike's own sample and equal from the contact's end on.
    #[test]
    fn a_voice_rises_with_the_hammer_contact() {
        let m = model();
        let play = |len: f64| {
            let mut bank = AttackBank::new(Some(&m), None, 48_000.0).unwrap();
            m.power(57.0, (0, 0.0, 0.0), 0.36, 0.0, bank.powers_mut(36));
            bank.start(36, len);
            let (mut l, mut r) = (vec![0.0f32; 400], vec![0.0f32; 400]);
            bank.process(&mut l, &mut r, 1.0, 1.0);
            (l, r)
        };
        let (l0, r0) = play(0.0);
        let len = 96.5;
        let (l, r) = play(len);
        assert_eq!((l[0], r[0]), (0.0, 0.0));
        for n in 0..400 {
            let g = crate::dsp::contact::hann_rise(n as f64 / len) as f32;
            for (x, x0) in [(l[n], l0[n]), (r[n], r0[n])] {
                assert!(
                    (x - g * x0).abs() <= 1e-6 * x0.abs().max(1e-12),
                    "sample {n}: {x} vs {g} · {x0}"
                );
            }
        }
        assert_eq!((&l[97..], &r[97..]), (&l0[97..], &r0[97..]));
    }

    pub(in crate::dsp) fn noises() -> NoisesModel {
        NoisesModel {
            bands: vec![1000.0],
            release_keys: vec![36, 60],
            step_s: 0.001,
            channels: 1,
            release_points: 2,
            release_power_db: vec![-20.0, -20.0, -40.0, -40.0],
            pedal_down_points: 2,
            pedal_down_power_db: vec![-20.0; 2],
            pedal_up_points: 2,
            pedal_up_power_db: vec![-30.0; 2],
            release_vel_track: 0.8,
            release_hold_decay_db_per_s: 2.0,
            release_max_hold_decay_db: 6.0,
            pedal_breath_rise_s: 0.0,
        }
    }

    #[test]
    fn release_interpolates_in_db_and_scales_with_velocity_and_hold() {
        let n = noises();
        let db = |key, vel, hold, level| {
            let mut out = [0.0; 2];
            n.release_power(key, vel, hold, level, &mut out);
            10.0 * out[0].log10()
        };
        assert!((db(21, 127.0, 0.0, 0.0) + 20.0).abs() < 1e-10);
        assert!((db(108, 127.0, 0.0, 0.0) + 40.0).abs() < 1e-10);
        assert!((db(48, 63.5, 1.0, 3.0) - (-29.0 + 20.0 * 0.4f64.log10())).abs() < 1e-10);
        assert!((db(48, 127.0, 100.0, 0.0) + 36.0).abs() < 1e-10);
    }

    #[test]
    fn muted_mechanical_voices_expire_without_advancing_the_shared_rng() {
        let n = noises();
        let mut bank = AttackBank::new(None, Some(&n), 48_000.0).unwrap();
        let mut fresh = bank.clone();
        let seed = bank.rng.clone();
        bank.start_release(&n, 39, 100.0, 1.0, 0.0);
        bank.start_pedal_down(1.0);
        assert!(bank.is_active(1.0, 1.0));
        assert!(!bank.is_active(0.0, 0.0));
        let (mut l, mut r) = ([0.0; 64], [0.0; 64]);
        bank.process(&mut l, &mut r, 0.0, 0.0);
        assert_eq!(l, [0.0; 64]);
        assert_eq!(bank.rng, seed);
        assert!(!bank.is_active(1.0, 1.0));

        bank.start_pedal_up(0.5);
        fresh.start_pedal_up(1.0);
        let (mut l2, mut r2) = ([0.0; 64], [0.0; 64]);
        bank.process(&mut l, &mut r, 1.0, 2.0);
        fresh.process(&mut l2, &mut r2, 1.0, 1.0);
        assert_ne!(l, [0.0; 64]);
        assert_eq!((l, r), (l2, r2));
    }

    /// Sample-by-sample reference implementation of `AttackBank::process` for differential testing.
    fn process_reference(
        bank: &mut AttackBank,
        left: &mut [f32],
        right: &mut [f32],
        release_amount: f64,
        pedal_amount: f64,
    ) {
        if let Some(sep) = &mut bank.separate_attack {
            process_reference(sep, left, right, 0.0, 0.0);
        }
        let release_gain = release_amount * release_amount;
        let pedal_gain = pedal_amount * pedal_amount;

        fn step_precomputed<const N: usize>(
            v: &mut Voices<N>,
            enabled: bool,
            out: &mut Vec<(usize, usize, f64, f64)>,
        ) {
            out.clear();
            for i in 0..N {
                let n = v.n[i];
                if n < 0 {
                    continue;
                }
                if enabled {
                    let u = n as f64 / v.step_n;
                    let m = (u as usize).min(v.points - 2);
                    let frac = (u - m as f64).min(1.0);
                    out.push((i, m, frac, v.gain[i]));
                }
                v.n[i] = if (n + 1) as f64 >= v.nend { -1 } else { n + 1 };
            }
        }

        let ab = bank.orig_bands.len();
        let (mut att, mut rel, mut pd, mut pu) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if !bank.attack.is_active()
                && !bank.release.is_active()
                && !bank.pedal_down.is_active()
                && !bank.pedal_up.is_active()
            {
                return;
            }
            att.clear();
            for i in 0..KEYS {
                let n = bank.attack.n[i];
                if n < 0 {
                    continue;
                }
                let u = n as f64 / bank.attack.step_n;
                let m = (u as usize).min(bank.attack.points - 2);
                let frac = (u - m as f64).min(1.0);
                let len = bank.attack.len[i];
                let g = if len > 0.0 && (n as f64) < len {
                    let rise = hann_rise(n as f64 / len);
                    rise * rise
                } else {
                    1.0
                };
                att.push((i, m, frac, g));
                bank.attack.n[i] = if (n + 1) as f64 >= bank.attack.nend {
                    -1
                } else {
                    n + 1
                };
            }
            rel.clear();
            for i in 0..KEYS {
                let n = bank.release.n[i];
                if n < 0 {
                    continue;
                }
                if release_gain > 0.0 {
                    let u = n as f64 / bank.release.step_n;
                    let m = (u as usize).min(bank.release.points - 2);
                    let frac = (u - m as f64).min(1.0);
                    rel.push((i, m, frac, 1.0));
                }
                bank.release.n[i] = if (n + 1) as f64 >= bank.release.nend {
                    -1
                } else {
                    n + 1
                };
            }
            step_precomputed(&mut bank.pedal_down, pedal_gain > 0.0, &mut pd);
            step_precomputed(&mut bank.pedal_up, pedal_gain > 0.0, &mut pu);
            if att.is_empty() && rel.is_empty() && pd.is_empty() && pu.is_empty() {
                continue;
            }
            let eval_one =
                |v: &Voices<1>, cursors: &[(usize, usize, f64, f64)], row: usize| -> f64 {
                    cursors
                        .iter()
                        .map(|&(i, m, frac, g)| {
                            let lo = v.knot_row(i, m, row);
                            let hi = v.knot_row(i, m + 1, row);
                            g * ((1.0 - frac) * lo + frac * hi)
                        })
                        .sum()
                };
            for c in 0..bank.channels {
                let mut acc = 0.0;
                for fi in 0..ab {
                    let row = c * ab + fi;
                    bank.rng[row] = xorshift32(bank.rng[row]);
                    let x = noise_value(bank.rng[row]);
                    let y = bank.b0[fi] * x + bank.st0[row];
                    bank.st0[row] = bank.neg_a1[fi] * y + bank.st1[row];
                    bank.st1[row] = bank.b2[fi] * x + bank.neg_a2[fi] * y;
                    let z = bank.b0[fi] * y + bank.st2[row];
                    bank.st2[row] = bank.neg_a1[fi] * z + bank.st3[row];
                    bank.st3[row] = bank.b2[fi] * y + bank.neg_a2[fi] * z;
                    let att_pw: f64 = att
                        .iter()
                        .map(|&(i, m, frac, g)| {
                            let lo = bank.attack.eval_uncached_row(
                                i,
                                m,
                                row,
                                &bank.orig_bands,
                                bank.nbands,
                            );
                            let hi = bank.attack.eval_uncached_row(
                                i,
                                m + 1,
                                row,
                                &bank.orig_bands,
                                bank.nbands,
                            );
                            g * ((1.0 - frac) * lo + frac * hi)
                        })
                        .sum();
                    let rel_pw: f64 = rel
                        .iter()
                        .map(|&(i, m, frac, g)| {
                            let lo = bank.release.eval_uncached_row(i, m, row, &bank.orig_bands);
                            let hi =
                                bank.release
                                    .eval_uncached_row(i, m + 1, row, &bank.orig_bands);
                            g * ((1.0 - frac) * lo + frac * hi)
                        })
                        .sum();
                    let pw = att_pw
                        + release_gain * rel_pw
                        + pedal_gain
                            * (eval_one(&bank.pedal_down, &pd, row)
                                + eval_one(&bank.pedal_up, &pu, row));
                    acc += pw.max(0.0).sqrt() * bank.scale[fi] * z;
                }
                if c == 0 {
                    *l += acc as f32;
                }
                if c == bank.channels - 1 {
                    *r += acc as f32;
                }
            }
        }
    }

    #[test]
    fn db_to_power_matches_pow10() {
        for i in -200..=40 {
            let db = f64::from(i) * 0.97;
            let exact = 10f64.powf(db / 10.0);
            let fast = db_to_power(db);
            assert!(
                (fast - exact).abs() <= 1e-13 * exact.max(1e-30),
                "db={db}: fast={fast} exact={exact}"
            );
        }
    }

    #[test]
    fn chunked_process_matches_reference_across_block_sizes_and_edge_cases() {
        let mut att_model = model();
        // Matching 2-channel, 2-band noises model with distinct step_s (exercises staggered knots).
        let n_model = NoisesModel {
            bands: att_model.bands.clone(),
            release_keys: vec![36, 60],
            step_s: 0.0013,
            channels: 2,
            release_points: 5,
            release_power_db: (0..(2 * 2 * 2 * 5))
                .map(|i| -25.0 - 0.7 * i as f32)
                .collect(),
            pedal_down_points: 4,
            pedal_down_power_db: (0..(2 * 2 * 4)).map(|i| -30.0 - 0.5 * i as f32).collect(),
            pedal_up_points: 3,
            pedal_up_power_db: (0..(2 * 2 * 3)).map(|i| -35.0 - 0.8 * i as f32).collect(),
            release_vel_track: 0.7,
            release_hold_decay_db_per_s: 2.0,
            release_max_hold_decay_db: 6.0,
            pedal_breath_rise_s: 0.0,
        };
        // Exercise multiple block sizes including unaligned lengths and >CHUNK.
        for block_size in [1, 7, 63, 64, 65, 128, 300] {
            let mut fast = AttackBank::new(Some(&att_model), Some(&n_model), 48_000.0).unwrap();
            let mut slow = fast.clone();
            let total = 700;
            let (mut fl, mut fr) = (vec![0.125f32; total], vec![-0.25f32; total]);
            let (mut sl, mut sr) = (fl.clone(), fr.clone());

            let mut pos = 0;
            let mut step = 0;
            while pos < total {
                // Trigger staggered voices across blocks: in-contact, zero-contact, release, pedals.
                if step == 0 {
                    for (k, len) in [(10, 0.0), (20, 37.5), (30, 140.25)] {
                        att_model.power(
                            57.0 + k as f64 * 0.1,
                            (0, 0.3, 0.0),
                            0.36,
                            0.0,
                            fast.powers_mut(k),
                        );
                        slow.powers_mut(k).copy_from_slice(fast.powers_mut(k));
                        fast.start(k, len);
                        slow.start(k, len);
                    }
                    fast.start_release(&n_model, 15, 90.0, 0.5, 0.0);
                    slow.start_release(&n_model, 15, 90.0, 0.5, 0.0);
                    fast.start_pedal_down(0.8);
                    slow.start_pedal_down(0.8);
                } else if pos >= 113 && pos < 113 + block_size {
                    att_model.power(61.0, (0, 0.7, 0.0), 0.36, 1.0, fast.powers_mut(40));
                    slow.powers_mut(40).copy_from_slice(fast.powers_mut(40));
                    fast.start(40, 22.0);
                    slow.start(40, 22.0);
                    fast.start_pedal_up(1.1);
                    slow.start_pedal_up(1.1);
                }
                // Toggle release/pedal mute mid-stream to exercise muted-voice expiry.
                let rel_amt = if (350..470).contains(&pos) { 0.0 } else { 0.85 };
                let ped_amt = if (350..500).contains(&pos) { 0.0 } else { 0.65 };
                let end = (pos + block_size).min(total);
                fast.process(&mut fl[pos..end], &mut fr[pos..end], rel_amt, ped_amt);
                process_reference(
                    &mut slow,
                    &mut sl[pos..end],
                    &mut sr[pos..end],
                    rel_amt,
                    ped_amt,
                );
                pos = end;
                step += 1;
            }
            for i in 0..total {
                assert!(
                    (fl[i] - sl[i]).abs() <= 1e-6 && (fr[i] - sr[i]).abs() <= 1e-6,
                    "block_size={block_size} sample={i}: fast=({}, {}) slow=({}, {})",
                    fl[i],
                    fr[i],
                    sl[i],
                    sr[i]
                );
            }
            assert_eq!(fast.rng, slow.rng, "block_size={block_size}: RNG diverged");
            assert_eq!(fast.attack.n, slow.attack.n);
            assert_eq!(fast.release.n, slow.release.n);
            assert_eq!(fast.pedal_down.n, slow.pedal_down.n);
            assert_eq!(fast.pedal_up.n, slow.pedal_up.n);
        }

        // Exercise tiny step_s (triggers >2 segments per chunk fallback) and 3-channel generic path.
        att_model.step_s = 0.0001; // 4.8 samples per knot at 48 kHz (>13 segments per 64-sample chunk)
        att_model.channels = 3;
        att_model.power_db = (0..(2 * 2 * 3 * 2 * 4))
            .map(|i| -30.0 - 0.4 * i as f32)
            .collect();
        let mut fast = AttackBank::new(Some(&att_model), None, 48_000.0).unwrap();
        let mut slow = fast.clone();
        att_model.power(59.0, (0, 0.4, 0.0), 0.36, 0.0, fast.powers_mut(5));
        slow.powers_mut(5).copy_from_slice(fast.powers_mut(5));
        fast.start(5, 11.3);
        slow.start(5, 11.3);
        // Also test mismatched left/right lengths.
        let (mut fl, mut fr) = (vec![0.0f32; 90], vec![0.0f32; 80]);
        let (mut sl, mut sr) = (fl.clone(), fr.clone());
        fast.process(&mut fl, &mut fr, 1.0, 1.0);
        process_reference(&mut slow, &mut sl, &mut sr, 1.0, 1.0);
        for i in 0..80 {
            assert!((fl[i] - sl[i]).abs() <= 1e-6 && (fr[i] - sr[i]).abs() <= 1e-6);
        }
        assert!(fl[80..].iter().all(|&x| x == 0.0));
        assert_eq!(fast.rng, slow.rng);
    }

    #[test]
    fn muted_voices_surviving_past_attack_do_not_advance_rng() {
        let m = model();
        let n = NoisesModel {
            bands: m.bands.clone(),
            release_keys: vec![36, 60],
            step_s: 0.005, // 480 samples > attack's 288 samples
            channels: 2,
            release_points: 3,
            release_power_db: vec![-20.0; 2 * 2 * 2 * 3],
            pedal_down_points: 2,
            pedal_down_power_db: vec![-20.0; 2 * 2 * 2],
            pedal_up_points: 2,
            pedal_up_power_db: vec![-20.0; 2 * 2 * 2],
            release_vel_track: 0.5,
            release_hold_decay_db_per_s: 1.0,
            release_max_hold_decay_db: 6.0,
            pedal_breath_rise_s: 0.0,
        };
        let mut fast = AttackBank::new(Some(&m), Some(&n), 48_000.0).unwrap();
        let mut slow = fast.clone();
        m.power(57.0, (0, 0.0, 0.0), 0.36, 0.0, fast.powers_mut(12));
        slow.powers_mut(12).copy_from_slice(fast.powers_mut(12));
        fast.start(12, 10.0);
        slow.start(12, 10.0);
        fast.start_release(&n, 12, 100.0, 0.0, 0.0);
        slow.start_release(&n, 12, 100.0, 0.0, 0.0);

        let (mut fl, mut fr) = (vec![0.0f32; 512], vec![0.0f32; 512]);
        let (mut sl, mut sr) = (fl.clone(), fr.clone());
        fast.process(&mut fl, &mut fr, 0.0, 0.0);
        process_reference(&mut slow, &mut sl, &mut sr, 0.0, 0.0);

        for i in 0..512 {
            assert!((fl[i] - sl[i]).abs() <= 1e-6 && (fr[i] - sr[i]).abs() <= 1e-6);
        }
        assert_eq!(fast.rng, slow.rng);
        assert!(!fast.is_active(1.0, 1.0));
        assert!(!slow.is_active(1.0, 1.0));
    }

    #[test]
    fn chunked_process_covers_mono_separate_attack_sub_sample_step_and_mid_chunk_contact() {
        // 1. Mono bank + contact ending mid-chunk without a knot crossing (step_n = 480, len = 30.5).
        let mut mono_attack = AttackModel {
            keys: vec![57, 63],
            bands: vec![1000.0, 4000.0],
            step_s: 0.01,
            points: 4,
            channels: 1,
            layers: 1,
            velocity_knots: vec![64.0],
            power_db: (0..(2 * 2 * 4)).map(|i| -30.0 - 1.5 * i as f32).collect(),
        };
        let mono_noises = noises();
        // Also tests separate_attack because bands differ ([1000, 4000] vs [1000]).
        let mut fast = AttackBank::new(Some(&mono_attack), Some(&mono_noises), 48_000.0).unwrap();
        let mut slow = fast.clone();
        mono_attack.power(60.0, (0, 0.0, 0.0), 0.36, 0.0, fast.powers_mut(10));
        slow.powers_mut(10).copy_from_slice(fast.powers_mut(10));
        fast.start(10, 30.5);
        slow.start(10, 30.5);
        fast.start_release(&mono_noises, 10, 80.0, 0.2, 0.0);
        slow.start_release(&mono_noises, 10, 80.0, 0.2, 0.0);
        // Negative release_amount is squared in process; is_active must agree.
        assert!(fast.is_active(-0.5, 0.0));
        let (mut fl, mut fr) = (vec![0.0f32; 256], vec![0.0f32; 256]);
        let (mut sl, mut sr) = (fl.clone(), fr.clone());
        fast.process(&mut fl, &mut fr, -0.5, 0.0);
        process_reference(&mut slow, &mut sl, &mut sr, -0.5, 0.0);
        for i in 0..256 {
            assert!((fl[i] - sl[i]).abs() <= 1e-6 && (fr[i] - sr[i]).abs() <= 1e-6);
            assert_eq!(fl[i], fr[i]);
        }
        assert_eq!(fast.rng, slow.rng);

        // 2. Sub-sample knot spacing (step_n = 0.48 < 1.0).
        mono_attack.step_s = 0.00001;
        let mut fast = AttackBank::new(Some(&mono_attack), None, 48_000.0).unwrap();
        let mut slow = fast.clone();
        mono_attack.power(57.0, (0, 0.0, 0.0), 0.36, 0.0, fast.powers_mut(3));
        slow.powers_mut(3).copy_from_slice(fast.powers_mut(3));
        fast.start(3, 0.5);
        slow.start(3, 0.5);
        let (mut fl, mut fr) = (vec![0.0f32; 16], vec![0.0f32; 16]);
        let (mut sl, mut sr) = (fl.clone(), fr.clone());
        fast.process(&mut fl, &mut fr, 1.0, 1.0);
        process_reference(&mut slow, &mut sl, &mut sr, 1.0, 1.0);
        for i in 0..16 {
            assert!((fl[i] - sl[i]).abs() <= 1e-6 && (fr[i] - sr[i]).abs() <= 1e-6);
        }
        assert_eq!(fast.rng, slow.rng);
    }

    #[test]
    fn lazy_start_attack_and_simd_bands_match_eager_manual_and_reference() {
        // 7 active bands + 1 inactive band (> 0.45 * 48kHz) exercises both SIMD groups
        // (2-wide NEON, 4-wide AVX2) and scalar tail, plus inactive band filtering.
        let bands = vec![100.0, 200.0, 400.0, 800.0, 1600.0, 3200.0, 6400.0, 22_000.0];
        let (v, k_cnt, c, b_cnt, t_cnt) = (3, 3, 2, bands.len(), 8);
        let mut power_db = Vec::with_capacity(v * k_cnt * c * b_cnt * t_cnt);
        for vi in 0..v {
            for ki in 0..k_cnt {
                for ci in 0..c {
                    for bi in 0..b_cnt {
                        for ti in 0..t_cnt {
                            power_db.push(
                                -22.0
                                    - 2.5 * vi as f32
                                    - 1.2 * ki as f32
                                    - 0.9 * ci as f32
                                    - 0.7 * bi as f32
                                    - 1.8 * ti as f32,
                            );
                        }
                    }
                }
            }
        }
        let att_model = AttackModel {
            keys: vec![36, 60, 84],
            bands: bands.clone(),
            step_s: 0.0025, // 120 samples per knot -> crosses 7 knots in 840 samples (wraps 3-slot ring!)
            points: t_cnt,
            channels: c,
            layers: v,
            velocity_knots: vec![30.0, 75.0, 115.0],
            power_db,
        };
        let n_model = NoisesModel {
            bands,
            release_keys: vec![36, 72],
            step_s: 0.003,
            channels: c,
            release_points: 5,
            release_power_db: (0..(2 * c * b_cnt * 5))
                .map(|i| -24.0 - 0.13 * i as f32)
                .collect(),
            pedal_down_points: 4,
            pedal_down_power_db: (0..(c * b_cnt * 4))
                .map(|i| -28.0 - 0.11 * i as f32)
                .collect(),
            pedal_up_points: 3,
            pedal_up_power_db: (0..(c * b_cnt * 3))
                .map(|i| -32.0 - 0.15 * i as f32)
                .collect(),
            release_vel_track: 0.75,
            release_hold_decay_db_per_s: 1.5,
            release_max_hold_decay_db: 6.0,
            pedal_breath_rise_s: 0.0,
        };

        let mut lazy_bank = AttackBank::new(Some(&att_model), Some(&n_model), 48_000.0).unwrap();
        let mut eager_bank = lazy_bank.clone();
        let mut ref_bank = lazy_bank.clone();

        // Cover every branch of AttackTable::eval_knot:
        // (below<0 wk==0), (below<0 wk>0), (w>0 wk==0), (w>0 wk>0), (w==0 wk==0), (w==0 wk>0),
        // plus clamped low/high keys and re-strike mid-envelope.
        let cases = [
            (
                0usize,
                21.0f64,
                (0usize, 0.0f64, -12.0f64),
                0.36f64,
                -1.5f64,
                0.0f64,
            ),
            (15, 48.0, (0, 0.0, -5.0), 0.36, 2.0, 25.0),
            (39, 60.0, (0, 0.4, 0.0), 0.36, 0.5, 0.0),
            (51, 72.0, (1, 0.65, 0.0), 0.36, -0.75, 95.5),
            (63, 84.0, (2, 0.0, 0.0), 0.36, 0.0, 0.0),
            (70, 91.0, (1, 0.0, 0.0), 0.36, 1.25, 40.0),
            (25, 50.0, (0, 0.2, 0.0), 0.36, 0.0, 0.0),
        ];

        for &(k, key, weights, slope_db, offset_db, len) in &cases {
            lazy_bank.start_attack(k, key, weights, slope_db, offset_db, len);
            att_model.power(key, weights, slope_db, offset_db, eager_bank.powers_mut(k));
            eager_bank.start(k, len);
            att_model.power(key, weights, slope_db, offset_db, ref_bank.powers_mut(k));
            ref_bank.start(k, len);
        }
        for (k, vel, hold, lvl) in [(10, 40.0, 0.1, -1.0), (45, 110.0, 3.0, 2.5)] {
            lazy_bank.start_release(&n_model, k, vel, hold, lvl);
            eager_bank.start_release(&n_model, k, vel, hold, lvl);
            ref_bank.start_release(&n_model, k, vel, hold, lvl);
        }
        lazy_bank.start_pedal_down(0.9);
        eager_bank.start_pedal_down(0.9);
        ref_bank.start_pedal_down(0.9);

        let total = 1024;
        let (mut ll, mut lr) = (vec![0.0f32; total], vec![0.0f32; total]);
        let (mut el, mut er) = (vec![0.0f32; total], vec![0.0f32; total]);
        let (mut rl, mut rr) = (vec![0.0f32; total], vec![0.0f32; total]);

        let mut pos = 0;
        let block = 64;
        while pos < total {
            if pos == 320 {
                // Re-strike key 39 mid-envelope with different weights to verify cache invalidation.
                lazy_bank.start_attack(39, 60.0, (1, 0.8, 0.0), 0.36, 3.0, 15.0);
                att_model.power(60.0, (1, 0.8, 0.0), 0.36, 3.0, eager_bank.powers_mut(39));
                eager_bank.start(39, 15.0);
                att_model.power(60.0, (1, 0.8, 0.0), 0.36, 3.0, ref_bank.powers_mut(39));
                ref_bank.start(39, 15.0);
            }
            let end = (pos + block).min(total);
            lazy_bank.process(&mut ll[pos..end], &mut lr[pos..end], 0.9, 0.7);
            eager_bank.process(&mut el[pos..end], &mut er[pos..end], 0.9, 0.7);
            process_reference(
                &mut ref_bank,
                &mut rl[pos..end],
                &mut rr[pos..end],
                0.9,
                0.7,
            );
            pos = end;
        }
        for i in 0..total {
            assert!(
                (ll[i] - el[i]).abs() <= 1e-6 && (lr[i] - er[i]).abs() <= 1e-6,
                "lazy vs eager sample {i}: ({}, {}) vs ({}, {})",
                ll[i],
                lr[i],
                el[i],
                er[i]
            );
            assert!(
                (ll[i] - rl[i]).abs() <= 1e-6 && (lr[i] - rr[i]).abs() <= 1e-6,
                "lazy vs ref sample {i}: ({}, {}) vs ({}, {})",
                ll[i],
                lr[i],
                rl[i],
                rr[i]
            );
        }
        assert_eq!(lazy_bank.rng, ref_bank.rng);
        assert!(lazy_bank.attack.manual_powers.is_none());
    }
}
