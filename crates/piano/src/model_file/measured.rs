//! `model = "measured-modal"`: partials fitted to recordings (T-015, T-042, T-050, T-035).

use super::*;

/// Upper bound of the tilt's slope (dB per octave per velocity step; T-035's fit: at most 0.33).
pub const MAX_TILT_DB_PER_OCTAVE_PER_VELOCITY: f64 = 10.0;
/// The excitation of `measured-modal`: the strike spread over a hammer contact (T-042).
pub const EXCITATION_KIND: &str = "hann_contact";
/// Longest hammer contact `key.contact_s` may hold (s).
pub const MAX_CONTACT_S: f32 = 0.010;

/// Manifest fields specific to `model = "measured-modal"`.
#[derive(Debug, Clone, PartialEq)]
pub struct MeasuredManifest {
    /// V: velocity layers.
    pub velocity_layers: usize,
    /// One name per component (S).
    pub components: Vec<String>,
    /// How a note-on excites the modes.
    pub excitation: Excitation,
    /// How the modes reach the channels.
    pub output: Output,
}

impl MeasuredManifest {
    pub(super) fn check(&self, m: &PianoManifest) -> Result<()> {
        if self.velocity_layers == 0 {
            return invalid!("velocity_layers must be positive");
        }
        if self.components.len() != m.max_strings || !self.components.iter().all(|s| nonempty(s)) {
            return invalid!("components must name each of the {} strings", m.max_strings);
        }
        if self.excitation.kind != EXCITATION_KIND {
            return invalid!(
                "excitation.kind must be \"{EXCITATION_KIND}\", got {:?}",
                self.excitation.kind
            );
        }
        let slope = self.excitation.below_first_layer_db_per_velocity;
        if !(slope.is_finite() && (0.0..=MAX_BELOW_FIRST_DB_PER_VELOCITY).contains(&slope)) {
            return invalid!(
                "excitation.below_first_layer_db_per_velocity must be finite and in [0, {MAX_BELOW_FIRST_DB_PER_VELOCITY}]"
            );
        }
        let knots = &self.excitation.below_first_layer_tilt_knots;
        let last_midi = f64::from(FIRST_MIDI) + (KEYS - 1) as f64;
        if knots.is_empty()
            || !knots
                .iter()
                .all(|&k| k.is_finite() && (f64::from(FIRST_MIDI)..=last_midi).contains(&k))
            || !knots.windows(2).all(|w| w[0] < w[1])
        {
            return invalid!(
                "excitation.below_first_layer_tilt_knots must be a non-empty, strictly increasing list of MIDI keys {FIRST_MIDI}-{last_midi}"
            );
        }
        let tilt = &self
            .excitation
            .below_first_layer_tilt_db_per_octave_per_velocity;
        if tilt.len() != knots.len()
            || !tilt
                .iter()
                .all(|&t| t.is_finite() && (0.0..=MAX_TILT_DB_PER_OCTAVE_PER_VELOCITY).contains(&t))
        {
            return invalid!(
                "excitation.below_first_layer_tilt_db_per_octave_per_velocity must be one finite value in [0, {MAX_TILT_DB_PER_OCTAVE_PER_VELOCITY}] per knot"
            );
        }
        let pivot = self.excitation.below_first_layer_tilt_pivot_octaves;
        if !(pivot.is_finite() && pivot >= 0.0 && pivot <= (m.max_partials as f64).log2()) {
            return invalid!(
                "excitation.below_first_layer_tilt_pivot_octaves must be finite and in [0, log2(max_partials)]"
            );
        }
        if self.output.kind != "re_complex_gain" {
            return invalid!(
                "output.kind must be \"re_complex_gain\", got {:?}",
                self.output.kind
            );
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawMeasuredManifest {
    format: String,
    format_version: i64,
    model: String,
    name: String,
    model_version: String,
    units: String,
    reference_rate_hz: u32,
    keys: Keys,
    max_strings: usize,
    polarisations: usize,
    max_partials: usize,
    velocity_layers: usize,
    channels: usize,
    channel_names: Vec<String>,
    components: Vec<String>,
    excitation: Excitation,
    output: Output,
    damper: Damper,
    license: String,
    sources: Vec<Source>,
    fit: Fit,
    #[serde(default)]
    golden: Option<GoldenSpec>,
    #[serde(default)]
    attack: Option<RawMeasuredAttackSpec>,
    #[serde(default)]
    noises: Option<NoisesSpec>,
    tensors: BTreeMap<String, TensorEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawMeasuredAttackSpec {
    kind: String,
    step_s: f64,
}

/// `[excitation]` for `model = "measured-modal"`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Excitation {
    /// `"hann_contact"`.
    pub kind: String,
    /// Slope below the first layer, dB per MIDI velocity step (≥ 0).
    pub below_first_layer_db_per_velocity: f64,
    /// MIDI keys of the tilt's slope curve: non-empty, strictly increasing, within 21–108.
    pub below_first_layer_tilt_knots: Vec<f64>,
    /// The tilt's slope at each knot, dB per octave of partial number per MIDI velocity step (≥ 0).
    pub below_first_layer_tilt_db_per_octave_per_velocity: Vec<f64>,
    /// The tilt's pivot `c`, octaves of partial number (≥ 0): partial `2^c` keeps its level.
    pub below_first_layer_tilt_pivot_octaves: f64,
}

impl Excitation {
    /// The tilt's slope at MIDI key `midi` (dB per octave per velocity step): linear between the
    /// knots, held outside them.
    pub fn tilt_at(&self, midi: f64) -> f64 {
        let k = &self.below_first_layer_tilt_knots;
        let v = &self.below_first_layer_tilt_db_per_octave_per_velocity;
        let upper = k.partition_point(|&x| x <= midi);
        if upper == 0 {
            return v[0];
        }
        if upper == k.len() {
            return v[k.len() - 1];
        }
        let lo = upper - 1;
        let w = (midi - k[lo]) / (k[upper] - k[lo]);
        (1.0 - w) * v[lo] + w * v[upper]
    }

    /// The tilt of a 1-based partial given the key's slope from [Self::tilt_at].
    pub fn partial_tilt(&self, slope: f64, partial: usize) -> f32 {
        (slope * ((partial as f64).log2() - self.below_first_layer_tilt_pivot_octaves)) as f32
    }
}

/// `[output]` for `model = "measured-modal"`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Output {
    /// `"re_complex_gain"`.
    pub kind: String,
}

/// Tensors specific to `model = "measured-modal"`.
#[derive(Debug, Clone, PartialEq)]
pub struct MeasuredModel {
    contact_s: Array<f32>,
    decay: Array<f32>,
    damped_decay: Array<f32>,
    excite_db: Array<f32>,
    out_gain: Array<f32>,
    velocity_layers: Array<f32>,
}

impl MeasuredModel {
    /// `key.contact_s` [V, K]: hammer contact time (s) per velocity layer and key.
    pub fn contact_s(&self) -> &Array<f32> {
        &self.contact_s
    }
    /// `partial.decay` [K, S, Q, P]: free decay rate (1/s).
    pub fn decay(&self) -> &Array<f32> {
        &self.decay
    }
    /// `partial.damped_decay` [K, S, P]: decay rate with the damper down (1/s).
    pub fn damped_decay(&self) -> &Array<f32> {
        &self.damped_decay
    }
    /// `partial.excite_db` [V, K, S, Q, P]: excitation per velocity layer (dB).
    pub fn excite_db(&self) -> &Array<f32> {
        &self.excite_db
    }
    /// `partial.out_gain` [C, K, S, Q, P, 2]: complex response per channel (re, im).
    pub fn out_gain(&self) -> &Array<f32> {
        &self.out_gain
    }
    /// `velocity.layers` [V]: MIDI velocity of each layer, strictly increasing.
    pub fn velocity_layers(&self) -> &Array<f32> {
        &self.velocity_layers
    }

    pub(super) fn read(
        file: &TensorFile,
        m: &PianoManifest,
        mm: &MeasuredManifest,
    ) -> Result<Self> {
        let (k, s, q, p) = (
            Some(KEYS),
            Some(m.max_strings),
            Some(m.polarisations),
            Some(m.max_partials),
        );
        let c = Some(m.channels);
        let v = Some(mm.velocity_layers);
        Ok(Self {
            contact_s: file.take("key.contact_s", &[v, k])?,
            decay: file.take("partial.decay", &[k, s, q, p])?,
            damped_decay: file.take("partial.damped_decay", &[k, s, p])?,
            excite_db: file.take("partial.excite_db", &[v, k, s, q, p])?,
            out_gain: file.take("partial.out_gain", &[c, k, s, q, p, Some(2)])?,
            velocity_layers: file.take("velocity.layers", &[v])?,
        })
    }

    pub(super) fn check_values(
        &self,
        model: &PianoModelV8,
        mm: &MeasuredManifest,
        nyquist: f64,
    ) -> Result<()> {
        let m = &model.manifest;
        let (ns, nq, np) = (m.max_strings, m.polarisations, m.max_partials);
        if model
            .n_partials
            .data()
            .iter()
            .any(|&n| n == 0 || usize::from(n) > np)
        {
            return invalid!("string.n_partials must be in 1..={np}");
        }
        let layers = self.velocity_layers.data();
        let in_range = layers
            .iter()
            .all(|&l| l.is_finite() && l > 0.0 && l <= 127.0);
        if !in_range || layers.windows(2).any(|w| w[1] <= w[0]) {
            return invalid!("velocity.layers must increase strictly within (0, 127]");
        }
        let max_excitation_db = 20.0 * f64::from(f32::MAX).log10();
        let excitation = &mm.excitation;
        let (v, c) = (mm.velocity_layers, m.channels);
        for k in 0..KEYS {
            let slope = excitation.tilt_at(f64::from(FIRST_MIDI) + k as f64);
            for s in 0..ns {
                let n = usize::from(model.n_partials.at(&[k, s]));
                for p in 0..np {
                    let at = || {
                        format!(
                            "key {}, string {}, partial {}",
                            usize::from(FIRST_MIDI) + k,
                            s + 1,
                            p + 1
                        )
                    };
                    let excite: Vec<f32> = (0..v)
                        .flat_map(|l| (0..nq).map(move |qq| (l, qq)))
                        .map(|(l, qq)| self.excite_db.at(&[l, k, s, qq, p]))
                        .collect();
                    let gains: Vec<f32> = (0..c)
                        .flat_map(|cc| {
                            (0..nq).flat_map(move |qq| (0..2).map(move |r| [cc, k, s, qq, p, r]))
                        })
                        .map(|i| self.out_gain.at(&i))
                        .collect();
                    let damped = self.damped_decay.at(&[k, s, p]);
                    if p < n {
                        for qq in 0..nq {
                            let f = model.freq_hz.at(&[k, s, qq, p]);
                            let d = self.decay.at(&[k, s, qq, p]);
                            if !(f > 0.0 && f64::from(f) < nyquist) {
                                return invalid!(
                                    "partial.freq_hz at {} is {f}; must be in (0, {nyquist})",
                                    at()
                                );
                            }
                            if !(d.is_finite() && d > 0.0) {
                                return invalid!("partial.decay at {} must be positive", at());
                            }
                            if damped.is_nan() || damped < d {
                                return invalid!(
                                    "partial.damped_decay at {} is below the free decay",
                                    at()
                                );
                            }
                        }
                        if !damped.is_finite() {
                            return invalid!("partial.damped_decay at {} must be finite", at());
                        }
                        if !excite.iter().all(|x| x.is_finite()) {
                            return invalid!("partial.excite_db at {} must be finite", at());
                        }
                        let tilt = excitation.partial_tilt(slope, p + 1);
                        let below =
                            (excitation.below_first_layer_db_per_velocity + f64::from(tilt)) as f32;
                        let soft_gain_db = (f64::from(layers[0]) * -f64::from(below)).max(0.0);
                        if excite.iter().any(|&db| f64::from(db) > max_excitation_db)
                            || excite[..nq]
                                .iter()
                                .any(|&db| f64::from(db) + soft_gain_db > max_excitation_db)
                        {
                            return invalid!(
                                "partial.excite_db at {}: excitation exceeds the f32 amplitude limit",
                                at()
                            );
                        }
                        if !gains.iter().all(|x| x.is_finite()) {
                            return invalid!("partial.out_gain at {} must be finite", at());
                        }
                    } else {
                        let zero = (0..nq).all(|qq| {
                            model.freq_hz.at(&[k, s, qq, p]) == 0.0
                                && self.decay.at(&[k, s, qq, p]) == 0.0
                        }) && damped == 0.0
                            && excite.iter().chain(&gains).all(|&x| x == 0.0);
                        if !zero {
                            return invalid!(
                                "invalid partial at {} (beyond n_partials) must be zero in every table",
                                at()
                            );
                        }
                    }
                }
            }
        }
        if let Some(i) = self
            .contact_s
            .data()
            .iter()
            .position(|&t| !(t > 0.0 && t <= MAX_CONTACT_S))
        {
            let (l, k) = (i / KEYS, i % KEYS);
            return invalid!(
                "key.contact_s at layer {}, key {} is {}; must be in (0, {MAX_CONTACT_S}] s",
                l + 1,
                usize::from(FIRST_MIDI) + k,
                self.contact_s.data()[i]
            );
        }
        Ok(())
    }
}

pub(super) const MEASURED_TABLES: [&str; 9] = [
    "key.has_damper",
    "key.contact_s",
    "string.n_partials",
    "partial.freq_hz",
    "partial.decay",
    "partial.damped_decay",
    "partial.excite_db",
    "partial.out_gain",
    "velocity.layers",
];

pub(super) const ATTACK_TABLES_MEASURED: [&str; 3] =
    ["attack.keys", "attack.band_hz", "attack.power_db"];

pub(super) fn parse(text: &str) -> Result<PianoManifest> {
    let raw: RawMeasuredManifest = decode_manifest(text)?;
    if raw.format_version == 11 {
        return invalid!("format_version 11 requires physical hammer pulses");
    }
    Ok(PianoManifest {
        format: raw.format,
        format_version: raw.format_version,
        model: raw.model,
        name: raw.name,
        model_version: raw.model_version,
        units: raw.units,
        reference_rate_hz: raw.reference_rate_hz,
        keys: raw.keys,
        max_strings: raw.max_strings,
        polarisations: raw.polarisations,
        max_partials: raw.max_partials,
        channels: raw.channels,
        channel_names: raw.channel_names,
        kind: ManifestKind::Measured(MeasuredManifest {
            velocity_layers: raw.velocity_layers,
            components: raw.components,
            excitation: raw.excitation,
            output: raw.output,
        }),
        damper: raw.damper,
        license: raw.license,
        sources: raw.sources,
        fit: raw.fit,
        golden: raw.golden,
        attack: raw.attack.map(|a| AttackSpec {
            kind: a.kind,
            step_s: a.step_s,
            below_first_db_per_velocity: None,
            fitted_for_board: FittedBoard::Modal,
        }),
        board_response: None,
        noises: raw.noises,
        tensors: raw.tensors,
    })
}
