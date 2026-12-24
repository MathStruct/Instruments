//! `model = "physical"`: coupled strings, nonlinear hammer and modal soundboard (T-058, T-060,
//! T-092).

use super::*;

/// `phantom.kind`: the longitudinal modes of the bass strings (T-060).
pub const PHANTOM_KIND: &str = "longitudinal_modes";
/// Most phantom modes per key (`phantom.max_modes`, T-060).
pub const MAX_PHANTOM_MODES: usize = 8;
/// Highest `phantom.dc_block_hz` (T-060).
pub const MAX_PHANTOM_DC_BLOCK_HZ: f64 = 100.0;
/// Maximum strings per key for a physical piano.
pub const MAX_PHYSICAL_STRINGS: usize = 3;
/// The first `format_version` with the physical model's `strings` field (T-092).
const STRINGS_FORMAT_VERSION: i64 = 10;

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

impl PhysicalManifest {
    pub(super) fn check(&self, m: &PianoManifest) -> Result<()> {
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
        if self.soundboard_modes == 0 {
            return invalid!("soundboard_modes must be positive");
        }
        if self.coupled_soundboard_modes > self.soundboard_modes {
            return invalid!(
                "coupled_soundboard_modes must be in 0..=soundboard_modes ({})",
                self.soundboard_modes
            );
        }
        if !finite_pos(self.velocity.v_min) {
            return invalid!("velocity.v_min must be positive");
        }
        if !(finite_pos(self.velocity.v_max) && self.velocity.v_max > self.velocity.v_min) {
            return invalid!("velocity.v_max must be finite and > velocity.v_min");
        }
        if !finite_pos(self.velocity.gamma) {
            return invalid!("velocity.gamma must be positive");
        }
        if !finite_nonneg(self.bridge.y0) {
            return invalid!("bridge.y0 must be finite and >= 0");
        }
        if self.bridge.direct_gain.len() != m.channels
            || !self.bridge.direct_gain.iter().all(|x| x.is_finite())
        {
            return invalid!("bridge.direct_gain must have one finite value per channel");
        }
        if let Some(spec) = &self.phantom {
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
        Ok(())
    }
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

    pub(super) fn read(
        file: &TensorFile,
        m: &PianoManifest,
        pm: &PhysicalManifest,
    ) -> Result<Self> {
        let (k, s, q, p) = (
            Some(KEYS),
            Some(m.max_strings),
            Some(m.polarisations),
            Some(m.max_partials),
        );
        let c = Some(m.channels);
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
        Ok(Self {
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
        })
    }

    pub(super) fn check_values(
        &self,
        model: &PianoModelV8,
        pm: &PhysicalManifest,
        nyquist: f64,
    ) -> Result<()> {
        let m = &model.manifest;
        let (ns, nq, np) = (m.max_strings, m.polarisations, m.max_partials);
        if self
            .n_strings
            .data()
            .iter()
            .any(|&n| n == 0 || usize::from(n) > ns)
        {
            return invalid!("key.n_strings must be in 1..={ns}");
        }
        if !self
            .modal_mass_kg
            .data()
            .iter()
            .all(|&x| x.is_finite() && x > 0.0)
        {
            return invalid!("key.modal_mass_kg must be finite and > 0");
        }
        if !self
            .hammer_mass_kg
            .data()
            .iter()
            .all(|&x| x.is_finite() && x > 0.0)
        {
            return invalid!("key.hammer_mass_kg must be finite and > 0");
        }
        if !self.felt_k.data().iter().all(|&x| x.is_finite() && x > 0.0) {
            return invalid!("key.felt_k must be finite and > 0");
        }
        if !self.felt_p.data().iter().all(|&x| x.is_finite() && x > 1.0) {
            return invalid!("key.felt_p must be finite and > 1");
        }
        if !self
            .felt_alpha
            .data()
            .iter()
            .all(|&x| x.is_finite() && x >= 0.0)
        {
            return invalid!("key.felt_alpha must be finite and >= 0");
        }
        if !self
            .strike_pos
            .data()
            .iter()
            .all(|&x| x.is_finite() && x > 0.0 && x < 0.5)
        {
            return invalid!("key.strike_pos must be finite and in (0, 0.5)");
        }
        if !self
            .width_ratio
            .data()
            .iter()
            .all(|&x| x.is_finite() && x >= 0.0)
        {
            return invalid!("key.width_ratio must be finite and >= 0");
        }
        if !self
            .pol_angle
            .data()
            .iter()
            .all(|&x| x.is_finite() && (0.0..=core::f32::consts::FRAC_PI_2).contains(&x))
        {
            return invalid!("key.pol_angle must be finite and in [0, pi/2]");
        }
        if !self
            .uc_felt_scale
            .data()
            .iter()
            .all(|&x| x.is_finite() && x > 0.0 && x <= 1.0)
        {
            return invalid!("key.uc_felt_scale must be finite and in (0, 1]");
        }

        for k in 0..KEYS {
            let ns_k = usize::from(self.n_strings.at(&[k]));
            for s in 0..ns {
                let n = usize::from(model.n_partials.at(&[k, s]));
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
                            let f = model.freq_hz.at(&[k, s, qq, p]);
                            let si = self.sigma_int.at(&[k, s, qq, p]);
                            let sd = self.sigma_damped.at(&[k, s, qq, p]);
                            let bg = self.bridge_gamma.at(&[k, s, qq, p]);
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
                            model.freq_hz.at(&[k, s, qq, p]) == 0.0
                                && self.sigma_int.at(&[k, s, qq, p]) == 0.0
                                && self.sigma_damped.at(&[k, s, qq, p]) == 0.0
                                && self.bridge_gamma.at(&[k, s, qq, p]) == 0.0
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

        if !self
            .soundboard_freq_hz
            .data()
            .iter()
            .all(|&f| f.is_finite() && f > 0.0 && f64::from(f) < nyquist)
        {
            return invalid!("soundboard.freq_hz must be in (0, {nyquist})");
        }
        if !self
            .soundboard_sigma
            .data()
            .iter()
            .all(|&x| x.is_finite() && x >= 0.0)
        {
            return invalid!("soundboard.sigma must be finite and >= 0");
        }
        let mu = self.soundboard_bridge_mu.data();
        if !mu.iter().all(|&x| x.is_finite() && x >= 0.0) {
            return invalid!("soundboard.bridge_mu must be finite and >= 0");
        }
        if mu[pm.coupled_soundboard_modes..].iter().any(|&x| x != 0.0) {
            return invalid!(
                "soundboard.bridge_mu beyond coupled_soundboard_modes ({}) must be 0",
                pm.coupled_soundboard_modes
            );
        }
        if !self
            .soundboard_out_gain
            .data()
            .iter()
            .all(|x| x.is_finite())
        {
            return invalid!("soundboard.out_gain must be finite");
        }
        if let Some(spec) = &pm.phantom {
            let Some(ph) = &self.phantom else {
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

pub(super) const PHYSICAL_TABLES: [&str; 20] = [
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

pub(super) const ATTACK_TABLES_PHYSICAL: [&str; 4] = [
    "attack.velocities",
    "attack.keys",
    "attack.band_hz",
    "attack.power_db",
];

/// The `[phantom]` tensors (T-060), present exactly when the manifest has `[phantom]`.
pub(super) const PHANTOM_TENSORS: [&str; 5] = [
    "phantom.n_modes",
    "phantom.freq_hz",
    "phantom.sigma",
    "phantom.gain",
    "phantom.parity",
];

pub(super) fn parse(text: &str, table: &toml::Table) -> Result<PianoManifest> {
    // The `[phantom]` table's fields first, so its schema errors name it (as the Julia
    // writer's `check_fields` does); serde's own refusal is the backstop.
    if let Some(t) = table.get("phantom") {
        check_phantom_fields(t)?;
    }
    if let Some(strings) = table.get("strings") {
        if table.get("format_version").and_then(|v| v.as_integer()) < Some(STRINGS_FORMAT_VERSION) {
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
    if raw.strings == Some(PhysicalStrings::Uncoupled) && raw.coupled_soundboard_modes != 0 {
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
        return invalid!("board_response and attack.fitted_for_board require format_version 9");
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
    })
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
