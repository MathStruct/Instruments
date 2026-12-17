//! The piano model file, `format = "piano-modal"`, `format_version = 8, 9, 10 or 11`, supporting both
//! `model = "measured-modal"` (T-015, v2: T-042, v3: T-050, v4: T-035, v5: T-063, v6: T-057)
//! and `model = "physical"` (T-058 / T-067: coupled physical strings, nonlinear hammer, passive
//! modal soundboard, optional refitted parametric knock and mechanical noises; T-060 / v8: the
//! optional `[phantom]` longitudinal modes of the bass; v10 / T-092: `strings = "uncoupled"`;
//! `docs/architecture/piano-model-file.md`).
//!
//! The Julia writer (`InstrumentsTraining.PianoModelFile`) applies the same checks; keep the two
//! lists equal.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use serde::Deserialize;

use instruments_model_format::{
    Array, Error, GOLDEN_FILE, MANIFEST_FILE, MODEL_FILE, Result, TensorEntry, TensorFile,
    decode_manifest, invalid, read_file,
};

/// Enforce the discovery limit again at selection time, even if a file changed.
pub(crate) fn read_manifest(dir: &Path) -> Result<String> {
    const LIMIT: u64 = 256 * 1024;
    let path = dir.join(MANIFEST_FILE);
    if !path
        .metadata()
        .map_err(|source| Error::Io {
            path: path.clone(),
            source,
        })?
        .is_file()
    {
        return invalid!("Missing manifest.toml");
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&path)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|source| Error::Io { path, source })?;
    if bytes.len() as u64 > LIMIT {
        return invalid!("Manifest exceeds 256 KiB");
    }
    String::from_utf8(bytes).map_err(|_| Error::Invalid("manifest.toml is not UTF-8".into()))
}

/// The format name this module reads.
pub const FORMAT: &str = "piano-modal";
/// The newest `format_version` this module reads (8 through 11 are accepted).
pub const FORMAT_VERSION: i64 = 11;
const LEGACY_FORMAT_VERSION: i64 = 8;
/// The first `format_version` with the physical model's `strings` field (T-092).
const STRINGS_FORMAT_VERSION: i64 = 10;
const BOARD_RESPONSE_IR: &str = "board_response.ir";
/// Upper bound of `below_first_layer_db_per_velocity` and `attack.below_first_db_per_velocity`.
pub const MAX_BELOW_FIRST_DB_PER_VELOCITY: f64 = 10.0;
/// Upper bound of the tilt's slope (dB per octave per velocity step; T-035's fit: at most 0.33).
pub const MAX_TILT_DB_PER_OCTAVE_PER_VELOCITY: f64 = 10.0;

/// `attack.kind`: the knock and ring as noise in bands (T-063 / T-058 D5).
pub const ATTACK_KIND: &str = "noise_bands";
/// Longest `attack.step_s` (s).
pub const MAX_ATTACK_STEP_S: f64 = 0.1;
/// Loudest `attack.power_db` (dB re unit-power noise).
pub const MAX_ATTACK_DB: f32 = 60.0;

/// `model` value for the measured-modal piano.
pub const MODEL_MEASURED: &str = "measured-modal";
/// `model` value for the physical piano.
pub const MODEL_PHYSICAL: &str = "physical";
/// `phantom.kind`: the longitudinal modes of the bass strings (T-060).
pub const PHANTOM_KIND: &str = "longitudinal_modes";
/// Most phantom modes per key (`phantom.max_modes`, T-060).
pub const MAX_PHANTOM_MODES: usize = 8;
/// Highest `phantom.dc_block_hz` (T-060).
pub const MAX_PHANTOM_DC_BLOCK_HZ: f64 = 100.0;
/// Backward-compatible alias for [`MODEL_MEASURED`].
pub const MODEL_KIND: &str = MODEL_MEASURED;
/// The excitation of `measured-modal`: the strike spread over a hammer contact (T-042).
pub const EXCITATION_KIND: &str = "hann_contact";
/// Longest hammer contact `key.contact_s` may hold (s).
pub const MAX_CONTACT_S: f32 = 0.010;
/// MIDI note of the first key (A0).
pub const FIRST_MIDI: u8 = 21;
/// Number of keys.
pub const KEYS: usize = 88;
/// Maximum strings per key for a physical piano.
pub const MAX_PHYSICAL_STRINGS: usize = 3;

/// `manifest.toml` of a v8–v11 piano model. Unknown fields are refused.
#[derive(Debug, Clone, PartialEq)]
pub struct PianoManifest {
    /// `"piano-modal"`.
    pub format: String,
    /// Format version, 8, 9, 10 or 11.
    pub format_version: i64,
    /// `"measured-modal"` or `"physical"`.
    pub model: String,
    /// Model name, e.g. `"salamander-c5"`.
    pub name: String,
    /// Date of the fit.
    pub model_version: String,
    /// `"SI"`: Hz, 1/s, s.
    pub units: String,
    /// Rate of the fit and of the golden vectors; frequencies are below its Nyquist.
    pub reference_rate_hz: u32,
    /// The keyboard: `first_midi = 21`, `count = 88`.
    pub keys: Keys,
    /// S: strings (physical) or fitted components (measured-modal).
    pub max_strings: usize,
    /// Q: polarisations (2 for physical, 1 for measured-modal).
    pub polarisations: usize,
    /// P: maximum partials per string.
    pub max_partials: usize,
    /// C: output channels (virtual mics).
    pub channels: usize,
    /// One name per channel.
    pub channel_names: Vec<String>,
    /// Model-kind-specific manifest fields.
    pub kind: ManifestKind,
    /// Damper parameters.
    pub damper: Damper,
    /// SPDX licence of the model (ADR-0007).
    pub license: String,
    /// What it was fitted from.
    pub sources: Vec<Source>,
    /// Provenance of the fit.
    pub fit: Fit,
    /// Present exactly when the directory has `golden.safetensors`.
    pub golden: Option<GoldenSpec>,
    /// The parametric attack (T-063 / T-058 D5), present exactly when the file has the `attack.*` tensors.
    pub attack: Option<AttackSpec>,
    /// Optional stereo convolution response (physical v9).
    pub board_response: Option<BoardResponseSpec>,
    /// Mechanical noises (T-057), present exactly when the file has the `noise.*` tensors.
    pub noises: Option<NoisesSpec>,
    /// Generated by the writer: every tensor of `model.safetensors`.
    pub tensors: BTreeMap<String, TensorEntry>,
}

impl PianoManifest {
    /// Returns the measured-modal manifest fields when `model == "measured-modal"`.
    pub fn measured(&self) -> Option<&MeasuredManifest> {
        match &self.kind {
            ManifestKind::Measured(m) => Some(m),
            ManifestKind::Physical(_) => None,
        }
    }

    /// Returns the physical manifest fields when `model == "physical"`.
    pub fn physical(&self) -> Option<&PhysicalManifest> {
        match &self.kind {
            ManifestKind::Physical(p) => Some(p),
            ManifestKind::Measured(_) => None,
        }
    }

    /// Whether this manifest describes a physical piano model.
    pub fn is_physical(&self) -> bool {
        matches!(self.kind, ManifestKind::Physical(_))
    }
}

/// Model-kind-specific manifest fields.
#[derive(Debug, Clone, PartialEq)]
pub enum ManifestKind {
    Measured(MeasuredManifest),
    Physical(PhysicalManifest),
}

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

/// How a physical model's strings meet the bridge (T-092, format v10).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PhysicalStrings {
    /// Every string is coupled through the bridge admittance (T-058, the default).
    #[default]
    Coupled,
    /// The strings advance independently with fitted two-stage decays; only the undamped
    /// keys' sympathetic bridge couples them (requires `coupled_soundboard_modes = 0`).
    Uncoupled,
}

/// Manifest fields specific to `model = "physical"`.
#[derive(Debug, Clone, PartialEq)]
pub struct PhysicalManifest {
    /// `strings` (format v10; [`PhysicalStrings::Coupled`] when absent).
    pub strings: PhysicalStrings,
    /// M: total soundboard modes.
    pub soundboard_modes: usize,
    /// Number of low soundboard modes two-way coupled to the bridge (`0..=M`).
    pub coupled_soundboard_modes: usize,
    /// Velocity-to-hammer-speed law `[velocity]`.
    pub velocity: VelocitySpec,
    /// Bridge admittance and broadband continuum radiation `[bridge]`.
    pub bridge: BridgeSpec,
    /// The longitudinal modes of the bass `[phantom]` (T-060), present exactly when the file
    /// has the `phantom.*` tensors.
    pub phantom: Option<PhantomSpec>,
}

/// `[velocity]` for `model = "physical"`: `v_H = v_min * (v_max / v_min)^((vel/127)^gamma)`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VelocitySpec {
    /// Hammer speed at minimal positive velocity (m/s, > 0).
    pub v_min: f64,
    /// Hammer speed at MIDI velocity 127 (m/s, > v_min).
    pub v_max: f64,
    /// Curve exponent (> 0).
    pub gamma: f64,
}

