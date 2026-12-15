//! The coefficient set for one sample rate: the [`Bank`] with delta-form coefficients and
//! gains, each key's [`Span`], and the excitation tables in bank order. Built off the audio thread.

use super::attack::AttackBank;
use super::quality::QualityProfile;
use core::ops::Range;
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::model_file::KEYS;

use super::edits::{NoteEdits, NoteField};
use super::model::{KeyModel, PianoModel};
use super::resonator::{Bank, PAD, Span, delta_coeff};
use super::tuning::{KeyTargets, key_cents, recorded_cents, recorded_hz};

/// Controls that require rebuilding the coefficients.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub quality: super::QualitySettings,
    /// Multiplier on free decay times.
    pub sustain: f32,
    /// Reference pitch in Hz.
    pub a4_hz: f32,
    /// Base tuning: recorded or computed from B.
    pub tuning: usize,
    /// Percent of the computed stretch to apply.
    pub stretch: f32,
    /// Historical temperament table index.
    pub temperament: usize,
    /// Pitch class of the temperament root, with C at zero.
    pub root: usize,
    /// Follow an MTS-ESP master when one is connected (T-049 D4).
    pub mts: bool,
    /// dB per octave of partial number added to every key's excitation (T-047 D3, *Voicing*).
    pub brightness: f32,
    /// Multiplier on damped decay times (T-047 D3).
    pub release: f32,
    /// Multiplier on the hammer contact time (T-047 D3).
    pub contact: f32,
}

impl Settings {
    pub const SUSTAIN_MIN: f32 = 0.25;
    pub const SUSTAIN_MAX: f32 = 4.0;
    pub const SUSTAIN_DEFAULT: f32 = 1.0;
    pub const A4_MIN: f32 = 415.0;
    pub const A4_MAX: f32 = 466.0;
    pub const A4_DEFAULT: f32 = 440.0;
    pub const TUNING_RECORDED: usize = 0;
    pub const TUNING_STRETCHED: usize = 1;
    /// The loaded Scala scale (T-049 D5); *Recorded* while none is loaded.
    pub const TUNING_SCALA: usize = 2;
    pub const TUNING_MIN: usize = Self::TUNING_RECORDED;
    pub const TUNING_MAX: usize = Self::TUNING_SCALA;
    pub const TUNING_DEFAULT: usize = Self::TUNING_RECORDED;
    pub const STRETCH_MIN: f32 = 0.0;
    pub const STRETCH_MAX: f32 = 200.0;
    pub const STRETCH_DEFAULT: f32 = 100.0;
    pub const TEMPERAMENT_MIN: usize = 0;
    pub const TEMPERAMENT_MAX: usize = 6;
    pub const TEMPERAMENT_DEFAULT: usize = 0;
    pub const ROOT_MIN: usize = 0;
    pub const ROOT_MAX: usize = 11;
    pub const ROOT_DEFAULT: usize = 0;
    pub const MTS_DEFAULT: bool = true;
    pub const BRIGHTNESS_MIN: f32 = -6.0;
    pub const BRIGHTNESS_MAX: f32 = 6.0;
    pub const BRIGHTNESS_DEFAULT: f32 = 0.0;
    pub const RELEASE_MIN: f32 = 0.25;
    pub const RELEASE_MAX: f32 = 4.0;
    pub const RELEASE_DEFAULT: f32 = 1.0;
    pub const CONTACT_MIN: f32 = 0.5;
    pub const CONTACT_MAX: f32 = 2.0;
    pub const CONTACT_DEFAULT: f32 = 1.0;
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            quality: Default::default(),
            sustain: Self::SUSTAIN_DEFAULT,
            a4_hz: Self::A4_DEFAULT,
            tuning: Self::TUNING_DEFAULT,
            stretch: Self::STRETCH_DEFAULT,
            temperament: Self::TEMPERAMENT_DEFAULT,
            root: Self::ROOT_DEFAULT,
            mts: Self::MTS_DEFAULT,
            brightness: Self::BRIGHTNESS_DEFAULT,
            release: Self::RELEASE_DEFAULT,
            contact: Self::CONTACT_DEFAULT,
        }
    }
}

