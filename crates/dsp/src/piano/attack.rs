//! The parametric attack (T-063, format v5 *Attack*): the knock and ring after a strike as noise
//! in third-octave bands, its power per band following an envelope from the model. The same
//! definition as the Julia reference's `Attack` module and `ReferencePiano.render_events`:
//!
//! - one xorshift32 generator per channel and band ([`xorshift32`], seeds [`noise_seed`]),
//!   mapped to a uniform value of unit variance ([`noise_value`]);
//! - per band two identical RBJ band-pass sections (0 dB peak, $Q$ = [`ATTACK_Q`]) in transposed
//!   direct form II, `f64`, scaled to unit output power ([`BandFilter`]); bands whose upper edge
//!   reaches 0.45 of the rate are not played;
//! - per key one voice: from the strike, each channel's and band's power is linear between the
//!   envelope's points `step` apart, times $C(n/L)^2$ over the key's hammer contact ($n$ samples
//!   since the strike, $L$ the contact's length, [`super::contact::hann_rise`]; T-065), and the
//!   voice is silent from the last point on; a band's gain is $\sqrt{\sum_\text{voices} p}$,
//!   applied after its filter;
//! - a sample at which no voice sounds advances nothing (no generator, no filter).

use instruments_model_format::piano::KEYS;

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
    /// Power in dB, `[V, K', C, B, T]` row-major.
    pub power_db: Vec<f32>,
}

impl AttackModel {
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

/// The attack's voices (one per key) and noise bands, prepared for one rate. Allocates in
/// [`AttackBank::new`] only.
#[derive(Debug, Clone)]
pub struct AttackBank {
    /// Per key: samples since its strike, or −1 when silent.
    n: [i64; KEYS],
    /// Per key, `[C, B, T]` power (linear).
    p: Vec<f64>,
    per_key: usize,
    channels: usize,
    nbands: usize,
    points: usize,
    /// The bands played at this rate.
    active: Vec<usize>,
    filters: Vec<BandFilter>,
    /// `[C, B]` filter states and generator states.
    st: Vec<[f64; 4]>,
    rng: Vec<u32>,
    nend: f64,
    step_n: f64,
    /// Scratch: the voices sounding at the start of a [`Self::process`] call, and per voice its
    /// current offset into `p` and the weight of the next point.
    live: [usize; KEYS],
    at: [usize; KEYS],
    frac: [f64; KEYS],
    /// Per key: its hammer contact's length in samples (≤ 0: none).
    len: [f64; KEYS],
    /// Per voice sounding at this sample: its contact's power factor $C(n/L)^2$.
    gate: [f64; KEYS],
}

impl AttackBank {
    /// The bank for `model` at rate `fs`.
    pub fn new(model: &AttackModel, fs: f64) -> Self {
        let (c, b, t) = (model.channels, model.bands.len(), model.points);
        Self {
            n: [-1; KEYS],
            p: vec![0.0; KEYS * c * b * t],
            per_key: c * b * t,
            channels: c,
            nbands: b,
            points: t,
            active: (0..b)
                .filter(|&i| band_active(model.bands[i], fs))
                .collect(),
            filters: model
                .bands
                .iter()
                .map(|&fc| BandFilter::new(fc, fs))
                .collect(),
            st: vec![[0.0; 4]; c * b],
            rng: (0..c)
                .flat_map(|ci| (0..b).map(move |bi| noise_seed(ci, bi)))
                .collect(),
            nend: (t as f64 - 1.0) * model.step_s * fs,
            step_n: model.step_s * fs,
            live: [0; KEYS],
            at: [0; KEYS],
            frac: [0.0; KEYS],
            len: [0.0; KEYS],
            gate: [1.0; KEYS],
        }
    }

    /// Key `k`'s voice buffer `[C, B, T]`, to fill with its powers before [`Self::start`].
    pub fn powers_mut(&mut self, k: usize) -> &mut [f64] {
        &mut self.p[k * self.per_key..(k + 1) * self.per_key]
    }

    /// (Re)starts key `k`'s voice from the strike, rising over a hammer contact `len` samples
    /// long (≤ 0: at once).
    pub fn start(&mut self, k: usize, len: f64) {
        self.n[k] = 0;
        self.len[k] = len;
    }

    /// Silences every voice and restarts the noise as at [`Self::new`]: generators from their
    /// seeds, filters at rest (so that a reset engine renders the same again).
    pub fn silence(&mut self) {
        self.n = [-1; KEYS];
        let nb = self.nbands;
        for (i, (st, rng)) in self.st.iter_mut().zip(&mut self.rng).enumerate() {
            *st = [0.0; 4];
            *rng = noise_seed(i / nb, i % nb);
        }
    }