/// `[bridge]` for `model = "physical"`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BridgeSpec {
    /// Flat resistive bridge admittance `Y_0` (s/kg, >= 0).
    pub y0: f64,
    /// Broadband direct bridge-to-mic gain per channel.
    pub direct_gain: Vec<f64>,
}

/// `[phantom]` for `model = "physical"` (T-060): the longitudinal modes of the bass strings.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhantomSpec {
    /// `"longitudinal_modes"`.
    pub kind: String,
    /// R: most phantom modes per key, 1..=[`MAX_PHANTOM_MODES`].
    pub max_modes: usize,
    /// Transverse partials below this frequency drive the longitudinal resonators (Hz).
    pub max_partial_hz: f64,
    /// The even-parity drive is DC-blocked at this frequency (Hz).
    pub dc_block_hz: f64,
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPhysicalManifest {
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
    channels: usize,
    channel_names: Vec<String>,
    soundboard_modes: usize,
    coupled_soundboard_modes: usize,
    #[serde(default)]
    strings: Option<PhysicalStrings>,
    velocity: VelocitySpec,
    bridge: BridgeSpec,
    #[serde(default)]
    phantom: Option<PhantomSpec>,
    damper: Damper,
    license: String,
    sources: Vec<Source>,
    fit: Fit,
    #[serde(default)]
    golden: Option<GoldenSpec>,
    #[serde(default)]
    attack: Option<RawPhysicalAttackSpec>,
    #[serde(default)]
    board_response: Option<BoardResponseSpec>,
    #[serde(default)]
    noises: Option<NoisesSpec>,
    tensors: BTreeMap<String, TensorEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPhysicalAttackSpec {
    kind: String,
    step_s: f64,
    below_first_db_per_velocity: f64,
    fitted_for_board: Option<FittedBoard>,
}

/// `[keys]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keys {
    /// 21.
    pub first_midi: i64,
    /// 88.
    pub count: i64,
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

/// `[damper]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Damper {
    /// The damped rates are a placeholder, not fitted.
    pub placeholder: bool,
    /// The placeholder's T60 (s), if any.
    #[serde(default)]
    pub damped_t60_s: Option<f64>,
}

/// One entry of `[[sources]]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// Name of the source.
    pub name: String,
    /// Its licence.
    pub license: String,
    /// Author.
    #[serde(default)]
    pub author: Option<String>,
    /// Where it is.
    #[serde(default)]
    pub url: Option<String>,
    /// Checksum of the data used.
    #[serde(default)]
    pub sha256: Option<String>,
    /// Attribution line.
    #[serde(default)]
    pub attribution: Option<String>,
}

/// `[fit]`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fit {
    /// Git commit of the fitting code.
    pub commit: String,
    /// SHA-256 of `training/Manifest.toml`.
    pub julia_manifest_sha256: String,
    /// Tasks that produced the fit.
    pub tasks: Vec<String>,
    /// Final loss, if one applies.
    #[serde(default)]
    pub loss: Option<f64>,
}

/// `[golden]`: how the golden vectors are compared.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoldenSpec {
    /// Rate of the golden output.
    pub rate_hz: u32,
    /// Length of the golden output.
    pub seconds: f64,
    /// Tolerance: max abs error relative to the output's peak.
    pub max_abs_error_rel_peak: f64,
    /// Block sizes the engine must match at.
    pub block_sizes: Vec<usize>,
}

impl GoldenSpec {
    /// Number of output samples, `round(rate_hz · seconds)`.
    pub fn samples(&self) -> usize {
        (f64::from(self.rate_hz) * self.seconds).round() as usize
    }
}

/// Sample rate and duration of the physical board's stereo impulse response.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoardResponseSpec {
    pub rate_hz: u32,
    pub seconds: f64,
}

/// Board family used to fit the physical strike knock.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FittedBoard {
    #[default]
    Modal,
    Convolution,
}

/// `[attack]`: after each note-on, noise in bands per channel.
#[derive(Debug, Clone, PartialEq)]
pub struct AttackSpec {
    /// `"noise_bands"`.
    pub kind: String,
    /// Time between the envelope's points (s), in (0, 0.1].
    pub step_s: f64,
    /// Velocity extrapolation slope below the first layer (dB per MIDI step): `Some` for
    /// `physical`, `None` for `measured-modal` (which uses `[excitation]`).
    pub below_first_db_per_velocity: Option<f64>,
    pub fitted_for_board: FittedBoard,
}

/// The attack's tables.
#[derive(Debug, Clone, PartialEq)]
pub struct Attack {
    velocities: Option<Array<f32>>,
    keys: Array<u8>,
    band_hz: Array<f32>,
    power_db: Array<f32>,
}

impl Attack {
    /// `attack.velocities` [Va], present on `model = "physical"`.
    pub fn velocities(&self) -> Option<&Array<f32>> {
        self.velocities.as_ref()
    }
    /// `attack.keys` [K'].
    pub fn keys(&self) -> &Array<u8> {
        &self.keys
    }
    /// `attack.band_hz` [B].
    pub fn band_hz(&self) -> &Array<f32> {
        &self.band_hz
    }
    /// `attack.power_db` [V, K', C, B, T].
    pub fn power_db(&self) -> &Array<f32> {
        &self.power_db
    }
}

/// Mechanical noise metadata from the `[noises]` table.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoisesSpec {
    /// Noise representation, `"noise_bands"`.
    pub kind: String,
    /// Time between envelope points, in seconds.
    pub step_s: f64,
    /// Fraction of release amplitude that tracks squared strike velocity.
    pub release_vel_track: f64,
    /// Release attenuation per second the key was held.
    pub release_hold_decay_db_per_s: f64,
    /// Maximum hold-dependent release attenuation.
    pub release_max_hold_decay_db: f64,
    /// Rise time of the pedal-down string excitation, in seconds.
    pub pedal_breath_rise_s: f64,
}

/// Validated mechanical noise tables.
#[derive(Debug, Clone, PartialEq)]
pub struct NoisesTables {
    band_hz: Array<f32>,
    release_keys: Array<u8>,
    release_power_db: Array<f32>,
    pedal_down_power_db: Array<f32>,
    pedal_up_power_db: Array<f32>,
    pedal_breath_excite_db: Array<f32>,
}

impl NoisesTables {
    /// `noise.band_hz`.
    pub fn band_hz(&self) -> &Array<f32> {
        &self.band_hz
    }
    /// `noise.release_keys`.
    pub fn release_keys(&self) -> &Array<u8> {
        &self.release_keys
    }
    /// `noise.release_power_db`.
    pub fn release_power_db(&self) -> &Array<f32> {
        &self.release_power_db
    }
    /// `noise.pedal_down_power_db`.
    pub fn pedal_down_power_db(&self) -> &Array<f32> {
        &self.pedal_down_power_db
    }
    /// `noise.pedal_up_power_db`.
    pub fn pedal_up_power_db(&self) -> &Array<f32> {
        &self.pedal_up_power_db
    }
    /// `noise.pedal_breath_excite_db`.
    pub fn pedal_breath_excite_db(&self) -> &Array<f32> {
        &self.pedal_breath_excite_db
    }
}

/// A fitted curve over the keys (documentation and editing; the engine uses the tables).
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    /// Strictly increasing knots (MIDI keys).
    pub knots: Vec<f32>,
    /// Values at the knots.
    pub values: Vec<f32>,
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
}

/// Tensors specific to `model = "physical"`.
#[derive(Debug, Clone, PartialEq)]
pub struct PhysicalModel {
    pub(crate) pulses: Option<Array<f32>>,
    n_strings: Array<u8>,
    modal_mass_kg: Array<f32>,
    hammer_mass_kg: Array<f32>,
    felt_k: Array<f32>,
    felt_p: Array<f32>,
    felt_alpha: Array<f32>,
    strike_pos: Array<f32>,
    width_ratio: Array<f32>,
    pol_angle: Array<f32>,
    uc_felt_scale: Array<f32>,
    sigma_int: Array<f32>,
    sigma_damped: Array<f32>,
    bridge_gamma: Array<f32>,
    soundboard_freq_hz: Array<f32>,
    soundboard_sigma: Array<f32>,
    soundboard_bridge_mu: Array<f32>,
    soundboard_out_gain: Array<f32>,
    phantom: Option<PhantomModel>,
}