const SYMP_DEFAULT_ETA: f64 = 0.25;
fn packed_modes(
    key: &KeyModel,
    quality: QualityProfile,
    cap: f64,
    ratio: f64,
) -> (Vec<usize>, Vec<usize>) {
    let mut primary = std::collections::BTreeMap::new();
    let partial = |i: usize| key.partial.get(i).copied().unwrap_or(1);
    let pol = |i: usize| key.polarisation.get(i).copied().unwrap_or(0);
    let eligible = |i: usize| {
        (key.modes[i].freq * ratio < cap
            || (quality.separate(partial(i)) && key.modes[i].freq < cap))
            && (pol(i) == 0 || quality.both_polarisations(partial(i)))
    };
    for i in (0..key.modes.len()).filter(|&i| eligible(i) && !quality.separate(partial(i))) {
        let s = key.component.get(i).copied().unwrap_or(0);
        let entry = primary.entry((partial(i), pol(i))).or_insert((s, i));
        *entry = (*entry).min((s, i));
    }
    let (symp, mut rest): (Vec<_>, Vec<_>) = (0..key.modes.len())
        .filter(|&i| {
            eligible(i)
                && primary
                    .get(&(partial(i), pol(i)))
                    .is_none_or(|&(_, j)| j == i)
        })
        .partition(|&i| {
            // Keep the existing sympathetic layout for retained lanes. A newly
            // admitted lane takes the same route as an in-band source.
            let raw = key.modes[i].freq;
            let route_hz = if raw >= cap { raw * ratio } else { raw };
            key.modes[i].bridge_decay > 0.
                && partial(i) <= quality.sympathetic_partials
                && route_hz < f64::from(quality.sympathetic_fmax_hz)
        });
    let has_breath = |i: usize| key.breath_excite_db.get(i).is_some_and(|&db| db > -199.0);
    rest.sort_by(|&a, &b| {
        has_breath(b)
            .cmp(&has_breath(a))
            .then_with(|| key.modes[a].decay.total_cmp(&key.modes[b].decay))
    });
    (symp, rest)
}
/// Everything rate-dependent the engine needs.
#[derive(Debug)]
pub struct CoeffSet {
    pub layout_hash: u64,
    pub real_mode_count: usize,
    pub quality: QualityProfile,
    pub engine_rate: f64,
    pub rate_factor: usize,
    pub symp_rate_div: usize,
    pub replacement_noise: Option<Box<AttackBank>>,
    /// Built for offline rendering: installed at once, without the real-time crossfade (D7).
    pub offline: bool,

