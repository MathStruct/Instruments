//! The engine's own copy of a measured-modal model: per key, the list of its modes with
//! everything the engine needs, independent of the sample rate. Built off the audio thread from
//! `instruments_model_format::piano::PianoModelV8` (T-015 / T-067), which has already validated it.

use instruments_model_format::piano::{Curve, FIRST_MIDI, KEYS, ModelData, PianoModelV8};

use super::attack::{AttackModel, NoisesModel};

/// Why a model cannot be played by this engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    /// The engine renders stereo; a model with more than two channels needs a mixdown rule.
    TooManyChannels(usize),
    /// Expected a `measured-modal` model where a `physical` model was supplied (or vice versa).
    WrongModelKind(&'static str),
}

impl core::fmt::Display for ModelError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TooManyChannels(c) => {
                write!(
                    f,
                    "the piano engine plays 1 or 2 channels, the model has {c}"
                )
            }
            Self::WrongModelKind(expected) => {
                write!(f, "expected a {expected} piano model")
            }
        }
    }
}

impl std::error::Error for ModelError {}

/// One mode (a component of a partial on one polarisation), rate-independent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mode {
    /// Frequency (Hz).
    pub freq: f64,
    /// Free decay rate σ (1/s).
    pub decay: f64,
    /// Prompt decay attributable to the bridge (1/s).
    pub bridge_decay: f64,
    /// Decay rate with the damper down (1/s).
    pub damped: f64,
    /// Output gains `[left re, left im, right re, right im]`.
    pub gain: [f32; 4],
}

/// One key's modes and their excitation per velocity layer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KeyModel {
    /// Whether the key has a damper.
    pub has_damper: bool,
    /// The modes, in the order (string, polarisation, partial).
    pub modes: Vec<Mode>,
    /// Excitation in dB, `[layer][mode]` flattened: `excite_db[v * modes.len() + i]`.
    pub excite_db: Vec<f32>,
    /// Per mode, the tilt below the first layer in dB per velocity step (format v4, T-035):
    /// `s(key) · (log2 p − pivot)` for the mode's partial number `p`. Empty means none.
    pub tilt_db_per_velocity: Vec<f32>,
    /// Hammer contact time (s) per layer (T-042).
    pub contact_s: Vec<f64>,
    /// Per mode, its partial number (1 = the fundamental), for edits by partial (T-047).
    /// Empty means every mode counts as partial 1.
    pub partial: Vec<u16>,
    pub component: Vec<u8>,
    pub polarisation: Vec<u8>,
    /// Per-mode pedal-down string excitation in dB. Empty for models without noises.
    pub breath_excite_db: Vec<f32>,
}

/// The rate-independent model the engine plays.
#[derive(Debug, Clone, PartialEq)]
pub struct PianoModel {
    /// 88 keys, key `k` is MIDI `21 + k`.
    pub keys: Vec<KeyModel>,
    /// Fitted log10 inharmonicity at each MIDI key, when supplied.
    pub log10_b: Option<[f64; KEYS]>,
    /// MIDI velocity of each excitation layer, strictly increasing.
    pub layers: Vec<f64>,
    /// Slope below the first layer, dB per MIDI velocity step (format v3, T-050).
    pub below_first_db_per_velocity: f64,
    /// The parametric attack (format v5, T-063), if the model has one.
    pub attack: Option<AttackModel>,
    /// Mechanical noise envelopes and trigger settings, if present.
    pub noises: Option<NoisesModel>,
}

