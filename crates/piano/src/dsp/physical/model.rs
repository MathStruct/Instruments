//! The engine's own copy of a v8 `physical` model: per key its strings' modes, the hammer, and
//! the soundboard, rate-independent and independent of the settings. Built off the audio thread
//! from `crate::model_file::PianoModelV8`, which has already validated it.

use crate::model_file::{FIRST_MIDI, KEYS, ModelData, PhysicalStrings, PianoModelV8};

use super::super::attack::{AttackModel, NoisesModel};
use super::super::model::{ModelError, curve_at};

/// One hammer of a key, all parameters in SI units (as `PhysicalPiano.HammerParams`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HammerParams {
    /// Hammer mass (kg).
    pub mass_kg: f64,
    /// Felt stiffness `K` (N/m^p).
    pub felt_k: f64,
    /// Felt stiffness exponent `p` (> 1).
    pub felt_p: f64,
    /// Hunt–Crossley hysteresis parameter `α` (>= 0).
    pub felt_alpha: f64,
    /// Relative strike position `x_0 / L` in (0, 0.5).
    pub strike_pos: f64,
    /// Hammer width ratio `w_H / L` (>= 0).
    pub width_ratio: f64,
    /// Vertical/horizontal strike angle in [0, π/2].
    pub pol_angle: f64,
    /// Una corda soft-felt stiffness scale in (0, 1].
    pub uc_felt_scale: f64,
}

impl HammerParams {
    pub(in crate::dsp) fn voiced(
        mut self,
        velocity: VelocitySpec,
        settings: &super::super::Settings,
        edit: impl Fn(super::super::NoteField) -> f32,
    ) -> Self {
        use super::super::NoteField;

        let brightness = f64::from(
            NoteField::Brightness.compose(settings.brightness, edit(NoteField::Brightness)),
        );
        let contact =
            f64::from(NoteField::Contact.compose(settings.contact, edit(NoteField::Contact)));
        let contact = if contact == 1.0 {
            1.0
        } else {
            contact.max(1e-6)
        };
        self.felt_k =
            self.felt_k * 10f64.powf(0.25 * brightness) * contact.powf(-(self.felt_p + 1.0));

        let mass = f64::from(edit(NoteField::HammerMass));
        if mass != 1.0 {
            self.mass_kg *= mass;
        }
        let stiffness = f64::from(edit(NoteField::FeltStiffness));
        if stiffness != 1.0 {
            self.felt_k *= stiffness;
        }
        let exponent = f64::from(edit(NoteField::FeltExponent));
        if exponent != 0.0 {
            let p = (self.felt_p + exponent).clamp(1.5, 5.0);
            if p != self.felt_p {
                let v_mf = super::hammer::hammer_speed(
                    velocity.v_min,
                    velocity.v_max,
                    velocity.gamma,
                    64.0,
                );
                let x = rigid_compression(self.mass_kg, self.felt_k, self.felt_p, v_mf);
                if x.is_finite() && x > 0.0 {
                    self.felt_k *= x.powf(self.felt_p - p);
                    self.felt_p = p;
                }
            }
        }
        let position = f64::from(edit(NoteField::StrikePosition));
        if position != 1.0 {
            self.strike_pos = (self.strike_pos * position).clamp(0.02, 0.45);
        }
        let width = f64::from(edit(NoteField::HammerWidth));
        if width != 1.0 {
            self.width_ratio = (self.width_ratio * width).max(0.0);
        }
        self
    }
}

pub(in crate::dsp) fn rigid_compression(
    mass: f64,
    stiffness: f64,
    exponent: f64,
    speed: f64,
) -> f64 {
    let q = exponent + 1.0;
    (q * mass * speed * speed / (2.0 * stiffness)).powf(1.0 / q)
}

/// One mode: a partial on one polarisation of one string, in the order of the Julia reference's
/// `LinearIndices((n_strings, 2, n_partials))` — the string index is the fastest dimension.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhysicalMode {
    /// String the mode belongs to (0-based, the una corda weight's index).
    pub string_idx: u8,
    /// Polarisation (0: vertical, 1: horizontal).
    pub pol_idx: u8,
    /// Partial number, 1 = the fundamental.
    pub partial: u16,
    /// Frequency (Hz).
    pub freq_hz: f64,
    /// Intrinsic wire decay rate (1/s).
    pub sigma_int: f64,
    /// Decay rate with the damper down (1/s).
    pub sigma_damped: f64,
    /// Bridge coupling coefficient.
    pub bridge_gamma: f64,
}

/// One key's strings and hammer.
#[derive(Debug, Clone, PartialEq)]
pub struct PhysicalKeyModel {
    /// Strings of the unison (1..=3).
    pub n_strings: u8,
    /// Whether the key has a damper.
    pub has_damper: bool,
    /// String modal mass (kg).
    pub modal_mass_kg: f64,
    /// The hammer.
    pub hammer: HammerParams,
    /// The valid modes, in [`PhysicalMode`]'s documented order.
    pub modes: Vec<PhysicalMode>,
}

