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
        let kn = &self.keys;
        let (k0, k1, wk) = if key <= f64::from(kn[0]) {
            (0, 0, 0.0)
        } else if key >= f64::from(kn[kn.len() - 1]) {
            (kn.len() - 1, kn.len() - 1, 0.0)
        } else {
            let jk = kn.iter().rposition(|&x| f64::from(x) <= key).unwrap_or(0);
            let wk = (key - f64::from(kn[jk])) / (f64::from(kn[jk + 1]) - f64::from(kn[jk]));
            (jk, jk + 1, wk)
        };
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
            *o = 10f64.powf((db + offset_db) / 10.0);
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
    fn release_power(&self, key: u8, velocity: f64, hold_s: f64, level_db: f64, out: &mut [f64]) {
        let v = (velocity / 127.0).clamp(0.0, 1.0);
        let vt = self.release_vel_track;
        let amp_vel = (1.0 - vt) + vt * v * v;
        let hold_atten =
            (self.release_hold_decay_db_per_s * hold_s).min(self.release_max_hold_decay_db);
        let dyn_db = 20.0 * amp_vel.max(1e-12).log10() - hold_atten + level_db;

        let keys = &self.release_keys;
        let upper = keys.partition_point(|&k| k <= key);
        let lo = upper.saturating_sub(1);
        let hi = upper.min(keys.len() - 1);
        let weight = if hi == lo {
            0.0
        } else {
            f64::from(key - keys[lo]) / f64::from(keys[hi] - keys[lo])
        };
        let stride = out.len();
        for (i, power) in out.iter_mut().enumerate() {
            let a = f64::from(self.release_power_db[lo * stride + i]);
            let b = f64::from(self.release_power_db[hi * stride + i]);
            *power = db_to_power((1.0 - weight) * a + weight * b + dyn_db);
        }
    }
}

fn db_to_power(db: f64) -> f64 {
    10f64.powf(db / 10.0)
}

#[derive(Debug, Clone, Copy, Default)]
struct Cursor {
    at: usize,
    frac: f64,
    gain: f64,
}

impl Cursor {
    #[inline]
    fn power(self, powers: &[f64], row: usize) -> f64 {
        let i = self.at + row;
        self.gain * ((1.0 - self.frac) * powers[i] + self.frac * powers[i + 1])
    }
}

/// A group of envelopes with the same shape and time grid. Pedal groups have one voice each.
#[derive(Debug, Clone)]
struct Voices<const N: usize> {
    n: [i64; N],
    powers: Vec<f64>,
    points: usize,
    stride: usize,
    step_n: f64,
    nend: f64,
    gain: [f64; N],
    /// In voice order. Compacted as envelopes end, between sample calculations.
    live: [usize; N],
    live_count: usize,
    cursors: [Cursor; N],
}

impl<const N: usize> Voices<N> {
    fn new(rows: usize, points: usize, step_n: f64) -> Self {
        let stride = rows * points;
        Self {
            n: [-1; N],
            powers: vec![0.0; N * stride],
            points,
            stride,
            step_n,
            nend: (points as f64 - 1.0) * step_n,
            gain: [1.0; N],
            live: [0; N],
            live_count: 0,
            cursors: [Cursor::default(); N],
        }
    }

    fn powers_mut(&mut self, voice: usize) -> &mut [f64] {
        &mut self.powers[voice * self.stride..(voice + 1) * self.stride]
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

    /// Take the current sample's cursors and advance every live envelope.
    fn advance(&mut self, enabled: bool, gate: impl Fn(usize, f64) -> f64) -> usize {
        let count = self.live_count;
        self.live_count = 0;
        for j in 0..count {
            let i = self.live[j];
            let n = self.n[i];
            if enabled {
                let u = n as f64 / self.step_n;
                // Keep both interpolation points in bounds near a rounded endpoint.
                let m = (u as usize).min(self.points - 2);
                self.cursors[j] = Cursor {
                    at: i * self.stride + m,
                    frac: (u - m as f64).min(1.0),
                    gain: self.gain[i] * gate(i, n as f64),
                };
            }
            self.n[i] = if (n + 1) as f64 >= self.nend {
                -1
            } else {
                self.live[self.live_count] = i;
                self.live_count += 1;
                n + 1
            };
        }
        if enabled { count } else { 0 }
    }

    #[inline]
    fn power(&self, row: usize, count: usize) -> f64 {
        self.cursors[..count]
            .iter()
            .map(|&cursor| cursor.power(&self.powers, row * self.points))
            .sum()
    }
}

/// Shared parametric attack and mechanical noise filterbank at one sample rate.
/// Voice buffers, filters and generator state are allocated during preparation.
#[derive(Debug, Clone)]
pub struct AttackBank {
    // When the strike uses a different band grid, its filters and RNG are independent.
    separate_attack: Option<Box<Self>>,
    attack: Voices<KEYS>,
    release: Voices<KEYS>,
    pedal_down: Voices<1>,
    pedal_up: Voices<1>,
    len: [f64; KEYS],
    channels: usize,
    nbands: usize,
    filters: Vec<(usize, BandFilter)>,
    st: Vec<[f64; 4]>,
    rng: Vec<u32>,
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
        let rows = channels * nbands;
        let noise_step = noises.map_or(1.0, |n| n.step_s * fs);
        let mut bank = Self {
            separate_attack,
            attack: Voices::new(
                rows,
                attack.map_or(0, |a| a.points),
                attack.map_or(1.0, |a| a.step_s * fs),
            ),
            release: Voices::new(rows, noises.map_or(0, |n| n.release_points), noise_step),
            pedal_down: Voices::new(rows, noises.map_or(0, |n| n.pedal_down_points), noise_step),
            pedal_up: Voices::new(rows, noises.map_or(0, |n| n.pedal_up_points), noise_step),
            len: [0.0; KEYS],
            channels,
            nbands,
            filters: bands
                .iter()
                .copied()
                .enumerate()
                .filter(|&(_, fc)| band_active(fc, fs))
                .map(|(i, fc)| (i, BandFilter::new(fc, fs)))
                .collect(),
            st: vec![[0.0; 4]; rows],
            rng: vec![0; rows],
        };
        if let Some(n) = noises {
            for (voice, db) in [
                (&mut bank.pedal_down, &n.pedal_down_power_db),
                (&mut bank.pedal_up, &n.pedal_up_power_db),
            ] {
                for (p, &db) in voice.powers.iter_mut().zip(db) {
                    *p = db_to_power(f64::from(db));
                }
            }
        }
        bank.silence();
        Some(bank)
    }