impl PianoModel {
    /// Copies a validated v8 `measured-modal` model into the engine's layout. Allocates.
    pub fn new(m: &PianoModelV8) -> Result<Self, ModelError> {
        let man = m.manifest();
        let (Some(mm), ModelData::Measured(dm)) = (man.measured(), m.data()) else {
            return Err(ModelError::WrongModelKind("measured-modal"));
        };
        let (s_n, q_n, v_n, c_n) = (
            man.max_strings,
            man.polarisations,
            mm.velocity_layers,
            man.channels,
        );
        if c_n > 2 {
            return Err(ModelError::TooManyChannels(c_n));
        }
        let right = c_n - 1; // C = 1: both sides hear channel 0
        let keys = (0..KEYS)
            .map(|k| {
                let mut modes = Vec::new();
                let mut index = Vec::new(); // (s, q, n) per mode, for the excitation
                for s in 0..s_n {
                    let np = usize::from(m.n_partials().at(&[k, s]));
                    for q in 0..q_n {
                        for n in 0..np {
                            let g =
                                |c: usize, part: usize| dm.out_gain().at(&[c, k, s, q, n, part]);
                            let decay = f64::from(dm.decay().at(&[k, s, q, n]));
                            let bridge_decay = if s == 0
                                && q == 0
                                && s_n > 1
                                && n < usize::from(m.n_partials().at(&[k, 1]))
                            {
                                let slow_decay = f64::from(dm.decay().at(&[k, 1, q, n]));
                                (decay - slow_decay).max(0.0)
                            } else {
                                0.0
                            };
                            modes.push(Mode {
                                freq: f64::from(m.freq_hz().at(&[k, s, q, n])),
                                decay,
                                bridge_decay,
                                damped: f64::from(dm.damped_decay().at(&[k, s, n])),
                                gain: [g(0, 0), g(0, 1), g(right, 0), g(right, 1)],
                            });
                            index.push((s, q, n));
                        }
                    }
                }
                let excite_db = (0..v_n)
                    .flat_map(|v| index.iter().map(move |&(s, q, n)| (v, s, q, n)))
                    .map(|(v, s, q, n)| dm.excite_db().at(&[v, k, s, q, n]))
                    .collect();
                let slope = mm.excitation.tilt_at(f64::from(FIRST_MIDI) + k as f64);
                let tilt_db_per_velocity = index
                    .iter()
                    .map(|&(_, _, n)| mm.excitation.partial_tilt(slope, n + 1))
                    .collect();
                let breath_excite_db = m.noises().map_or_else(Vec::new, |noises| {
                    index
                        .iter()
                        .map(|&(s, q, n)| noises.pedal_breath_excite_db().at(&[k, s, q, n]))
                        .collect()
                });
                KeyModel {
                    has_damper: m.has_damper().at(&[k]) == 1,
                    modes,
                    breath_excite_db,
                    excite_db,
                    tilt_db_per_velocity,
                    contact_s: (0..v_n)
                        .map(|v| f64::from(dm.contact_s().at(&[v, k])))
                        .collect(),
                    component: index.iter().map(|&(s, _, _)| s as u8).collect(),
                    polarisation: index.iter().map(|&(_, q, _)| q as u8).collect(),
                    partial: index.iter().map(|&(_, _, n)| (n + 1) as u16).collect(),
                }
            })
            .collect();
        Ok(Self {
            keys,
            log10_b: m.curves().get("log10_B").map(|curve| {
                std::array::from_fn(|key| curve_at(curve, f32::from(FIRST_MIDI) + key as f32))
            }),
            layers: dm
                .velocity_layers()
                .data()
                .iter()
                .map(|&v| f64::from(v))
                .collect(),
            below_first_db_per_velocity: mm.excitation.below_first_layer_db_per_velocity,
            attack: m.attack().map(|a| {
                let shape = a.power_db().shape();
                AttackModel {
                    keys: a.keys().data().to_vec(),
                    bands: a.band_hz().data().iter().map(|&f| f64::from(f)).collect(),
                    step_s: man.attack.as_ref().map_or(0.01, |s| s.step_s),
                    points: shape[4],
                    channels: shape[2],
                    layers: shape[0],
                    power_db: a.power_db().data().to_vec(),
                }
            }),
            noises: m
                .noises()
                .zip(man.noises.as_ref())
                .map(|(n, spec)| NoisesModel {
                    bands: n.band_hz().data().iter().map(|&f| f64::from(f)).collect(),
                    release_keys: n.release_keys().data().to_vec(),
                    step_s: spec.step_s,
                    channels: c_n,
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
                }),
        })
    }

    /// Where MIDI velocity `vel` falls between the layers: `(lower layer, weight of the upper
    /// layer, velocity steps below the first layer)`, so that a mode's excitation is
    /// `E = (1 − w)·E[j] + w·E[j+1] + d·(below_first_db_per_velocity + tilt)` with `d ≤ 0`
    /// (formats v3 and v4, *Excitation*; the Julia reference's `excitation_db`). `j + 1` is only
    /// read when `w > 0`; `d` is 0 from the first layer up.
    pub fn velocity_weights(&self, vel: f64) -> (usize, f64, f64) {
        let l = &self.layers;
        let last = l.len() - 1;
        if vel <= l[0] {
            (0, 0.0, vel.max(0.0) - l[0])
        } else if vel >= l[last] {
            (last, 0.0, 0.0)
        } else {
            let j = l.iter().rposition(|&x| x <= vel).unwrap_or(0);
            (j, (vel - l[j]) / (l[j + 1] - l[j]), 0.0)
        }
    }