    /// All modes of all keys.
    pub bank: Bank,
    /// The compact sympathetic prefix, including its single pad at the end.
    pub symp_total: usize,
    pub symp_ranges: Vec<Range<usize>>,
    pub alpha_base: Vec<f32>,
    /// Per key, the padded span of modes outside the sympathetic prefix.
    pub rest_spans: Vec<Span>,
    /// Per key, the number of real modes in its rest span.
    pub rest_modes: Vec<usize>,
    /// Excitation in dB, `[layer][bank mode]`: `excite_db[v * bank.len() + i]`.
    pub excite_db: Vec<f32>,
    /// Per mode, dB per velocity step below the first layer: the level slope plus the mode's
    /// tilt (format v4, T-035), so that there `E = E[0] + d · below_db` with `d ≤ 0`.
    pub below_db: Vec<f32>,
    /// Per mode, the larger of its two output gains' magnitudes (for the activity bound).
    pub gain_abs: Vec<f32>,
    /// Modes retained by the layout but muted by the current tuning.
    pub muted: Vec<bool>,
    /// Linear pedal-down string excitation in bank order, including padding.
    pub breath_amp: Vec<f32>,
    /// Whether a key has any unmuted pedal-down excitation.
    pub breath_has_any: [bool; KEYS],
    /// Per key, the padded prefix length of its rest span containing any unmuted pedal-down
    /// excitation (a multiple of [`PAD`], `0` when all breath modes live in the sympathetic prefix
    /// or the key has none).
    pub breath_rest_len: [usize; KEYS],
    /// Per key, the factor on its hammer contact time (instrument × note, T-047).
    pub contact: Vec<f64>,
    /// Per key, its level edit in dB (T-047), which the attack follows too (T-063).
    pub level: Vec<f32>,
    /// The MIDI velocities of the strike-level table (T-010 D4).
    pub level_v: Vec<f64>,
    /// Per key, its strike level in dB at each of [`Self::level_v`]:
    /// `level_db[k * level_v.len() + g]`.
    pub level_db: Vec<f32>,
    #[cfg(test)]
    pub settings: Settings,
    #[cfg(test)]
    ratios: Vec<f64>,
    #[cfg(test)]
    pub drop_probe: Option<super::exchange::DropProbe>,
}

impl Default for CoeffSet {
    fn default() -> Self {
        Self {
            layout_hash: Default::default(),
            real_mode_count: Default::default(),
            quality: Default::default(),
            engine_rate: Default::default(),
            rate_factor: Default::default(),
            symp_rate_div: Default::default(),
            replacement_noise: Default::default(),
            offline: false,
            bank: Bank::default(),
            symp_total: 0,
            symp_ranges: Vec::new(),
            alpha_base: Vec::new(),
            rest_spans: Vec::new(),
            rest_modes: Vec::new(),
            excite_db: Vec::new(),
            below_db: Vec::new(),
            gain_abs: Vec::new(),
            muted: Vec::new(),
            breath_amp: Vec::new(),
            breath_has_any: [false; KEYS],
            breath_rest_len: [0; KEYS],
            contact: Vec::new(),
            level: Vec::new(),
            level_v: Vec::new(),
            level_db: Vec::new(),
            #[cfg(test)]
            settings: Settings::default(),
            #[cfg(test)]
            ratios: Vec::new(),
            #[cfg(test)]
            drop_probe: None,
        }
    }
}

impl Clone for CoeffSet {
    fn clone(&self) -> Self {
        Self {
            layout_hash: self.layout_hash,
            real_mode_count: self.real_mode_count,
            quality: self.quality,
            engine_rate: self.engine_rate,
            rate_factor: self.rate_factor,
            symp_rate_div: self.symp_rate_div,
            replacement_noise: self.replacement_noise.clone(),
            offline: self.offline,
            bank: self.bank.clone(),
            symp_total: self.symp_total,
            symp_ranges: self.symp_ranges.clone(),
            alpha_base: self.alpha_base.clone(),
            rest_spans: self.rest_spans.clone(),
            rest_modes: self.rest_modes.clone(),
            excite_db: self.excite_db.clone(),
            below_db: self.below_db.clone(),
            gain_abs: self.gain_abs.clone(),
            muted: self.muted.clone(),
            breath_amp: self.breath_amp.clone(),
            breath_has_any: self.breath_has_any,
            breath_rest_len: self.breath_rest_len,
            contact: self.contact.clone(),
            level: self.level.clone(),
            level_v: self.level_v.clone(),
            level_db: self.level_db.clone(),
            #[cfg(test)]
            settings: self.settings,
            #[cfg(test)]
            ratios: self.ratios.clone(),
            #[cfg(test)]
            drop_probe: None,
        }
    }
}

impl CoeffSet {
    /// Builds for `fs` and `settings`. Downward tuning can admit additional modes. Upward tuning mutes lanes in place. Allocates.
    #[cfg(test)]
    pub fn new(model: &PianoModel, fs: f64, settings: &Settings) -> Self {
        Self::with_targets(model, fs, settings, None)
    }