    /// Key `k`'s contact length in samples, as its last [`Self::start`] set it.
    #[cfg(test)]
    pub(crate) fn contact_len(&self, k: usize) -> f64 {
        self.len[k]
    }

    /// Silences key `k`'s voice.
    pub fn stop(&mut self, k: usize) {
        self.n[k] = -1;
    }

    /// Whether a voice sounds.
    pub fn is_active(&self) -> bool {
        self.n.iter().any(|&n| n >= 0)
    }

    /// Adds the attack to `left` and `right` (channel 0 and the last channel).
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        // the voices that sound now; none starts within a call (note-ons split the blocks)
        let mut count = 0;
        for (i, &n) in self.n.iter().enumerate() {
            if n >= 0 {
                self.live[count] = i;
                count += 1;
            }
        }
        let (nb, nt) = (self.nbands, self.points);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            // per voice still sounding: where it is on its envelope
            let mut sounding = 0;
            for j in 0..count {
                let k = self.live[j];
                let n = self.n[k];
                if n < 0 {
                    continue;
                }
                let u = n as f64 / self.step_n;
                let m = u.floor();
                self.at[sounding] = k * self.per_key + m as usize;
                self.frac[sounding] = u - m;
                let len = self.len[k];
                self.gate[sounding] = if len > 0.0 && (n as f64) < len {
                    let c = hann_rise(n as f64 / len);
                    c * c
                } else {
                    1.0
                };
                sounding += 1;
                self.n[k] = if (n + 1) as f64 >= self.nend {
                    -1
                } else {
                    n + 1
                };
            }
            if sounding == 0 {
                return;
            }
            for c in 0..self.channels {
                let mut acc = 0.0;
                for &b in &self.active {
                    let s = c * nb + b;
                    self.rng[s] = xorshift32(self.rng[s]);
                    let f = &self.filters[b];
                    let z = f.step(&mut self.st[s], noise_value(self.rng[s]));
                    let row = s * nt;
                    let mut pw = 0.0;
                    for ((&at, &rr), &g) in self.at[..sounding]
                        .iter()
                        .zip(&self.frac[..sounding])
                        .zip(&self.gate[..sounding])
                    {
                        let i = at + row;
                        pw += g * ((1.0 - rr) * self.p[i] + rr * self.p[i + 1]);
                    }
                    acc += pw.sqrt() * f.scale * z;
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
mod tests {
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
        let mut bank = AttackBank::new(&m, 48_000.0);
        m.power(57.0, (0, 0.0, 0.0), 0.36, 0.0, bank.powers_mut(36));
        bank.start(36, 0.0);
        let (mut l, mut r) = (vec![0.0f32; 512], vec![0.0f32; 512]);
        bank.process(&mut l, &mut r);
        // 3 · 2 ms = 288 samples, then silence
        assert!(l[..288].iter().any(|&x| x != 0.0) && r[..288].iter().any(|&x| x != 0.0));
        assert!(l[288..].iter().all(|&x| x == 0.0));
        assert!(!bank.is_active());
        // silenced, it starts over: the same strike renders the same samples
        bank.silence();
        m.power(57.0, (0, 0.0, 0.0), 0.36, 0.0, bank.powers_mut(36));
        bank.start(36, 0.0);
        let (mut l2, mut r2) = (vec![0.0f32; 512], vec![0.0f32; 512]);
        bank.process(&mut l2, &mut r2);
        assert_eq!((l, r), (l2, r2));
    }

    /// T-065: a voice rises with the hammer contact: over a contact `L` samples long its
    /// amplitude is $C(n/L)$ times the voice's without contact (the same noise, the same
    /// filters), silent at the strike's own sample and equal from the contact's end on.
    #[test]
    fn a_voice_rises_with_the_hammer_contact() {
        let m = model();
        let play = |len: f64| {
            let mut bank = AttackBank::new(&m, 48_000.0);
            m.power(57.0, (0, 0.0, 0.0), 0.36, 0.0, bank.powers_mut(36));
            bank.start(36, len);
            let (mut l, mut r) = (vec![0.0f32; 400], vec![0.0f32; 400]);
            bank.process(&mut l, &mut r);
            (l, r)
        };
        let (l0, r0) = play(0.0);
        let len = 96.5;
        let (l, r) = play(len);
        assert_eq!((l[0], r[0]), (0.0, 0.0));
        for n in 0..400 {
            let g = crate::piano::contact::hann_rise(n as f64 / len) as f32;
            for (x, x0) in [(l[n], l0[n]), (r[n], r0[n])] {
                assert!(
                    (x - g * x0).abs() <= 1e-6 * x0.abs().max(1e-12),
                    "sample {n}: {x} vs {g} · {x0}"
                );
            }
        }
        assert_eq!((&l[97..], &r[97..]), (&l0[97..], &r0[97..]));
    }
}