impl PhysicalModel {
    /// `key.n_strings` [K]: strings per key (1..=S).
    pub fn n_strings(&self) -> &Array<u8> {
        &self.n_strings
    }
    /// `key.modal_mass_kg` [K]: string modal mass (kg).
    pub fn modal_mass_kg(&self) -> &Array<f32> {
        &self.modal_mass_kg
    }
    /// `key.hammer_mass_kg` [K]: hammer mass (kg).
    pub fn hammer_mass_kg(&self) -> &Array<f32> {
        &self.hammer_mass_kg
    }
    /// `key.felt_k` [K]: nonlinear felt stiffness `K`.
    pub fn felt_k(&self) -> &Array<f32> {
        &self.felt_k
    }
    /// `key.felt_p` [K]: felt stiffness exponent `p > 1`.
    pub fn felt_p(&self) -> &Array<f32> {
        &self.felt_p
    }
    /// `key.felt_alpha` [K]: Hunt–Crossley hysteresis parameter `α >= 0`.
    pub fn felt_alpha(&self) -> &Array<f32> {
        &self.felt_alpha
    }
    /// `key.strike_pos` [K]: relative strike position `x_0 / L ∈ (0, 0.5)`.
    pub fn strike_pos(&self) -> &Array<f32> {
        &self.strike_pos
    }
    /// `key.width_ratio` [K]: hammer width ratio `w_H / L >= 0`.
    pub fn width_ratio(&self) -> &Array<f32> {
        &self.width_ratio
    }
    /// `key.pol_angle` [K]: vertical/horizontal strike angle `[0, π/2]`.
    pub fn pol_angle(&self) -> &Array<f32> {
        &self.pol_angle
    }
    /// `key.uc_felt_scale` [K]: una corda soft-felt stiffness scale `(0, 1]`.
    pub fn uc_felt_scale(&self) -> &Array<f32> {
        &self.uc_felt_scale
    }
    /// `partial.sigma_int` [K, S, Q, P]: intrinsic wire decay rate (1/s).
    pub fn sigma_int(&self) -> &Array<f32> {
        &self.sigma_int
    }
    /// `partial.sigma_damped` [K, S, Q, P]: damped decay rate (1/s).
    pub fn sigma_damped(&self) -> &Array<f32> {
        &self.sigma_damped
    }
    /// `partial.bridge_gamma` [K, S, Q, P]: bridge coupling coefficient.
    pub fn bridge_gamma(&self) -> &Array<f32> {
        &self.bridge_gamma
    }
    /// `soundboard.freq_hz` [M]: soundboard mode frequencies (Hz).
    pub fn soundboard_freq_hz(&self) -> &Array<f32> {
        &self.soundboard_freq_hz
    }
    /// `soundboard.sigma` [M]: soundboard mode decay rates (1/s).
    pub fn soundboard_sigma(&self) -> &Array<f32> {
        &self.soundboard_sigma
    }
    /// `soundboard.bridge_mu` [M]: soundboard bridge-coupling mobilities (0 beyond `n_coupled`).
    pub fn soundboard_bridge_mu(&self) -> &Array<f32> {
        &self.soundboard_bridge_mu
    }
    /// `soundboard.out_gain` [C, M, 2]: complex radiation gains (re, im).
    pub fn soundboard_out_gain(&self) -> &Array<f32> {
        &self.soundboard_out_gain
    }
    /// The `[phantom]` tensors (T-060), present exactly when the manifest has `[phantom]`.
    pub fn phantom(&self) -> Option<&PhantomModel> {
        self.phantom.as_ref()
    }
}

/// The `[phantom]` tensors of a `physical` model (T-060): the longitudinal modes of the bass.
#[derive(Debug, Clone, PartialEq)]
pub struct PhantomModel {
    spec: PhantomSpec,
    n_modes: Array<u8>,
    freq_hz: Array<f32>,
    sigma: Array<f32>,
    gain: Array<f32>,
    parity: Array<u8>,
}

impl PhantomModel {
    /// The manifest's `[phantom]` spec.
    pub fn spec(&self) -> &PhantomSpec {
        &self.spec
    }
    /// `phantom.n_modes` [K]: longitudinal modes per key (`0..=max_modes`).
    pub fn n_modes(&self) -> &Array<u8> {
        &self.n_modes
    }
    /// `phantom.freq_hz` [K, R]: longitudinal mode frequencies (Hz).
    pub fn freq_hz(&self) -> &Array<f32> {
        &self.freq_hz
    }
    /// `phantom.sigma` [K, R]: longitudinal mode decay rates (1/s).
    pub fn sigma(&self) -> &Array<f32> {
        &self.sigma
    }
    /// `phantom.gain` [K, R]: longitudinal mode output gains.
    pub fn gain(&self) -> &Array<f32> {
        &self.gain
    }
    /// `phantom.parity` [K, R]: 0 even, 1 odd.
    pub fn parity(&self) -> &Array<u8> {
        &self.parity
    }
}

/// Model-kind-specific validated tensors.
#[derive(Debug, Clone, PartialEq)]
pub enum ModelData {
    Measured(Box<MeasuredModel>),
    Physical(Box<PhysicalModel>),
}

/// A validated v8 or v9 piano model (`measured-modal` or `physical`). Indices are 0-based: key `k` is
/// MIDI `21 + k`.
#[derive(Debug, Clone, PartialEq)]
pub struct PianoModelV8 {
    manifest: PianoManifest,
    has_damper: Array<u8>,
    n_partials: Array<u16>,
    freq_hz: Array<f32>,
    data: ModelData,
    curves: BTreeMap<String, Curve>,
    attack: Option<Attack>,
    board_response: Option<Array<f32>>,
    noises: Option<NoisesTables>,
}

/// Parses a manifest: first the format, version and model kind (so an old file gets a clear
/// message), then the full schema for that kind, then the field values.
pub fn parse_manifest(text: &str) -> Result<PianoManifest> {
    let table: toml::Table = decode_manifest(text)?;
    match table.get("format_version").and_then(|v| v.as_integer()) {
        Some(LEGACY_FORMAT_VERSION | 9 | 10 | FORMAT_VERSION) => {}
        other => {
            return invalid!(
                "format_version must be {LEGACY_FORMAT_VERSION}, 9, 10 or {FORMAT_VERSION}, got {other:?}"
            );
        }
    }
    match table.get("format").and_then(|v| v.as_str()) {
        Some(FORMAT) => {}
        other => return invalid!("format must be \"{FORMAT}\", got {other:?}"),
    }
    let m = match table.get("model").and_then(|v| v.as_str()) {
        Some(MODEL_MEASURED) => {
            let raw: RawMeasuredManifest = decode_manifest(text)?;
            if raw.format_version == 11 {
                return invalid!("format_version 11 requires physical hammer pulses");
            }
            PianoManifest {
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
            }
        }
        Some(MODEL_PHYSICAL) => {
            // The `[phantom]` table's fields first, so its schema errors name it (as the Julia
            // writer's `check_fields` does); serde's own refusal is the backstop.
            if let Some(t) = table.get("phantom") {
                check_phantom_fields(t)?;
            }
            if let Some(strings) = table.get("strings") {
                if table.get("format_version").and_then(|v| v.as_integer())
                    < Some(STRINGS_FORMAT_VERSION)
                {
                    return invalid!("strings requires format_version {STRINGS_FORMAT_VERSION}");
                }
                if !matches!(strings.as_str(), Some("coupled" | "uncoupled")) {
                    return invalid!("strings must be \"coupled\" or \"uncoupled\", got {strings}");
                }
            }
            let raw: RawPhysicalManifest = decode_manifest(text)?;
            if raw.format_version == 11
                && (raw.strings.is_some()
                    || raw
                        .attack
                        .as_ref()
                        .is_some_and(|a| a.fitted_for_board.is_some())
                    || raw.reference_rate_hz != 48000
                    || raw.board_response.is_some())
            {
                return invalid!("format_version 11 requires v8 physical fields and 48000 Hz");
            }
            if raw.strings == Some(PhysicalStrings::Uncoupled) && raw.coupled_soundboard_modes != 0
            {
                return invalid!(
                    "strings = \"uncoupled\" requires coupled_soundboard_modes = 0, got {}",
                    raw.coupled_soundboard_modes
                );
            }
            if raw.format_version == LEGACY_FORMAT_VERSION
                && (raw.board_response.is_some()
                    || raw
                        .attack
                        .as_ref()
                        .is_some_and(|a| a.fitted_for_board.is_some()))
            {
                return invalid!(
                    "board_response and attack.fitted_for_board require format_version 9"
                );
            }
            PianoManifest {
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
                kind: ManifestKind::Physical(PhysicalManifest {
                    strings: raw.strings.unwrap_or_default(),
                    soundboard_modes: raw.soundboard_modes,
                    coupled_soundboard_modes: raw.coupled_soundboard_modes,
                    velocity: raw.velocity,
                    bridge: raw.bridge,
                    phantom: raw.phantom,
                }),
                damper: raw.damper,
                license: raw.license,
                sources: raw.sources,
                fit: raw.fit,
                golden: raw.golden,
                attack: raw.attack.map(|a| AttackSpec {
                    kind: a.kind,
                    step_s: a.step_s,
                    below_first_db_per_velocity: Some(a.below_first_db_per_velocity),
                    fitted_for_board: a.fitted_for_board.unwrap_or_default(),
                }),
                board_response: raw.board_response,
                noises: raw.noises,
                tensors: raw.tensors,
            }
        }
        other => {
            return invalid!(
                "model must be \"{MODEL_MEASURED}\" or \"{MODEL_PHYSICAL}\", got {other:?}"
            );
        }
    };
    check_manifest(&m)?;
    Ok(m)
}