    #[cfg(test)]
    /// As [`Self::new`], with each key that has a target in `targets` moved there (T-049): its
    /// first partial to the target, all its other modes by the same ratio. Allocates.
    pub fn with_targets(
        model: &PianoModel,
        fs: f64,
        settings: &Settings,
        targets: Option<&KeyTargets>,
    ) -> Self {
        Self::build(model, fs, settings, targets, None)
    }

    /// As [`Self::with_targets`], with per-note edits on top (T-047 D1, D2): each composes with
    /// the instrument-wide value of its quantity. With no edits (or only neutral ones) the set
    /// is bit-identical to one built without. Allocates.
    pub fn build(
        model: &PianoModel,
        fs: f64,
        settings: &Settings,
        targets: Option<&KeyTargets>,
        edits: Option<&NoteEdits>,
    ) -> Self {
        let quality = settings.quality.resolve(false);
        let rate_factor = quality.engine_rate_cap.factor_for(fs);
        let fs = fs / rate_factor as f64;
        let mut hash = DefaultHasher::new();
        fs.to_bits().hash(&mut hash);
        rate_factor.hash(&mut hash);
        let cap = quality.cutoff(fs / 2.);
        let edit =
            |k: usize, field: NoteField| edits.map_or(field.neutral(), |e| e.key_value(k, field));
        let tuning = f64::from(settings.a4_hz) / f64::from(Settings::A4_DEFAULT);
        let target = key_cents(model, settings);
        let sustain = f64::from(settings.sustain);
        let ratios: Vec<_> = (0..model.keys.len())
            .map(|k| {
                let shift = target[k] - recorded_cents(model, k);
                let external = targets.and_then(|t| t.key_hz(k, f64::from(settings.a4_hz)));
                let tuning = if let Some(hz) = external {
                    hz / recorded_hz(model, k)
                } else if shift == 0.0 {
                    // Retain the legacy A4 multiplier when there is no per-key adjustment.
                    tuning
                } else {
                    (shift / 1200.0).exp2() * tuning
                };
                let cents = f64::from(edit(k, NoteField::Tune));
                if cents == 0.0 {
                    tuning
                } else {
                    tuning * (cents / 1200.0).exp2()
                }
            })
            .collect();
        let mut symp_count = 0;
        let mut symp_ranges = Vec::with_capacity(model.keys.len());
        let mut kept = Vec::with_capacity(model.keys.len());
        for (key, &ratio) in model.keys.iter().zip(&ratios) {
            let (symp, rest) = packed_modes(key, quality, cap, ratio);
            symp.hash(&mut hash);
            rest.hash(&mut hash);
            symp_ranges.push(symp_count..symp_count + symp.len());
            symp_count += symp.len();
            kept.push((symp, rest));
        }
        let symp_total = symp_count.div_ceil(PAD) * PAD;
        let symp_rate_div = if quality.sympathetic_partials > 0
            && f64::from(quality.sympathetic_fmax_hz) < fs / 10.
        {
            quality.sympathetic_rate.divisor()
        } else {
            1
        };
        symp_total.hash(&mut hash);
        symp_rate_div.hash(&mut hash);
        let mut rest_spans = Vec::with_capacity(kept.len());
        let mut start = symp_total;
        for (_, rest) in &kept {
            let len = rest.len().div_ceil(PAD) * PAD;
            rest_spans.push(Span {
                start,
                len,
                ..Span::default()
            });
            start += len;
        }
        let total = start;
        let layers = model.layers.len();
        let mut bank = Bank::zeros(total);
        let mut excite_db = vec![0.0; layers * total];
        let mut below_db = vec![0.0; total];
        let mut gain_abs = vec![0.0; total];
        let mut muted = vec![false; total];
        let mut breath_amp = vec![0.0; total];
        let mut breath_has_any = [false; KEYS];
        let mut breath_rest_len = [0; KEYS];
        let mut alpha_base = vec![0.0; symp_total];
        let mut contact = Vec::with_capacity(kept.len());
        let mut levels = Vec::with_capacity(kept.len());
        for (k, (key, (symp, rest))) in model.keys.iter().zip(&kept).enumerate() {
            let tuning = ratios[k];
            let sustain = sustain * f64::from(edit(k, NoteField::Sustain));
            let release = f64::from(
                NoteField::Release.compose(settings.release, edit(k, NoteField::Release)),
            );
            let level = edit(k, NoteField::Level);
            levels.push(level);
            let brightness =
                NoteField::Brightness.compose(settings.brightness, edit(k, NoteField::Brightness));
            contact.push(f64::from(
                NoteField::Contact.compose(settings.contact, edit(k, NoteField::Contact)),
            ));
            let n = key.modes.len();
            // Sum each merged component group once per layer, in linear excitation power.
            let mut merged = std::collections::BTreeMap::new();
            for (i, &partial) in key.partial.iter().enumerate() {
                if quality.separate(partial) || key.modes[i].freq * tuning >= cap {
                    continue;
                }
                let pol = key.polarisation.get(i).copied().unwrap_or(0);
                if pol > 0 && !quality.both_polarisations(partial) {
                    continue;
                }
                let power = merged
                    .entry((partial, pol))
                    .or_insert_with(|| vec![0.0_f64; layers]);
                for (v, p) in power.iter_mut().enumerate() {
                    let db = key.excite_db[v * n + i];
                    if db.is_finite() && db > -199. {
                        *p += (f64::from(db) * DB_POWER).exp();
                    }
                }
            }
            let prefix = symp_ranges[k].clone().zip(symp.iter().copied());
            let other = (rest_spans[k].start..).zip(rest.iter().copied());
            for (b, i) in prefix.chain(other) {
                let m = &key.modes[i];
                let freq = m.freq * tuning;
                let fs = if b < symp_total {
                    fs / symp_rate_div as f64
                } else {
                    fs
                };
                if freq >= cap.min(fs / 2.) {
                    muted[b] = true;
                    continue;
                }
                if let Some(&edb) = key.breath_excite_db.get(i).filter(|&&db| db > -199.0) {
                    let amp = 10f64.powf((f64::from(edb) + f64::from(level)) / 20.0) as f32;
                    breath_amp[b] = amp;
                    if amp > 0.0 {
                        breath_has_any[k] = true;
                        if b >= rest_spans[k].start {
                            let end = (b - rest_spans[k].start + 1).div_ceil(PAD) * PAD;
                            breath_rest_len[k] = breath_rest_len[k].max(end);
                        }
                    }
                }
                let free = m.decay / sustain;
                if b < symp_total {
                    let bridge = (m.bridge_decay / sustain).min(free).max(0.0);
                    alpha_base[b] = (2.0 * SYMP_DEFAULT_ETA * bridge).sqrt() as f32;
                }
                let (cr, ci) = delta_coeff(free, freq, fs);
                let damped = if release == 1.0 {
                    m.damped
                } else {
                    m.damped / release
                };
                let (dr, di) = delta_coeff(damped.max(free), freq, fs);
                bank.cr[b] = cr as f32;
                bank.ci[b] = ci as f32;
                bank.dr[b] = dr as f32;
                bank.di[b] = di as f32;
                let [l_re, l_im, r_re, r_im] = m.gain;
                bank.g0r[b] = l_re;
                bank.g0n[b] = -l_im;
                bank.g1r[b] = r_re;
                bank.g1n[b] = -r_im;
                gain_abs[b] = l_re.hypot(l_im).max(r_re.hypot(r_im));
                // T-047: level and brightness add to every layer; zero adds keep the table exact
                let voicing = if brightness == 0.0 {
                    level
                } else {
                    let p = key.partial.get(i).map_or(1.0, |&p| f32::from(p));
                    level + brightness * p.log2()
                };
                let folded = key
                    .partial
                    .get(i)
                    .and_then(|&p| merged.get(&(p, key.polarisation.get(i).copied().unwrap_or(0))));
                for v in 0..layers {
                    let db = folded.map_or(key.excite_db[v * n + i], |power| {
                        if power[v] > 0. {
                            (10. * power[v].log10()) as f32
                        } else {
                            -200.
                        }
                    });
                    excite_db[v * total + b] = db + voicing;
                }
                let tilt = key
                    .tilt_db_per_velocity
                    .get(i)
                    .map_or(0.0, |&t| f64::from(t));
                below_db[b] = (model.below_first_db_per_velocity + tilt) as f32;
            }
        }
        let mut set = Self {
            quality,
            rate_factor,
            engine_rate: fs,
            layout_hash: hash.finish(),
            replacement_noise: AttackBank::new(model.attack.as_ref(), model.noises.as_ref(), fs)
                .map(Box::new),
            offline: false,
            symp_rate_div,
            real_mode_count: symp_count + kept.iter().map(|(_, r)| r.len()).sum::<usize>(),
            bank,
            symp_total,
            symp_ranges,
            alpha_base,
            rest_spans,
            rest_modes: kept.iter().map(|(_, rest)| rest.len()).collect(),
            excite_db,
            below_db,
            gain_abs,
            muted,
            breath_amp,
            breath_has_any,
            breath_rest_len,
            contact,
            level: levels,
            level_v: level_velocities(&model.layers),
            level_db: Vec::new(),
            #[cfg(test)]
            settings: *settings,
            #[cfg(test)]
            ratios,
            #[cfg(test)]
            drop_probe: None,
        };
        set.level_db = set.levels(model);
        set
    }