    /// Key `k`'s attack buffer `[C, B, T]`, to fill before starting the attack.
    pub fn powers_mut(&mut self, k: usize) -> &mut [f64] {
        if let Some(bank) = &mut self.separate_attack {
            bank.powers_mut(k)
        } else {
            self.attack.powers_mut(k)
        }
    }

    /// Starts key `k`'s attack, rising over a hammer contact of `len` samples.
    pub fn start(&mut self, k: usize, len: f64) {
        if let Some(bank) = &mut self.separate_attack {
            bank.start(k, len);
        } else {
            self.attack.n[k] = 0;
            self.len[k] = len;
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
        let midi = crate::model_file::FIRST_MIDI + k as u8;
        model.release_power(midi, velocity, hold_s, level_db, self.release.powers_mut(k));
        self.release.n[k] = 0;
    }

    pub(crate) fn start_pedal_down(&mut self, speed_gain: f64) {
        self.pedal_down.n[0] = 0;
        self.pedal_down.gain[0] = speed_gain * speed_gain;
    }

    pub(crate) fn start_pedal_up(&mut self, speed_gain: f64) {
        self.pedal_up.n[0] = 0;
        self.pedal_up.gain[0] = speed_gain * speed_gain;
    }

    /// Silences every voice and restores the initial filter and generator states.
    pub fn silence(&mut self) {
        if let Some(bank) = &mut self.separate_attack {
            bank.silence();
        }
        self.attack.n.fill(-1);
        self.release.n.fill(-1);
        self.pedal_down.n.fill(-1);
        self.pedal_up.n.fill(-1);
        for (i, (st, rng)) in self.st.iter_mut().zip(&mut self.rng).enumerate() {
            *st = [0.0; 4];
            *rng = noise_seed(i / self.nbands, i % self.nbands);
        }
    }

    #[cfg(test)]
    pub(crate) fn contact_len(&self, k: usize) -> f64 {
        self.separate_attack
            .as_ref()
            .map_or(self.len[k], |bank| bank.contact_len(k))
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

    /// Whether any voice can contribute at the current noise amounts.
    pub fn is_active(&self, release_amount: f64, pedal_amount: f64) -> bool {
        self.attack.is_active()
            || self
                .separate_attack
                .as_ref()
                .is_some_and(|bank| bank.is_active(0.0, 0.0))
            || (release_amount > 0.0 && self.release.is_active())
            || (pedal_amount > 0.0 && (self.pedal_down.is_active() || self.pedal_up.is_active()))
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
        let release_gain = release_amount * release_amount;
        let pedal_gain = pedal_amount * pedal_amount;
        self.attack.collect_live();
        self.release.collect_live();
        self.pedal_down.collect_live();
        self.pedal_up.collect_live();
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if self.attack.live_count
                + self.release.live_count
                + self.pedal_down.live_count
                + self.pedal_up.live_count
                == 0
            {
                return;
            }
            let att = self.attack.advance(true, |i, n| {
                let len = self.len[i];
                if len > 0.0 && n < len {
                    let rise = hann_rise(n / len);
                    rise * rise
                } else {
                    1.0
                }
            });
            let rel = self.release.advance(release_gain > 0.0, |_, _| 1.0);
            let pd = self.pedal_down.advance(pedal_gain > 0.0, |_, _| 1.0);
            let pu = self.pedal_up.advance(pedal_gain > 0.0, |_, _| 1.0);
            if att + rel + pd + pu == 0 {
                continue;
            }
            for c in 0..self.channels {
                let mut acc = 0.0;
                for (b, filter) in &self.filters {
                    let row = c * self.nbands + b;
                    self.rng[row] = xorshift32(self.rng[row]);
                    let z = filter.step(&mut self.st[row], noise_value(self.rng[row]));
                    let pw = self.attack.power(row, att)
                        + release_gain * self.release.power(row, rel)
                        + pedal_gain
                            * (self.pedal_down.power(row, pd) + self.pedal_up.power(row, pu));
                    acc += pw.sqrt() * filter.scale * z;
                }
                if c == 0 {
                    *l += acc as f32;
                }
                if c == self.channels - 1 {
                    *r += acc as f32;
                }
            }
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
}