fn nonempty(s: &str) -> bool {
    !s.trim().is_empty()
}

/// The `[phantom]` table's own fields (`check_fields` of the Julia writer): only the four known
/// keys, all of them required.
fn check_phantom_fields(value: &toml::Value) -> Result<()> {
    let Some(t) = value.as_table() else {
        return invalid!("phantom must be a table");
    };
    for key in t.keys() {
        if !matches!(
            key.as_str(),
            "kind" | "max_modes" | "max_partial_hz" | "dc_block_hz"
        ) {
            return invalid!("unknown field `phantom.{key}`");
        }
    }
    for field in ["kind", "max_modes", "max_partial_hz", "dc_block_hz"] {
        if !t.contains_key(field) {
            return invalid!("missing field `phantom.{field}`");
        }
    }
    Ok(())
}

fn finite_pos(x: f64) -> bool {
    x.is_finite() && x > 0.0
}

fn finite_nonneg(x: f64) -> bool {
    x.is_finite() && x >= 0.0
}

fn check_manifest(m: &PianoManifest) -> Result<()> {
    if !nonempty(&m.name) || !nonempty(&m.model_version) {
        return invalid!("name and model_version must be non-empty");
    }
    if m.units != "SI" {
        return invalid!("units must be \"SI\", got {:?}", m.units);
    }
    if m.reference_rate_hz == 0 {
        return invalid!("reference_rate_hz must be positive");
    }
    if m.keys.first_midi != i64::from(FIRST_MIDI) || m.keys.count != KEYS as i64 {
        return invalid!("keys must be first_midi = {FIRST_MIDI}, count = {KEYS}");
    }
    for (name, n) in [
        ("max_strings", m.max_strings),
        ("polarisations", m.polarisations),
        ("max_partials", m.max_partials),
        ("channels", m.channels),
    ] {
        if n == 0 {
            return invalid!("{name} must be positive");
        }
    }
    if m.channel_names.len() != m.channels || !m.channel_names.iter().all(|s| nonempty(s)) {
        return invalid!(
            "channel_names must name each of the {} channels",
            m.channels
        );
    }

    match &m.kind {
        ManifestKind::Measured(mm) => {
            if mm.velocity_layers == 0 {
                return invalid!("velocity_layers must be positive");
            }
            if mm.components.len() != m.max_strings || !mm.components.iter().all(|s| nonempty(s)) {
                return invalid!("components must name each of the {} strings", m.max_strings);
            }
            if mm.excitation.kind != EXCITATION_KIND {
                return invalid!(
                    "excitation.kind must be \"{EXCITATION_KIND}\", got {:?}",
                    mm.excitation.kind
                );
            }
            let slope = mm.excitation.below_first_layer_db_per_velocity;
            if !(slope.is_finite() && (0.0..=MAX_BELOW_FIRST_DB_PER_VELOCITY).contains(&slope)) {
                return invalid!(
                    "excitation.below_first_layer_db_per_velocity must be finite and in [0, {MAX_BELOW_FIRST_DB_PER_VELOCITY}]"
                );
            }
            let knots = &mm.excitation.below_first_layer_tilt_knots;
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
            let tilt = &mm
                .excitation
                .below_first_layer_tilt_db_per_octave_per_velocity;
            if tilt.len() != knots.len()
                || !tilt.iter().all(|&t| {
                    t.is_finite() && (0.0..=MAX_TILT_DB_PER_OCTAVE_PER_VELOCITY).contains(&t)
                })
            {
                return invalid!(
                    "excitation.below_first_layer_tilt_db_per_octave_per_velocity must be one finite value in [0, {MAX_TILT_DB_PER_OCTAVE_PER_VELOCITY}] per knot"
                );
            }
            let pivot = mm.excitation.below_first_layer_tilt_pivot_octaves;
            if !(pivot.is_finite() && pivot >= 0.0 && pivot <= (m.max_partials as f64).log2()) {
                return invalid!(
                    "excitation.below_first_layer_tilt_pivot_octaves must be finite and in [0, log2(max_partials)]"
                );
            }
            if mm.output.kind != "re_complex_gain" {
                return invalid!(
                    "output.kind must be \"re_complex_gain\", got {:?}",
                    mm.output.kind
                );
            }
        }
        ManifestKind::Physical(pm) => {
            if !(1..=MAX_PHYSICAL_STRINGS).contains(&m.max_strings) {
                return invalid!(
                    "max_strings for physical model must be in 1..={MAX_PHYSICAL_STRINGS}"
                );
            }
            if m.polarisations != 2 {
                return invalid!("polarisations for physical model must be 2");
            }
            if m.channels != 2 {
                return invalid!("channels for physical model must be 2");
            }
            if pm.soundboard_modes == 0 {
                return invalid!("soundboard_modes must be positive");
            }
            if pm.coupled_soundboard_modes > pm.soundboard_modes {
                return invalid!(
                    "coupled_soundboard_modes must be in 0..=soundboard_modes ({})",
                    pm.soundboard_modes
                );
            }
            if !finite_pos(pm.velocity.v_min) {
                return invalid!("velocity.v_min must be positive");
            }
            if !(finite_pos(pm.velocity.v_max) && pm.velocity.v_max > pm.velocity.v_min) {
                return invalid!("velocity.v_max must be finite and > velocity.v_min");
            }
            if !finite_pos(pm.velocity.gamma) {
                return invalid!("velocity.gamma must be positive");
            }
            if !finite_nonneg(pm.bridge.y0) {
                return invalid!("bridge.y0 must be finite and >= 0");
            }
            if pm.bridge.direct_gain.len() != m.channels
                || !pm.bridge.direct_gain.iter().all(|x| x.is_finite())
            {
                return invalid!("bridge.direct_gain must have one finite value per channel");
            }
            if let Some(spec) = &pm.phantom {
                if spec.kind != PHANTOM_KIND {
                    return invalid!(
                        "phantom.kind must be \"{PHANTOM_KIND}\", got {:?}",
                        spec.kind
                    );
                }
                if !(1..=MAX_PHANTOM_MODES).contains(&spec.max_modes) {
                    return invalid!(
                        "phantom.max_modes must be an integer in 1..={MAX_PHANTOM_MODES}, got {}",
                        spec.max_modes
                    );
                }
                let nyquist = f64::from(m.reference_rate_hz) / 2.0;
                if !(spec.max_partial_hz.is_finite()
                    && spec.max_partial_hz > 0.0
                    && spec.max_partial_hz < nyquist)
                {
                    return invalid!("phantom.max_partial_hz must be finite and in (0, {nyquist})");
                }
                if !(spec.dc_block_hz.is_finite()
                    && spec.dc_block_hz > 0.0
                    && spec.dc_block_hz <= MAX_PHANTOM_DC_BLOCK_HZ)
                {
                    return invalid!(
                        "phantom.dc_block_hz must be finite and in (0, {MAX_PHANTOM_DC_BLOCK_HZ}]"
                    );
                }
            }
        }
    }

    if m.damper.damped_t60_s.is_some_and(|t| !finite_pos(t)) {
        return invalid!("damper.damped_t60_s must be positive");
    }
    if !nonempty(&m.license) {
        return invalid!("license must be non-empty (ADR-0007)");
    }
    if m.sources.is_empty()
        || !m
            .sources
            .iter()
            .all(|s| nonempty(&s.name) && nonempty(&s.license))
    {
        return invalid!(
            "sources must be a non-empty list, each with a name and a licence (ADR-0007)"
        );
    }
    if !nonempty(&m.fit.commit) || !nonempty(&m.fit.julia_manifest_sha256) {
        return invalid!("fit.commit and fit.julia_manifest_sha256 must be non-empty");
    }
    if !m.fit.tasks.iter().all(|s| nonempty(s)) {
        return invalid!("fit.tasks entries must be non-empty");
    }
    if let Some(board) = m.board_response {
        let samples = f64::from(board.rate_hz) * board.seconds;
        if board.rate_hz == 0 || !samples.is_finite() || samples.round() < 1.0 {
            return invalid!("board_response rate_hz and seconds must describe a nonempty IR");
        }
    }
    if let Some(a) = &m.attack {
        if a.fitted_for_board == FittedBoard::Convolution && m.board_response.is_none() {
            return invalid!("attack.fitted_for_board = \"convolution\" requires [board_response]");
        }
        if a.kind != ATTACK_KIND {
            return invalid!("attack.kind must be \"{ATTACK_KIND}\", got {:?}", a.kind);
        }
        if !(finite_pos(a.step_s) && a.step_s <= MAX_ATTACK_STEP_S) {
            return invalid!("attack.step_s must be in (0, {MAX_ATTACK_STEP_S}]");
        }
        if m.is_physical() {
            let slope = a
                .below_first_db_per_velocity
                .expect("physical attack spec parsed with below_first_db_per_velocity");
            if !(slope.is_finite() && (0.0..=MAX_BELOW_FIRST_DB_PER_VELOCITY).contains(&slope)) {
                return invalid!(
                    "attack.below_first_db_per_velocity must be finite and in [0, {MAX_BELOW_FIRST_DB_PER_VELOCITY}]"
                );
            }
        }
    }
    if let Some(n) = &m.noises {
        if n.kind != "noise_bands" {
            return invalid!("noises.kind must be \"noise_bands\"");
        }
        if !(finite_pos(n.step_s) && n.step_s <= 0.1) {
            return invalid!("noises.step_s must be in (0, 0.1]");
        }
        for (field, value, max) in [
            ("release_vel_track", n.release_vel_track, 1.0),
            (
                "release_hold_decay_db_per_s",
                n.release_hold_decay_db_per_s,
                20.0,
            ),
            (
                "release_max_hold_decay_db",
                n.release_max_hold_decay_db,
                60.0,
            ),
            ("pedal_breath_rise_s", n.pedal_breath_rise_s, 0.2),
        ] {
            if !(0.0..=max).contains(&value) {
                return invalid!("noises.{field} must be finite and in [0, {max}]");
            }
        }
    }
    if let Some(g) = &m.golden {
        if g.rate_hz == 0 || !finite_pos(g.seconds) || !finite_pos(g.max_abs_error_rel_peak) {
            return invalid!(
                "golden: rate_hz, seconds and max_abs_error_rel_peak must be positive"
            );
        }
        if g.block_sizes.is_empty() || g.block_sizes.contains(&0) {
            return invalid!("golden.block_sizes must be a non-empty list of positive sizes");
        }
    }
    Ok(())
}