    /// All actual modes of the key, in bank order.
    pub fn key_modes(&self, k: usize) -> impl Iterator<Item = usize> {
        let start = self.rest_spans[k].start;
        self.symp_ranges[k]
            .clone()
            .chain(start..start + self.rest_modes[k])
    }

    /// Bank indices paired with their source model index, for assertions on the coefficients.
    #[cfg(test)]
    pub(crate) fn indexed_modes(
        &self,
        k: usize,
        key: &KeyModel,
        fs: f64,
    ) -> impl Iterator<Item = (usize, usize)> {
        let (symp, rest) = packed_modes(
            key,
            self.quality,
            self.quality.cutoff(fs / 2.),
            self.ratios[k],
        );
        let start = self.rest_spans[k].start;
        self.symp_ranges[k]
            .clone()
            .zip(symp)
            .chain((start..start + self.rest_modes[k]).zip(rest))
    }

    /// The excitation in dB of bank mode `b` for the velocity weights `(j, w, below)` of
    /// [`PianoModel::velocity_weights`].
    #[inline]
    pub fn excite(&self, j: usize, w: f64, below: f64, b: usize) -> f64 {
        let total = self.bank.len();
        let lo = f64::from(self.excite_db[j * total + b]);
        if w > 0.0 {
            let hi = f64::from(self.excite_db[(j + 1) * total + b]);
            (1.0 - w) * lo + w * hi
        } else if below < 0.0 {
            // below the first layer only: there `w = 0`; above it the tilt is not touched, so
            // an extreme table value cannot reach those notes (0 · ∞)
            lo + below * f64::from(self.below_db[b])
        } else {
            lo
        }
    }