    /// The hammer contact time (s) of key `k` at MIDI velocity `vel`: linear in velocity
    /// between the layers, held outside them (the Julia reference's `contact_s`).
    pub fn contact_s(&self, k: usize, vel: f64) -> f64 {
        let (j, w, _) = self.velocity_weights(vel);
        let c = &self.keys[k].contact_s;
        if w > 0.0 {
            (1.0 - w) * c[j] + w * c[j + 1]
        } else {
            c[j]
        }
    }
}

// Curves may also be supplied as sparse MIDI knots; hold the endpoints and
// interpolate linearly in the stored units between knots.
fn curve_at(curve: &Curve, midi: f32) -> f64 {
    let upper = curve.knots.partition_point(|&knot| knot <= midi);
    if upper == 0 {
        return f64::from(curve.values[0]);
    }
    let lower = upper - 1;
    let low = f64::from(curve.values[lower]);
    if upper == curve.knots.len() || midi == curve.knots[lower] {
        return low;
    }
    let start = f64::from(curve.knots[lower]);
    let amount = (f64::from(midi) - start) / (f64::from(curve.knots[upper]) - start);
    low + amount * (f64::from(curve.values[upper]) - low)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layered(slope: f64) -> PianoModel {
        PianoModel {
            keys: Vec::new(),
            log10_b: None,
            layers: vec![40.0, 60.5, 92.5, 124.0],
            below_first_db_per_velocity: slope,
            attack: None,
            noises: None,
        }
    }

    /// Below the first layer: lower layer 0 and `d = vel − first` (≤ 0, clamped at velocity
    /// 0); between the layers the upper layer's weight; above the last layer that layer alone.
    #[test]
    fn velocity_weights_below_between_and_above_the_layers() {
        let m = layered(0.36);
        for vel in [0.0, 1.0, 13.5, 20.0, 39.9, 40.0] {
            let (j, w, d) = m.velocity_weights(vel);
            assert_eq!((j, w), (0, 0.0), "vel {vel}");
            assert!((d - (vel - 40.0)).abs() < 1e-12, "vel {vel}: {d}");
        }
        assert_eq!(m.velocity_weights(-5.0).2, m.velocity_weights(0.0).2);
        let (j, w, d) = m.velocity_weights(76.5);
        assert_eq!((j, d), (1, 0.0));
        assert!((w - 0.5).abs() < 1e-12);
        for vel in [124.0, 127.0] {
            assert_eq!(m.velocity_weights(vel), (3, 0.0, 0.0));
        }
    }

    /// Format v4 (T-035 D1 b, D3), written from the page: each mode's tilt below the first
    /// layer is `s(key) · (log2 p − 0.244)` dB per velocity step, `s` 0.115, 0.323, 0.298, 0.117,
    /// 0 at MIDI 36, 48, 66, 78, 90, linear between and held outside.
    #[test]
    fn committed_model_tilts_each_mode_by_its_partial_number() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../models/piano/salamander-c5/2026-12-09");
        let file = PianoModelV8::load(&dir).unwrap();
        let m = PianoModel::new(&file).unwrap();
        // (MIDI key, s)
        for (midi, slope) in [
            (21, 0.115),
            (36, 0.115),
            (42, 0.219),
            (57, 0.3105),
            (72, 0.2075),
            (84, 0.0585),
            (90, 0.0),
            (108, 0.0),
        ] {
            let k = usize::from(midi - FIRST_MIDI);
            let key = &m.keys[k];
            assert_eq!(key.tilt_db_per_velocity.len(), key.modes.len());
            // modes run (string, polarisation, partial); partial numbers restart per string
            let mut p = 0usize;
            let mut last = f64::NEG_INFINITY;
            for (i, mode) in key.modes.iter().enumerate() {
                p = if mode.freq < last { 1 } else { p + 1 };
                last = mode.freq;
                let want = slope * ((p as f64).log2() - 0.244);
                let got = f64::from(key.tilt_db_per_velocity[i]);
                assert!(
                    (got - want).abs() < 1e-5,
                    "MIDI {midi} mode {i} (p {p}): {got} vs {want}"
                );
            }
        }
    }
}