/// One soundboard mode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoardMode {
    /// Frequency (Hz).
    pub freq_hz: f64,
    /// Decay rate (1/s).
    pub sigma: f64,
    /// Bridge-coupling mobility (0 beyond the coupled modes).
    pub bridge_mu: f64,
    /// Complex radiation gains `[left re, left im, right re, right im]`.
    pub out: [f64; 4],
}

/// The soundboard and the flat bridge admittance.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundboardData {
    /// Flat resistive bridge admittance `Y_0` (s/kg).
    pub y0: f64,
    /// Low modes two-way coupled to the bridge.
    pub n_coupled: usize,
    /// Broadband direct bridge-to-mic gain per channel.
    pub direct_gain: [f64; 2],
    /// All modes, ascending by original index.
    pub modes: Vec<BoardMode>,
}

/// The hammer-speed law `v_H = v_min (v_max / v_min)^((vel/127)^γ)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VelocitySpec {
    pub v_min: f64,
    pub v_max: f64,
    pub gamma: f64,
}

/// The parity of a longitudinal (phantom) mode (T-060): driven either by the even part of the
/// transverse slope (sum of squares: `2f`, `f + f'`) or by its odd part (cross product:
/// `f + f'`, `f - f'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PhantomParity {
    /// 0: even.
    Even = 0,
    /// 1: odd.
    Odd = 1,
}

/// One longitudinal (phantom) mode of a key (T-060).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhantomMode {
    /// Frequency (Hz).
    pub freq_hz: f64,
    /// Decay rate (1/s).
    pub sigma: f64,
    /// Radiated-force gain.
    pub gain: f64,
    /// Even (sum of squares) or odd (cross product) drive.
    pub parity: PhantomParity,
}

/// A piano's phantom configuration (T-060): the transverse partials below `max_partial_hz`
/// feed the keys' longitudinal resonators; the even-parity drive is DC-blocked at
/// `dc_block_hz`.
#[derive(Debug, Clone, PartialEq)]
pub struct PhantomModelData {
    /// Transverse partials above this frequency do not drive the resonators (Hz).
    pub max_partial_hz: f64,
    /// The even-parity drive's DC block (Hz).
    pub dc_block_hz: f64,
    /// 88 keys, key `k` is MIDI `21 + k`; its longitudinal modes.
    pub keys: Vec<Vec<PhantomMode>>,
}

/// Validated v11 force table. Only the model loader can construct it.
#[derive(Debug, Clone, PartialEq)]
pub struct HammerPulses(pub(super) Vec<f32>);

/// The rate-independent physical model the engine plays.
#[derive(Debug, Clone, PartialEq)]
pub struct PhysicalModelData {
    /// Optional v11 forces in key, velocity, sample order.
    pub pulses: Option<HammerPulses>,
    /// Whether the strings are coupled through the bridge or uncoupled (T-092, format v10).
    pub strings: PhysicalStrings,
    /// 88 keys, key `k` is MIDI `21 + k`.
    pub keys: Vec<PhysicalKeyModel>,
    /// Fitted log10 inharmonicity at each MIDI key, when supplied.
    pub log10_b: Option<[f64; KEYS]>,
    /// The hammer-speed law.
    pub velocity: VelocitySpec,
    /// The soundboard.
    pub soundboard: SoundboardData,
    /// The parametric attack (format v7), if the model has one.
    pub attack: Option<AttackModel>,
    /// The attack's velocity layers (MIDI), strictly increasing.
    pub attack_layers: Vec<f64>,
    /// The attack's slope below the first layer, dB per MIDI velocity step.
    pub attack_below_first_db: f64,
    /// Mechanical noise envelopes and trigger settings, if present.
    pub noises: Option<NoisesModel>,
    /// The longitudinal modes of the bass (T-060), if the model has `[phantom]`.
    pub phantom: Option<PhantomModelData>,
}

impl PhysicalModelData {
    /// The bank lanes key `k` can need at most: its modes padded to [`PAD`], plus one more pad
    /// for the sympathetic prefix of uncoupled strings (T-092), which is padded on its own.
    pub fn key_capacity(&self, k: usize) -> usize {
        let pad = super::super::resonator::PAD;
        let n = self.keys[k].modes.len().div_ceil(pad) * pad;
        if self.strings == PhysicalStrings::Uncoupled {
            n + pad
        } else {
            n
        }
    }