    /// Each key's strike level at [`Self::level_v`]: $10\log_{10}\sum_b \lvert G_b\rvert^2
    /// 10^{E_b/10}$ over its sounding modes, both mics ($-\infty$ for a key without modes).
    pub(crate) fn levels(&self, model: &PianoModel) -> Vec<f32> {
        let points = self.level_v.len();
        let weights: Vec<_> = self
            .level_v
            .iter()
            .map(|&v| model.velocity_weights(v))
            .collect();
        let mut out = Vec::with_capacity(self.rest_spans.len() * points);
        let mut power = vec![0.0f64; points];
        let b = &self.bank;
        for k in 0..self.rest_spans.len() {
            power.fill(0.0);
            for i in self.key_modes(k) {
                if self.muted[i] {
                    continue;
                }
                let gain = f64::from(b.g0r[i]).powi(2)
                    + f64::from(b.g0n[i]).powi(2)
                    + f64::from(b.g1r[i]).powi(2)
                    + f64::from(b.g1n[i]).powi(2);
                for (p, &(j, w, below)) in power.iter_mut().zip(&weights) {
                    *p += gain * (self.excite(j, w, below, i) * DB_POWER).exp();
                }
            }
            out.extend(power.iter().map(|&p| (10.0 * p.log10()) as f32));
        }
        out
    }