const MEASURED_TABLES: [&str; 9] = [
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

const PHYSICAL_TABLES: [&str; 20] = [
    "key.n_strings",
    "key.has_damper",
    "key.modal_mass_kg",
    "key.hammer_mass_kg",
    "key.felt_k",
    "key.felt_p",
    "key.felt_alpha",
    "key.strike_pos",
    "key.width_ratio",
    "key.pol_angle",
    "key.uc_felt_scale",
    "string.n_partials",
    "partial.freq_hz",
    "partial.sigma_int",
    "partial.sigma_damped",
    "partial.bridge_gamma",
    "soundboard.freq_hz",
    "soundboard.sigma",
    "soundboard.bridge_mu",
    "soundboard.out_gain",
];

const ATTACK_TABLES_MEASURED: [&str; 3] = ["attack.keys", "attack.band_hz", "attack.power_db"];
const ATTACK_TABLES_PHYSICAL: [&str; 4] = [
    "attack.velocities",
    "attack.keys",
    "attack.band_hz",
    "attack.power_db",
];

const NOISE_TABLES: [&str; 6] = [
    "noise.band_hz",
    "noise.release_keys",
    "noise.release_power_db",
    "noise.pedal_down_power_db",
    "noise.pedal_up_power_db",
    "noise.pedal_breath_excite_db",
];

/// The `[phantom]` tensors (T-060), present exactly when the manifest has `[phantom]`.
const PHANTOM_TENSORS: [&str; 5] = [
    "phantom.n_modes",
    "phantom.freq_hz",
    "phantom.sigma",
    "phantom.gain",
    "phantom.parity",
];
const MAX_NOISE_DB: f32 = 60.0;

/// `curve.<name>.knots` / `curve.<name>.values` → (name, part).
fn curve_part(tensor: &str) -> Option<(&str, &str)> {
    let rest = tensor.strip_prefix("curve.")?;
    let (name, part) = rest.rsplit_once('.')?;
    let ok = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    (ok && (part == "knots" || part == "values")).then_some((name, part))
}

impl PianoModelV8 {
    /// Loads and validates `dir/manifest.toml` and `dir/model.safetensors`. Also checks that the
    /// manifest has a `[golden]` table exactly when `dir/golden.safetensors` exists.
    pub fn load(dir: &Path) -> Result<Self> {
        let manifest = read_manifest(dir)?;
        let model = read_file(dir.join(MODEL_FILE))?;
        let m = Self::from_bytes(&manifest, &model)?;
        match (m.manifest.golden.is_some(), dir.join(GOLDEN_FILE).is_file()) {
            (true, false) => invalid!("[golden] table without {GOLDEN_FILE}"),
            (false, true) => invalid!("{GOLDEN_FILE} without a [golden] table in the manifest"),
            _ => Ok(m),
        }
    }

    /// Validates a manifest's text and the bytes of `model.safetensors`.
    pub fn from_bytes(manifest: &str, model: &[u8]) -> Result<Self> {
        let m = parse_manifest(manifest)?;
        let file = TensorFile::parse(MODEL_FILE, model)?;
        if file.header() != m.tensors {
            return invalid!("the manifest's [tensors] table does not match {MODEL_FILE}");
        }
        let phys = m.is_physical();
        let phantom_on = m.physical().is_some_and(|pm| pm.phantom.is_some());
        let tables: &[&str] = if phys {
            &PHYSICAL_TABLES
        } else {
            &MEASURED_TABLES
        };
        let attack_tables: &[&str] = if phys {
            &ATTACK_TABLES_PHYSICAL
        } else {
            &ATTACK_TABLES_MEASURED
        };
        for name in file.names() {
            if name == "hammer.pulse" && m.format_version == 11 {
                continue;
            }
            if name == BOARD_RESPONSE_IR {
                if m.board_response.is_none() {
                    return invalid!("{MODEL_FILE}: tensor `{name}` without [board_response]");
                }
            } else if PHANTOM_TENSORS.contains(&name) {
                if !phantom_on {
                    return invalid!("{MODEL_FILE}: unexpected tensor `{name}`");
                }
            } else if ATTACK_TABLES_PHYSICAL.contains(&name) {
                if m.attack.is_none() {
                    return invalid!(
                        "{MODEL_FILE}: tensor `{name}` without [attack] in the manifest"
                    );
                }
                if !attack_tables.contains(&name) {
                    return invalid!("{MODEL_FILE}: unexpected tensor `{name}`");
                }
            } else if NOISE_TABLES.contains(&name) {
                if m.noises.is_none() {
                    return invalid!(
                        "{MODEL_FILE}: tensor `{name}` without [noises] in the manifest"
                    );
                }
            } else if !tables.contains(&name) && curve_part(name).is_none() {
                return invalid!("{MODEL_FILE}: unexpected tensor `{name}`");
            }
        }
        let (k, s, q, p) = (
            Some(KEYS),
            Some(m.max_strings),
            Some(m.polarisations),
            Some(m.max_partials),
        );
        let c = Some(m.channels);
        let board_response = if let Some(board) = m.board_response {
            let ir = file.take::<f32>(BOARD_RESPONSE_IR, &[None, Some(2)])?;
            if ir.shape()[0] as f64 != (f64::from(board.rate_hz) * board.seconds).round() {
                return invalid!("board_response.ir sample count does not match rate_hz × seconds");
            }
            if !ir.data().iter().all(|x| x.is_finite()) {
                return invalid!("board_response.ir must contain finite values");
            }
            Some(ir)
        } else {
            None
        };
        let attack = match m.attack {
            None => None,
            Some(_) => {
                let velocities = if phys {
                    Some(file.take::<f32>("attack.velocities", &[None])?)
                } else {
                    None
                };
                let v_len = match (&m.kind, &velocities) {
                    (ManifestKind::Measured(mm), _) => mm.velocity_layers,
                    (ManifestKind::Physical(_), Some(av)) => av.shape()[0],
                    _ => unreachable!(),
                };
                let keys = file.take::<u8>("attack.keys", &[None])?;
                let band_hz = file.take::<f32>("attack.band_hz", &[None])?;
                let (kn, nb) = (keys.shape()[0], band_hz.shape()[0]);
                let power_db = file.take::<f32>(
                    "attack.power_db",
                    &[Some(v_len), Some(kn), c, Some(nb), None],
                )?;
                Some(Attack {
                    velocities,
                    keys,
                    band_hz,
                    power_db,
                })
            }
        };
        let noises = if m.noises.is_some() {
            let band_hz = file.take("noise.band_hz", &[None])?;
            let release_keys = file.take("noise.release_keys", &[None])?;
            let b = Some(band_hz.shape()[0]);
            let kr = Some(release_keys.shape()[0]);
            Some(NoisesTables {
                band_hz,
                release_keys,
                release_power_db: file.take("noise.release_power_db", &[kr, c, b, None])?,
                pedal_down_power_db: file.take("noise.pedal_down_power_db", &[c, b, None])?,
                pedal_up_power_db: file.take("noise.pedal_up_power_db", &[c, b, None])?,
                pedal_breath_excite_db: file.take("noise.pedal_breath_excite_db", &[k, s, q, p])?,
            })
        } else {
            None
        };
        let has_damper = file.take("key.has_damper", &[k])?;
        let n_partials = file.take("string.n_partials", &[k, s])?;
        let freq_hz = file.take("partial.freq_hz", &[k, s, q, p])?;
        let data = match &m.kind {
            ManifestKind::Measured(mm) => {
                let v = Some(mm.velocity_layers);
                ModelData::Measured(Box::new(MeasuredModel {
                    contact_s: file.take("key.contact_s", &[v, k])?,
                    decay: file.take("partial.decay", &[k, s, q, p])?,
                    damped_decay: file.take("partial.damped_decay", &[k, s, p])?,
                    excite_db: file.take("partial.excite_db", &[v, k, s, q, p])?,
                    out_gain: file.take("partial.out_gain", &[c, k, s, q, p, Some(2)])?,
                    velocity_layers: file.take("velocity.layers", &[v])?,
                }))
            }
            ManifestKind::Physical(pm) => {
                let nm = Some(pm.soundboard_modes);
                let phantom = pm
                    .phantom
                    .as_ref()
                    .map(|spec| -> Result<PhantomModel> {
                        let r = Some(spec.max_modes);
                        Ok(PhantomModel {
                            spec: spec.clone(),
                            n_modes: file.take::<u8>("phantom.n_modes", &[k])?,
                            freq_hz: file.take::<f32>("phantom.freq_hz", &[k, r])?,
                            sigma: file.take::<f32>("phantom.sigma", &[k, r])?,
                            gain: file.take::<f32>("phantom.gain", &[k, r])?,
                            parity: file.take::<u8>("phantom.parity", &[k, r])?,
                        })
                    })
                    .transpose()?;
                ModelData::Physical(Box::new(PhysicalModel {
                    pulses: if m.format_version == 11 {
                        let a = file.take::<f32>("hammer.pulse", &[k, Some(17), Some(480)])?;
                        if !a.data().iter().all(|x| x.is_finite() && *x >= 0.) {
                            return invalid!("hammer.pulse must be finite and nonnegative");
                        }
                        Some(a)
                    } else {
                        None
                    },
                    n_strings: file.take("key.n_strings", &[k])?,
                    modal_mass_kg: file.take("key.modal_mass_kg", &[k])?,
                    hammer_mass_kg: file.take("key.hammer_mass_kg", &[k])?,
                    felt_k: file.take("key.felt_k", &[k])?,
                    felt_p: file.take("key.felt_p", &[k])?,
                    felt_alpha: file.take("key.felt_alpha", &[k])?,
                    strike_pos: file.take("key.strike_pos", &[k])?,
                    width_ratio: file.take("key.width_ratio", &[k])?,
                    pol_angle: file.take("key.pol_angle", &[k])?,
                    uc_felt_scale: file.take("key.uc_felt_scale", &[k])?,
                    sigma_int: file.take("partial.sigma_int", &[k, s, q, p])?,
                    sigma_damped: file.take("partial.sigma_damped", &[k, s, q, p])?,
                    bridge_gamma: file.take("partial.bridge_gamma", &[k, s, q, p])?,
                    soundboard_freq_hz: file.take("soundboard.freq_hz", &[nm])?,
                    soundboard_sigma: file.take("soundboard.sigma", &[nm])?,
                    soundboard_bridge_mu: file.take("soundboard.bridge_mu", &[nm])?,
                    soundboard_out_gain: file.take("soundboard.out_gain", &[c, nm, Some(2)])?,
                    phantom,
                }))
            }
        };
        let model = Self {
            has_damper,
            n_partials,
            freq_hz,
            data,
            curves: read_curves(&file)?,
            attack,
            board_response,
            noises,
            manifest: m,
        };
        model.check_values()?;
        Ok(model)
    }

    fn check_values(&self) -> Result<()> {
        let m = &self.manifest;
        let (ns, nq, np) = (m.max_strings, m.polarisations, m.max_partials);
        let nyquist = f64::from(m.reference_rate_hz) / 2.0;
        if self.has_damper.data().iter().any(|&d| d > 1) {
            return invalid!("key.has_damper must be 0 or 1");
        }
        match (&m.kind, &self.data) {
            (ManifestKind::Measured(mm), ModelData::Measured(dm)) => {
                self.check_measured_values(mm, dm, nyquist)?;
            }
            (ManifestKind::Physical(pm), ModelData::Physical(dp)) => {
                self.check_physical_values(pm, dp, nyquist)?;
            }
            _ => unreachable!(),
        }
        if let Some(a) = &self.attack {
            if let Some(av) = &a.velocities {
                let layers = av.data();
                if layers.is_empty()
                    || !layers
                        .iter()
                        .all(|&l| l.is_finite() && l > 0.0 && l <= 127.0)
                    || layers.windows(2).any(|w| w[1] <= w[0])
                {
                    return invalid!("attack.velocities must increase strictly within (0, 127]");
                }
            }
            let last = FIRST_MIDI + (KEYS - 1) as u8;
            let keys = a.keys.data();
            if keys.is_empty()
                || !keys.iter().all(|k| (FIRST_MIDI..=last).contains(k))
                || keys.windows(2).any(|w| w[1] <= w[0])
            {
                return invalid!(
                    "attack.keys must be strictly increasing MIDI keys {FIRST_MIDI}-{last}"
                );
            }
            let bands = a.band_hz.data();
            if bands.is_empty()
                || !bands
                    .iter()
                    .all(|&f| f.is_finite() && f > 0.0 && f64::from(f) < nyquist)
                || bands.windows(2).any(|w| w[1] <= w[0])
            {
                return invalid!(
                    "attack.band_hz must be strictly increasing within (0, {nyquist}) Hz"
                );
            }
            if a.power_db.shape()[4] < 2 {
                return invalid!("attack.power_db needs at least 2 time points");
            }
            if !a
                .power_db
                .data()
                .iter()
                .all(|&x| x.is_finite() && x <= MAX_ATTACK_DB)
            {
                return invalid!("attack.power_db must be finite and at most {MAX_ATTACK_DB} dB");
            }
        }
        if let Some(n) = &self.noises {
            let bands = n.band_hz.data();
            if bands.is_empty()
                || !bands.iter().all(|&f| f > 0.0 && f64::from(f) < nyquist)
                || bands.windows(2).any(|w| w[1] <= w[0])
            {
                return invalid!(
                    "noise.band_hz must be strictly increasing within (0, {nyquist}) Hz"
                );
            }
            if self
                .attack
                .as_ref()
                .is_some_and(|a| a.band_hz.data() != bands)
            {
                return invalid!(
                    "noise.band_hz must equal attack.band_hz when both tables are present"
                );
            }
            let keys = n.release_keys.data();
            let last = FIRST_MIDI + KEYS as u8 - 1;
            if keys.is_empty()
                || !keys.iter().all(|k| (FIRST_MIDI..=last).contains(k))
                || keys.windows(2).any(|w| w[1] <= w[0])
            {
                return invalid!(
                    "noise.release_keys must be strictly increasing MIDI keys {FIRST_MIDI}-{last}"
                );
            }
            let valid_db = |x: f32| x.is_finite() && x <= MAX_NOISE_DB;
            for (name, envelope) in [
                ("release_power_db", &n.release_power_db),
                ("pedal_down_power_db", &n.pedal_down_power_db),
                ("pedal_up_power_db", &n.pedal_up_power_db),
            ] {
                if envelope.shape().last().copied().unwrap_or(0) < 2 {
                    return invalid!("noise.{name} needs at least 2 time points");
                }
                if !envelope.data().iter().copied().all(valid_db) {
                    return invalid!("noise.{name} must be finite and at most {MAX_NOISE_DB} dB");
                }
            }
            for k in 0..KEYS {
                for s in 0..ns {
                    let valid = usize::from(self.n_partials.at(&[k, s]));
                    for q in 0..nq {
                        for (p, &db) in n.pedal_breath_excite_db.row(&[k, s, q]).iter().enumerate()
                        {
                            if p < valid && !valid_db(db) {
                                return invalid!(
                                    "noise.pedal_breath_excite_db must be finite and at most {MAX_NOISE_DB} dB at [{k}, {s}, {q}, {p}]"
                                );
                            }
                            if p >= valid && db != 0.0 {
                                return invalid!(
                                    "noise.pedal_breath_excite_db beyond n_partials must be zero at [{k}, {s}, {q}, {p}]"
                                );
                            }
                        }
                    }
                }
            }
        }
        let _ = np;
        Ok(())
    }

    fn check_measured_values(
        &self,
        mm: &MeasuredManifest,
        dm: &MeasuredModel,
        nyquist: f64,
    ) -> Result<()> {
        let m = &self.manifest;
        let (ns, nq, np) = (m.max_strings, m.polarisations, m.max_partials);
        if self
            .n_partials
            .data()
            .iter()
            .any(|&n| n == 0 || usize::from(n) > np)
        {
            return invalid!("string.n_partials must be in 1..={np}");
        }
        let layers = dm.velocity_layers.data();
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
                let n = usize::from(self.n_partials.at(&[k, s]));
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
                        .map(|(l, qq)| dm.excite_db.at(&[l, k, s, qq, p]))
                        .collect();
                    let gains: Vec<f32> = (0..c)
                        .flat_map(|cc| {
                            (0..nq).flat_map(move |qq| (0..2).map(move |r| [cc, k, s, qq, p, r]))
                        })
                        .map(|i| dm.out_gain.at(&i))
                        .collect();
                    let damped = dm.damped_decay.at(&[k, s, p]);
                    if p < n {
                        for qq in 0..nq {
                            let f = self.freq_hz.at(&[k, s, qq, p]);
                            let d = dm.decay.at(&[k, s, qq, p]);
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
                            self.freq_hz.at(&[k, s, qq, p]) == 0.0
                                && dm.decay.at(&[k, s, qq, p]) == 0.0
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
        if let Some(i) = dm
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
                dm.contact_s.data()[i]
            );
        }
        Ok(())
    }

    fn check_physical_values(
        &self,
        pm: &PhysicalManifest,
        dp: &PhysicalModel,
        nyquist: f64,
    ) -> Result<()> {
        let m = &self.manifest;
        let (ns, nq, np) = (m.max_strings, m.polarisations, m.max_partials);
        if dp
            .n_strings
            .data()
            .iter()
            .any(|&n| n == 0 || usize::from(n) > ns)
        {
            return invalid!("key.n_strings must be in 1..={ns}");
        }
        if !dp
            .modal_mass_kg
            .data()
            .iter()
            .all(|&x| x.is_finite() && x > 0.0)
        {
            return invalid!("key.modal_mass_kg must be finite and > 0");
        }
        if !dp
            .hammer_mass_kg
            .data()
            .iter()
            .all(|&x| x.is_finite() && x > 0.0)
        {
            return invalid!("key.hammer_mass_kg must be finite and > 0");
        }
        if !dp.felt_k.data().iter().all(|&x| x.is_finite() && x > 0.0) {
            return invalid!("key.felt_k must be finite and > 0");
        }
        if !dp.felt_p.data().iter().all(|&x| x.is_finite() && x > 1.0) {
            return invalid!("key.felt_p must be finite and > 1");
        }
        if !dp
            .felt_alpha
            .data()
            .iter()
            .all(|&x| x.is_finite() && x >= 0.0)
        {
            return invalid!("key.felt_alpha must be finite and >= 0");
        }
        if !dp
            .strike_pos
            .data()
            .iter()
            .all(|&x| x.is_finite() && x > 0.0 && x < 0.5)
        {
            return invalid!("key.strike_pos must be finite and in (0, 0.5)");
        }
        if !dp
            .width_ratio
            .data()
            .iter()
            .all(|&x| x.is_finite() && x >= 0.0)
        {
            return invalid!("key.width_ratio must be finite and >= 0");
        }
        if !dp
            .pol_angle
            .data()
            .iter()
            .all(|&x| x.is_finite() && (0.0..=core::f32::consts::FRAC_PI_2).contains(&x))
        {
            return invalid!("key.pol_angle must be finite and in [0, pi/2]");
        }
        if !dp
            .uc_felt_scale
            .data()
            .iter()
            .all(|&x| x.is_finite() && x > 0.0 && x <= 1.0)
        {
            return invalid!("key.uc_felt_scale must be finite and in (0, 1]");
        }

        for k in 0..KEYS {
            let ns_k = usize::from(dp.n_strings.at(&[k]));
            for s in 0..ns {
                let n = usize::from(self.n_partials.at(&[k, s]));
                if s < ns_k {
                    if n == 0 || n > np {
                        return invalid!(
                            "string.n_partials at key {}, string {} must be in 1..={np}",
                            usize::from(FIRST_MIDI) + k,
                            s + 1
                        );
                    }
                } else if n != 0 {
                    return invalid!(
                        "string.n_partials at key {}, unused string {} must be 0",
                        usize::from(FIRST_MIDI) + k,
                        s + 1
                    );
                }
                for p in 0..np {
                    let valid = s < ns_k && p < n;
                    let at = || {
                        format!(
                            "key {}, string {}, partial {}",
                            usize::from(FIRST_MIDI) + k,
                            s + 1,
                            p + 1
                        )
                    };
                    if valid {
                        for qq in 0..nq {
                            let f = self.freq_hz.at(&[k, s, qq, p]);
                            let si = dp.sigma_int.at(&[k, s, qq, p]);
                            let sd = dp.sigma_damped.at(&[k, s, qq, p]);
                            let bg = dp.bridge_gamma.at(&[k, s, qq, p]);
                            if !(f > 0.0 && f64::from(f) < nyquist) {
                                return invalid!(
                                    "partial.freq_hz at {} is {f}; must be in (0, {nyquist})",
                                    at()
                                );
                            }
                            if !(si.is_finite() && si >= 0.0) {
                                return invalid!(
                                    "partial.sigma_int at {} must be finite and >= 0",
                                    at()
                                );
                            }
                            if !(sd.is_finite() && sd >= si) {
                                return invalid!(
                                    "partial.sigma_damped at {} must be finite and >= partial.sigma_int",
                                    at()
                                );
                            }
                            if !(bg.is_finite() && bg >= 0.0) {
                                return invalid!(
                                    "partial.bridge_gamma at {} must be finite and >= 0",
                                    at()
                                );
                            }
                        }
                    } else {
                        let zero = (0..nq).all(|qq| {
                            self.freq_hz.at(&[k, s, qq, p]) == 0.0
                                && dp.sigma_int.at(&[k, s, qq, p]) == 0.0
                                && dp.sigma_damped.at(&[k, s, qq, p]) == 0.0
                                && dp.bridge_gamma.at(&[k, s, qq, p]) == 0.0
                        });
                        if !zero {
                            return invalid!(
                                "invalid partial at {} (beyond n_strings/n_partials) must be zero in every table",
                                at()
                            );
                        }
                    }
                }
            }
        }

        if !dp
            .soundboard_freq_hz
            .data()
            .iter()
            .all(|&f| f.is_finite() && f > 0.0 && f64::from(f) < nyquist)
        {
            return invalid!("soundboard.freq_hz must be in (0, {nyquist})");
        }
        if !dp
            .soundboard_sigma
            .data()
            .iter()
            .all(|&x| x.is_finite() && x >= 0.0)
        {
            return invalid!("soundboard.sigma must be finite and >= 0");
        }
        let mu = dp.soundboard_bridge_mu.data();
        if !mu.iter().all(|&x| x.is_finite() && x >= 0.0) {
            return invalid!("soundboard.bridge_mu must be finite and >= 0");
        }
        if mu[pm.coupled_soundboard_modes..].iter().any(|&x| x != 0.0) {
            return invalid!(
                "soundboard.bridge_mu beyond coupled_soundboard_modes ({}) must be 0",
                pm.coupled_soundboard_modes
            );
        }
        if !dp.soundboard_out_gain.data().iter().all(|x| x.is_finite()) {
            return invalid!("soundboard.out_gain must be finite");
        }
        if let Some(spec) = &pm.phantom {
            let Some(ph) = &dp.phantom else {
                return invalid!("missing phantom tensors");
            };
            let r = spec.max_modes;
            for k in 0..KEYS {
                let n = usize::from(ph.n_modes.at(&[k]));
                if n > r {
                    return invalid!(
                        "phantom.n_modes at key {} must be in 0..={r}, got {n}",
                        usize::from(FIRST_MIDI) + k
                    );
                }
                for rr in 0..r {
                    let at = || {
                        format!(
                            "key {}, phantom mode {}",
                            usize::from(FIRST_MIDI) + k,
                            rr + 1
                        )
                    };
                    if rr < n {
                        let f = ph.freq_hz.at(&[k, rr]);
                        if !(f > 0.0 && f64::from(f) < nyquist) {
                            return invalid!(
                                "phantom.freq_hz at {} is {f}; must be in (0, {nyquist})",
                                at()
                            );
                        }
                        let sigma = ph.sigma.at(&[k, rr]);
                        if !(sigma.is_finite() && sigma > 0.0) {
                            return invalid!("phantom.sigma at {} must be finite and > 0", at());
                        }
                        let gain = ph.gain.at(&[k, rr]);
                        if !(gain.is_finite() && gain >= 0.0) {
                            return invalid!("phantom.gain at {} must be finite and >= 0", at());
                        }
                        if ph.parity.at(&[k, rr]) > 1 {
                            return invalid!("phantom.parity at {} must be 0 or 1", at());
                        }
                    } else {
                        for (name, bad) in [
                            ("phantom.freq_hz", ph.freq_hz.at(&[k, rr]) != 0.0),
                            ("phantom.sigma", ph.sigma.at(&[k, rr]) != 0.0),
                            ("phantom.gain", ph.gain.at(&[k, rr]) != 0.0),
                            ("phantom.parity", ph.parity.at(&[k, rr]) != 0),
                        ] {
                            if bad {
                                return invalid!(
                                    "{name} at {} (beyond n_modes) must be zero",
                                    at()
                                );
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// The manifest.
    pub fn manifest(&self) -> &PianoManifest {
        &self.manifest
    }
    /// `key.has_damper` [K]: 0 or 1.
    pub fn has_damper(&self) -> &Array<u8> {
        &self.has_damper
    }
    /// `string.n_partials` [K, S]: valid partials per string (0 for unused physical strings).
    pub fn n_partials(&self) -> &Array<u16> {
        &self.n_partials
    }
    /// `partial.freq_hz` [K, S, Q, P].
    pub fn freq_hz(&self) -> &Array<f32> {
        &self.freq_hz
    }
    /// Model-kind-specific tables (`Measured` or `Physical`).
    pub fn data(&self) -> &ModelData {
        &self.data
    }
    /// Returns the measured-modal tables when `model == "measured-modal"`.
    pub fn measured(&self) -> Option<&MeasuredModel> {
        match &self.data {
            ModelData::Measured(m) => Some(m),
            ModelData::Physical(_) => None,
        }
    }
    /// Returns the physical tables when `model == "physical"`.
    pub fn physical(&self) -> Option<&PhysicalModel> {
        match &self.data {
            ModelData::Physical(p) => Some(p),
            ModelData::Measured(_) => None,
        }
    }
    /// `curve.<name>.*` by name.
    pub fn curves(&self) -> &BTreeMap<String, Curve> {
        &self.curves
    }
    /// Stereo board response taps in sample-major order, if supplied.
    pub fn board_response(&self) -> Option<&Array<f32>> {
        self.board_response.as_ref()
    }

    /// The parametric attack's tables (T-063 / T-058 D5), if the model has one.
    pub fn attack(&self) -> Option<&Attack> {
        self.attack.as_ref()
    }
    /// The mechanical noise tables, if the model has them.
    pub fn noises(&self) -> Option<&NoisesTables> {
        self.noises.as_ref()
    }
    /// Key index (0-based) of a MIDI note, if it is on the keyboard.
    pub fn key_index(midi: u8) -> Option<usize> {
        let k = usize::from(midi.checked_sub(FIRST_MIDI)?);
        (k < KEYS).then_some(k)
    }
}

fn read_curves(file: &TensorFile) -> Result<BTreeMap<String, Curve>> {
    let mut names: Vec<&str> = file
        .names()
        .into_iter()
        .filter_map(|n| curve_part(n).map(|(c, _)| c))
        .collect();
    names.sort_unstable();
    names.dedup();
    let mut curves = BTreeMap::new();
    for name in names {
        let knots = file.take::<f32>(&format!("curve.{name}.knots"), &[None])?;
        let values = file.take::<f32>(&format!("curve.{name}.values"), &[None])?;
        let (kn, va) = (knots.data(), values.data());
        if kn.len() != va.len() || kn.len() < 2 {
            return invalid!(
                "curve `{name}`: knots and values must be equal-length vectors (>= 2)"
            );
        }
        let finite = kn.iter().chain(va).all(|x| x.is_finite());
        if !finite || kn.windows(2).any(|w| w[1] <= w[0]) {
            return invalid!("curve `{name}`: knots strictly increasing, all finite");
        }
        curves.insert(
            name.to_owned(),
            Curve {
                knots: kn.to_vec(),
                values: va.to_vec(),
            },
        );
    }
    Ok(curves)
}

/// Kind of a golden event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// 1: note-on with MIDI velocity in `(0, 127]`.
    NoteOn,
    /// 2: note-off.
    NoteOff,
    /// 3: sustain pedal down (travel = 1.0).
    PedalDown,
    /// 4: sustain pedal up (travel = 0.0).
    PedalUp,
    /// 5: continuous sustain pedal travel in `[0, 1]`.
    SustainTravel,
    /// 6: continuous soft (una corda) pedal travel in `[0, 1]`.
    SoftTravel,
    /// 7: sostenuto pedal (`value >= 0.5` down, `< 0.5` up).
    Sostenuto,
}

/// One golden event. Events at a sample apply before that sample's output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GoldenEvent {
    /// Sample index (0-based) at the golden rate.
    pub sample: u32,
    /// What happens.
    pub kind: EventKind,
    /// MIDI key (note events; 0 for pedal events).
    pub key: u8,
    /// MIDI velocity for note-on, pedal travel/state in `[0, 1]` for kinds 5–7, 0 otherwise.
    pub velocity: f32,
}

/// Validated golden vectors of a v8 or v9 piano model.
#[derive(Debug, Clone, PartialEq)]
pub struct PianoGolden {
    spec: GoldenSpec,
    events: Vec<GoldenEvent>,
    output: Array<f32>,
}

const GOLDEN_TENSORS: [&str; 5] = [
    "events.sample",
    "events.kind",
    "events.key",
    "events.velocity",
    "output",
];

impl PianoGolden {
    /// Loads and validates `dir/golden.safetensors` against `model`'s manifest.
    pub fn load(dir: &Path, model: &PianoModelV8) -> Result<Self> {
        Self::from_bytes(&read_file(dir.join(GOLDEN_FILE))?, model.manifest())
    }

    /// Validates the bytes of `golden.safetensors`.
    pub fn from_bytes(bytes: &[u8], manifest: &PianoManifest) -> Result<Self> {
        let Some(spec) = manifest.golden.clone() else {
            return invalid!("{GOLDEN_FILE} without a [golden] table in the manifest");
        };
        let file = TensorFile::parse(GOLDEN_FILE, bytes)?;
        for name in file.names() {
            if !GOLDEN_TENSORS.contains(&name) {
                return invalid!("{GOLDEN_FILE}: unexpected tensor `{name}`");
            }
        }
        let sample = file.take::<u32>("events.sample", &[None])?;
        let e = Some(sample.shape()[0]);
        let kind = file.take::<u8>("events.kind", &[e])?;
        let key = file.take::<u8>("events.key", &[e])?;
        let velocity = file.take::<f32>("events.velocity", &[e])?;
        let n = spec.samples();
        let output = file.take::<f32>("output", &[Some(n), Some(manifest.channels)])?;
        if !output.data().iter().all(|x| x.is_finite()) {
            return invalid!("{GOLDEN_FILE}: output must be finite");
        }
        let mut events = Vec::with_capacity(sample.data().len());
        for i in 0..sample.data().len() {
            let (t, kd, ky, vel) = (
                sample.data()[i],
                kind.data()[i],
                key.data()[i],
                velocity.data()[i],
            );
            let kind = match kd {
                1 => EventKind::NoteOn,
                2 => EventKind::NoteOff,
                3 => EventKind::PedalDown,
                4 => EventKind::PedalUp,
                5 => EventKind::SustainTravel,
                6 => EventKind::SoftTravel,
                7 => EventKind::Sostenuto,
                _ => return invalid!("{GOLDEN_FILE}: event {} has kind {kd}", i + 1),
            };
            if events
                .last()
                .is_some_and(|prev: &GoldenEvent| prev.sample > t)
            {
                return invalid!("{GOLDEN_FILE}: events must be in time order");
            }
            if t as usize >= n {
                return invalid!(
                    "{GOLDEN_FILE}: event {} at sample {t} is beyond the output",
                    i + 1
                );
            }
            let note = matches!(kind, EventKind::NoteOn | EventKind::NoteOff);
            if note && PianoModelV8::key_index(ky).is_none() {
                return invalid!("{GOLDEN_FILE}: event {} has key {ky}", i + 1);
            }
            if kind == EventKind::NoteOn && !(vel.is_finite() && vel > 0.0 && vel <= 127.0) {
                return invalid!("{GOLDEN_FILE}: note-on {} has velocity {vel}", i + 1);
            }
            if matches!(
                kind,
                EventKind::SustainTravel | EventKind::SoftTravel | EventKind::Sostenuto
            ) && !(vel.is_finite() && (0.0..=1.0).contains(&vel))
            {
                return invalid!(
                    "{GOLDEN_FILE}: pedal event {} has value {vel}; must be in [0, 1]",
                    i + 1
                );
            }
            events.push(GoldenEvent {
                sample: t,
                kind,
                key: ky,
                velocity: vel,
            });
        }
        Ok(Self {
            spec,
            events,
            output,
        })
    }

    /// The `[golden]` table: rate, length, tolerance, block sizes.
    pub fn spec(&self) -> &GoldenSpec {
        &self.spec
    }
    /// The events in time order.
    pub fn events(&self) -> &[GoldenEvent] {
        &self.events
    }
    /// Expected output [N, C].
    pub fn output(&self) -> &Array<f32> {
        &self.output
    }
}