    /// Copies a validated v8 `physical` model into the engine's layout. Allocates.
    pub fn new(m: &PianoModelV8) -> Result<Self, ModelError> {
        let man = m.manifest();
        let (Some(pm), ModelData::Physical(dp)) = (man.physical(), m.data()) else {
            return Err(ModelError::WrongModelKind("physical"));
        };
        let n_partials = m.n_partials();
        let freq = m.freq_hz();
        let keys = (0..KEYS)
            .map(|k| {
                let n_strings = usize::from(dp.n_strings().at(&[k]));
                let np: Vec<usize> = (0..n_strings)
                    .map(|s| usize::from(n_partials.at(&[k, s])))
                    .collect();
                let np_max = np.iter().copied().max().unwrap_or(0);
                // Julia's column-major order of [n_strings, 2, n_partials]: the string index is
                // the fastest dimension (`LinearIndices`).
                let modes = (0..np_max)
                    .flat_map(move |p| (0..2).map(move |q| (p, q)))
                    .flat_map(|(p, q)| (0..n_strings).map(move |s| (p, q, s)))
                    .filter(|&(p, _, s)| p < np[s])
                    .map(|(p, q, s)| PhysicalMode {
                        string_idx: s as u8,
                        pol_idx: q as u8,
                        partial: (p + 1) as u16,
                        freq_hz: f64::from(freq.at(&[k, s, q, p])),
                        sigma_int: f64::from(dp.sigma_int().at(&[k, s, q, p])),
                        sigma_damped: f64::from(dp.sigma_damped().at(&[k, s, q, p])),
                        bridge_gamma: f64::from(dp.bridge_gamma().at(&[k, s, q, p])),
                    })
                    .collect();
                PhysicalKeyModel {
                    n_strings: n_strings as u8,
                    has_damper: m.has_damper().at(&[k]) == 1,
                    modal_mass_kg: f64::from(dp.modal_mass_kg().at(&[k])),
                    hammer: HammerParams {
                        mass_kg: f64::from(dp.hammer_mass_kg().at(&[k])),
                        felt_k: f64::from(dp.felt_k().at(&[k])),
                        felt_p: f64::from(dp.felt_p().at(&[k])),
                        felt_alpha: f64::from(dp.felt_alpha().at(&[k])),
                        strike_pos: f64::from(dp.strike_pos().at(&[k])),
                        width_ratio: f64::from(dp.width_ratio().at(&[k])),
                        pol_angle: f64::from(dp.pol_angle().at(&[k])),
                        uc_felt_scale: f64::from(dp.uc_felt_scale().at(&[k])),
                    },
                    modes,
                }
            })
            .collect();
        let og = dp.soundboard_out_gain();
        let soundboard = SoundboardData {
            y0: pm.bridge.y0,
            n_coupled: pm.coupled_soundboard_modes,
            direct_gain: [pm.bridge.direct_gain[0], pm.bridge.direct_gain[1]],
            modes: (0..pm.soundboard_modes)
                .map(|j| BoardMode {
                    freq_hz: f64::from(dp.soundboard_freq_hz().at(&[j])),
                    sigma: f64::from(dp.soundboard_sigma().at(&[j])),
                    bridge_mu: f64::from(dp.soundboard_bridge_mu().at(&[j])),
                    out: [
                        f64::from(og.at(&[0, j, 0])),
                        f64::from(og.at(&[0, j, 1])),
                        f64::from(og.at(&[1, j, 0])),
                        f64::from(og.at(&[1, j, 1])),
                    ],
                })
                .collect(),
        };
        let noises = m
            .noises()
            .zip(man.noises.as_ref())
            .map(|(n, spec)| NoisesModel {
                bands: n.band_hz().data().iter().map(|&f| f64::from(f)).collect(),
                release_keys: n.release_keys().data().to_vec(),
                step_s: spec.step_s,
                channels: man.channels,
                release_points: n.release_power_db().shape()[3],
                release_power_db: n.release_power_db().data().to_vec(),
                pedal_down_points: n.pedal_down_power_db().shape()[2],
                pedal_down_power_db: n.pedal_down_power_db().data().to_vec(),
                pedal_up_points: n.pedal_up_power_db().shape()[2],
                pedal_up_power_db: n.pedal_up_power_db().data().to_vec(),
                release_vel_track: spec.release_vel_track,
                release_hold_decay_db_per_s: spec.release_hold_decay_db_per_s,
                release_max_hold_decay_db: spec.release_max_hold_decay_db,
                pedal_breath_rise_s: spec.pedal_breath_rise_s,
            });
        let phantom = dp.phantom().map(|ph| PhantomModelData {
            max_partial_hz: ph.spec().max_partial_hz,
            dc_block_hz: ph.spec().dc_block_hz,
            keys: (0..KEYS)
                .map(|k| {
                    let n = usize::from(ph.n_modes().at(&[k]));
                    (0..n)
                        .map(|r| PhantomMode {
                            freq_hz: f64::from(ph.freq_hz().at(&[k, r])),
                            sigma: f64::from(ph.sigma().at(&[k, r])),
                            gain: f64::from(ph.gain().at(&[k, r])),
                            parity: if ph.parity().at(&[k, r]) == 1 {
                                PhantomParity::Odd
                            } else {
                                PhantomParity::Even
                            },
                        })
                        .collect()
                })
                .collect(),
        });
        let attack = AttackModel::from_model(m);
        Ok(Self {
            strings: pm.strings,
            pulses: dp.pulses.as_ref().map(|a| HammerPulses(a.data().to_vec())),
            keys,
            log10_b: m.curves().get("log10_B").map(|curve| {
                std::array::from_fn(|key| curve_at(curve, f32::from(FIRST_MIDI) + key as f32))
            }),
            velocity: VelocitySpec {
                v_min: pm.velocity.v_min,
                v_max: pm.velocity.v_max,
                gamma: pm.velocity.gamma,
            },
            soundboard,
            attack_layers: attack
                .as_ref()
                .map_or_else(Vec::new, |table| table.velocity_knots.clone()),
            attack_below_first_db: man
                .attack
                .as_ref()
                .and_then(|a| a.below_first_db_per_velocity)
                .unwrap_or(0.0),
            attack,
            noises,
            phantom,
        })
    }