    /// Key `k`'s level table.
    fn level_table(&self, k: usize) -> &[f32] {
        let n = self.level_v.len();
        &self.level_db[k * n..(k + 1) * n]
    }

    /// Key `k`'s strike level in dB at MIDI velocity `vel`, linear between the table's points
    /// and held above the last.
    pub fn level_at(&self, k: usize, vel: f64) -> f64 {
        let (v, table) = (&self.level_v, self.level_table(k));
        let g = v.partition_point(|&x| x <= vel);
        if g == 0 {
            return f64::from(table[0]);
        }
        if g == v.len() {
            return f64::from(table[g - 1]);
        }
        let (lo, hi) = (f64::from(table[g - 1]), f64::from(table[g]));
        let t = (vel - v[g - 1]) / (v[g] - v[g - 1]);
        if t == 0.0 { lo } else { lo + t * (hi - lo) }
    }

    /// The highest velocity at or below `vel` whose strike level is `drop` dB below that of
    /// `vel` on key `k` (T-010 D4), linear between the table's points; 0 if even velocity 0 is
    /// louder, `vel` itself for a key without modes. Never allocates.
    pub fn softer(&self, k: usize, vel: f64, drop: f64) -> f64 {
        let vel = vel.clamp(0.0, 127.0);
        let top = self.level_at(k, vel);
        if !top.is_finite() {
            return vel;
        }
        let target = top - drop;
        let (v, table) = (&self.level_v, self.level_table(k));
        let (mut hi_v, mut hi_l) = (vel, top);
        for g in (0..v.partition_point(|&x| x <= vel)).rev() {
            let l = f64::from(table[g]);
            if v[g] < hi_v && l <= target {
                return v[g] + (target - l) / (hi_l - l) * (hi_v - v[g]);
            }
            (hi_v, hi_l) = (v[g], l);
        }
        0.0
    }
}

/// `ln(10) / 10`: a power ratio is `exp(dB · DB_POWER)`.
const DB_POWER: f64 = core::f64::consts::LN_10 / 10.0;

/// Points of the strike-level table below the model's first layer (T-010 D4).
const LEVEL_BELOW: usize = 4;

/// The velocities of the strike-level table: [`LEVEL_BELOW`] evenly from 0 to the first layer,
/// then the layers and the midpoint between each two (on the shipped model the table is then
/// within 0.1 dB of the exact level).
fn level_velocities(layers: &[f64]) -> Vec<f64> {
    let first = layers[0].max(0.0);
    let mut v: Vec<f64> = (0..LEVEL_BELOW)
        .map(|i| first * i as f64 / LEVEL_BELOW as f64)
        .filter(|&v| v < first)
        .collect();
    for (i, &l) in layers.iter().enumerate() {
        if i > 0 {
            v.push(0.5 * (layers[i - 1] + l));
        }
        v.push(l);
    }
    v
}

#[cfg(test)]
mod tests;