    /// Where MIDI velocity `vel` falls between `layers`: `(lower layer, weight of the upper
    /// layer, velocity steps below the first)`, the same law as the measured model's.
    pub fn velocity_weights(layers: &[f64], vel: f64) -> (usize, f64, f64) {
        if layers.is_empty() {
            return (0, 0.0, 0.0);
        }
        let last = layers.len() - 1;
        if vel <= layers[0] {
            (0, 0.0, vel.max(0.0) - layers[0])
        } else if vel >= layers[last] {
            (last, 0.0, 0.0)
        } else {
            let j = layers.iter().rposition(|&x| x <= vel).unwrap_or(0);
            (j, (vel - layers[j]) / (layers[j + 1] - layers[j]), 0.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn physical() -> PianoModelV8 {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../models/piano/salamander-c5-physical/2026-12-10");
        PianoModelV8::load(&dir).unwrap()
    }

    /// The committed model's first mode of every key is the fundamental of string 0, and the
    /// mode order matches the Julia reference's column-major layout (string fastest).
    #[test]
    fn modes_follow_the_julia_layout() {
        let file = physical();
        let m = PhysicalModelData::new(&file).unwrap();
        for (k, key) in m.keys.iter().enumerate() {
            let first = key.modes.first().unwrap();
            assert_eq!((first.string_idx, first.pol_idx, first.partial), (0, 0, 1));
            assert_eq!(first.freq_hz, f64::from(file.freq_hz().at(&[k, 0, 0, 0])));
            // the first n_strings modes are the fundamental of each string (p, q, s order)
            for (s, mode) in key
                .modes
                .iter()
                .enumerate()
                .take(usize::from(key.n_strings))
            {
                assert_eq!((mode.string_idx, mode.partial), (s as u8, 1));
            }
            let n = file.n_partials().at(&[k, 0]) as usize;
            assert_eq!(key.modes.len(), n * 2 * usize::from(key.n_strings));
        }
        assert_eq!(m.soundboard.modes.len(), 334);
        assert_eq!(m.soundboard.n_coupled, 11);
        assert_eq!(m.attack_layers.len(), 6);
        assert!((m.attack_below_first_db - 0.36).abs() < 1e-12);
        assert!(m.log10_b.is_some());
        assert!(m.noises.is_some() && m.attack.is_some());
    }

    #[test]
    fn a_measured_model_is_rejected() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../models/piano/salamander-c5/2026-12-18");
        let err = PhysicalModelData::new(&PianoModelV8::load(&dir).unwrap()).unwrap_err();
        assert_eq!(err, ModelError::WrongModelKind("physical"));
    }

    #[test]
    fn velocity_weights_below_between_and_above() {
        let layers = [40.0, 60.5, 92.5];
        assert_eq!(
            PhysicalModelData::velocity_weights(&layers, 20.0),
            (0, 0.0, -20.0)
        );
        assert_eq!(
            PhysicalModelData::velocity_weights(&layers, 100.0),
            (2, 0.0, 0.0)
        );
        let (j, w, d) = PhysicalModelData::velocity_weights(&layers, 68.5);
        assert_eq!((j, d), (1, 0.0));
        assert!((w - 0.25).abs() < 1e-12);
    }

    #[test]
    fn velocity_weights_does_not_panic_on_empty_layers() {
        assert_eq!(
            PhysicalModelData::velocity_weights(&[], 64.0),
            (0, 0.0, 0.0)
        );
    }
}
