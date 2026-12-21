//! Physical quantities for inspection, computed from uncapped model modes off the audio thread.

use crate::model_file::{FIRST_MIDI, KEYS, ModelData, PianoModelV8};
use crate::shape_velocity;

use super::model::curve_at;
use super::physical::coeffs::{estimated_b, recorded_cents as physical_cents, recorded_hz_from};
use super::physical::hammer::hammer_speed;
use super::tuning::{key_cents, key_cents_from, recorded_cents, recorded_hz};
use super::{
    KeyTargets, ModelError, NoteEdits, NoteField, PhysicalModelData, PianoModel, Settings,
    StringEdits, StringField,
};

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct InstrumentReadout {
    pub hammer_speed_range_m_s: Option<[f64; 2]>,
    pub hammer_speed_mf_m_s: Option<f64>,
    pub bridge_admittance_s_kg: Option<f64>,
    pub bridge_impedance_kg_s: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StringReadout {
    /// Zero-based index of the physical string.
    pub index: u8,
    pub f0_hz: Option<f64>,
    pub beat_against_first_hz: Option<f64>,
    pub free_t60_s: Option<f64>,
    pub damped_t60_s: Option<f64>,
    pub inharmonicity_b: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HammerReadout {
    /// Speeds at input velocities 32, 64 and 112, respectively.
    pub speed_m_s: [f64; 3],
    pub mass_g: f64,
    pub felt_k_n_mm_p: f64,
    pub felt_p: f64,
    pub strike_position_ratio: f64,
    pub width_ratio: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StringGeometry {
    pub length_mm: f64,
    pub tension_n: f64,
    pub core_diameter_mm: f64,
    pub linear_density_g_m: f64,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KeyReadout {
    pub midi: u8,
    /// Partial 1 on string 1 in the first polarisation (first component for measured-modal).
    pub f0_hz: Option<f64>,
    pub free_t60_s: Option<f64>,
    pub damped_t60_s: Option<f64>,
    pub inharmonicity_b: Option<f64>,
    /// Rigid-string estimate for physical models, fitted contact time for measured-modal.
    pub contact_mf_ms: f64,
    pub hammer: Option<HammerReadout>,
    pub modal_mass_g: Option<f64>,
    pub unison_beat_hz: Option<f64>,
    pub geometry: Option<StringGeometry>,
    pub strings: Vec<StringReadout>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PianoReadouts {
    pub instrument: InstrumentReadout,
    pub keys: [KeyReadout; KEYS],
}

fn t60(sigma: f64) -> Option<f64> {
    (sigma > 0.0)
        .then(|| 1000f64.ln() / sigma)
        .filter(|value| value.is_finite())
}

/// Undamped contact duration against a rigid string, in seconds.
pub fn rigid_contact_seconds(mass_kg: f64, felt_k: f64, felt_p: f64, speed_m_s: f64) -> f64 {
    if !(mass_kg.is_finite()
        && mass_kg > 0.0
        && felt_k.is_finite()
        && felt_k > 0.0
        && felt_p.is_finite()
        && felt_p > 1.0
        && speed_m_s.is_finite()
        && speed_m_s > 0.0)
    {
        return 0.0;
    }
    let a = 1.0 / (felt_p + 1.0);
    let x = super::physical::rigid_compression(mass_kg, felt_k, felt_p, speed_m_s);
    let t = 2.0 * x / speed_m_s * std::f64::consts::PI.sqrt() * libm::tgamma(1.0 + a)
        / libm::tgamma(0.5 + a);
    if t.is_finite() && t > 0.0 { t } else { 0.0 }
}

fn measured_estimated_b(key: &super::model::KeyModel) -> Option<f64> {
    let freq = |partial: u16| {
        key.partial
            .iter()
            .enumerate()
            .find(|&(i, &p)| {
                p == partial
                    && key.polarisation.get(i).copied().unwrap_or(0) == 0
                    && key.component.get(i).copied().unwrap_or(0) == 0
            })
            .or_else(|| key.partial.iter().enumerate().find(|&(_, &p)| p == partial))
            .map(|(i, _)| key.modes[i].freq)
    };
    let (f1, f2) = (freq(1)?, freq(2)?);
    if f1 <= 0.0 {
        return None;
    }
    let r2 = (f2 / (2.0 * f1)).powi(2);
    (r2 > 1.0 && r2 < 4.0).then(|| (r2 - 1.0) / (4.0 - r2))
}

fn geometry(model: &PianoModelV8, midi: u8) -> Option<StringGeometry> {
    let at = |name| {
        model
            .curves()
            .get(name)
            .map(|curve| curve_at(curve, f32::from(midi)))
    };
    Some(StringGeometry {
        length_mm: at("length_m")? * 1000.0,
        tension_n: at("tension_n")?,
        core_diameter_mm: at("core_diameter_mm")?,
        linear_density_g_m: at("linear_density_kg_m")? * 1000.0,
    })
}

enum ParsedModel {
    Physical(Box<PhysicalModelData>),
    Measured(Box<PianoModel>),
}

impl ParsedModel {
    fn from_file(file: &PianoModelV8) -> Result<Self, ModelError> {
        match file.data() {
            ModelData::Physical(_) => Ok(Self::Physical(Box::new(PhysicalModelData::new(file)?))),
            ModelData::Measured(_) => Ok(Self::Measured(Box::new(PianoModel::new(file)?))),
        }
    }
}

/// Compute values for every key of an already loaded model. Pass the instrument's Velocity
/// curve and Hardest touch values from the parameter store, and the active tuning targets if any.
/// This may allocate and should be called off the audio thread.
pub fn readouts(
    file: &PianoModelV8,
    settings: &Settings,
    notes: &NoteEdits,
    strings: &StringEdits,
    velocity_curve: f32,
    hardest_touch: f32,
    targets: Option<&KeyTargets>,
) -> Result<PianoReadouts, ModelError> {
    let parsed = ParsedModel::from_file(file)?;
    Ok(readouts_from_parsed(
        file,
        &parsed,
        settings,
        notes,
        strings,
        velocity_curve,
        hardest_touch,
        targets,
    ))
}

#[allow(clippy::too_many_arguments)]
fn readouts_from_parsed(
    file: &PianoModelV8,
    parsed: &ParsedModel,
    settings: &Settings,
    notes: &NoteEdits,
    strings: &StringEdits,
    velocity_curve: f32,
    hardest_touch: f32,
    targets: Option<&KeyTargets>,
) -> PianoReadouts {
    let midi_vel = [32.0, 64.0, 112.0]
        .map(|v| 127.0 * f64::from(shape_velocity(v / 127.0, velocity_curve, hardest_touch)));
    let ratio = |k: usize, shift: f64, recorded_hz: f64| {
        let a4 = f64::from(settings.a4_hz);
        let mut ratio = if let Some(hz) = targets.and_then(|t| t.key_hz(k, a4)) {
            hz / recorded_hz
        } else {
            (shift / 1200.0).exp2() * (a4 / f64::from(Settings::A4_DEFAULT))
        };
        let cents = notes.key_value(k, NoteField::Tune);
        if cents != 0.0 {
            ratio *= (f64::from(cents) / 1200.0).exp2();
        }
        ratio
    };
    match parsed {
        ParsedModel::Physical(model) => {
            let recorded = physical_cents(&model.keys);
            let cents = key_cents_from(model.log10_b.as_ref(), &recorded, settings);
            let law = model.velocity;
            let speeds = midi_vel.map(|v| hammer_speed(law.v_min, law.v_max, law.gamma, v));
            let y0 = model.soundboard.y0;
            let instrument = InstrumentReadout {
                hammer_speed_range_m_s: Some([law.v_min, law.v_max]),
                hammer_speed_mf_m_s: Some(speeds[1]),
                bridge_admittance_s_kg: y0.is_finite().then_some(y0),
                bridge_impedance_kg_s: (y0 > 0.0).then(|| y0.recip()).filter(|v| v.is_finite()),
            };
            let keys = std::array::from_fn(|k| {
                let key = &model.keys[k];
                let midi = FIRST_MIDI + k as u8;
                let b = model.log10_b.as_ref().map(|log| 10f64.powf(log[k]));
                let ratio = ratio(k, cents[k] - recorded[k], recorded_hz_from(&model.keys, k));
                let edit = |field| notes.key_value(k, field);
                let hammer = key.hammer.voiced(law, settings, edit);
                let level = 10f64.powf(f64::from(edit(NoteField::Level)) / 20.0);
                let speeds = speeds.map(|speed| speed * level);
                let sustain = f64::from(
                    NoteField::Sustain.compose(settings.sustain, edit(NoteField::Sustain)),
                );
                let release = f64::from(
                    NoteField::Release.compose(settings.release, edit(NoteField::Release)),
                );
                let mut per_string: Vec<_> = (0..key.n_strings)
                    .map(|index| {
                        let local =
                            |field| f64::from(strings.key_value(k, usize::from(index), field));
                        let mode = key.modes.iter().find(|mode| {
                            mode.partial == 1 && mode.pol_idx == 0 && mode.string_idx == index
                        });
                        let free = mode.map(|m| {
                            m.sigma_int / (sustain * local(StringField::Sustain)).max(1e-6)
                        });
                        let base_b = b.or_else(|| {
                            let est = estimated_b(&key.modes, index);
                            (est > 0.0).then_some(est)
                        });
                        StringReadout {
                            index,
                            f0_hz: mode.map(|m| {
                                m.freq_hz * ratio * (local(StringField::Detune) / 1200.0).exp2()
                            }),
                            beat_against_first_hz: None,
                            free_t60_s: free.and_then(t60),
                            damped_t60_s: mode.zip(free).and_then(|(m, free)| {
                                t60((m.sigma_damped
                                    / (release * local(StringField::Release)).max(1e-6))
                                .max(free))
                            }),
                            inharmonicity_b: base_b
                                .map(|b| b * local(StringField::Inharmonicity).max(0.0)),
                        }
                    })
                    .collect();
                let first = per_string.first().copied();
                let mut min = f64::INFINITY;
                let mut max = f64::NEG_INFINITY;
                let mut counted = 0usize;
                for string in &mut per_string {
                    if let Some(hz) = string.f0_hz {
                        min = min.min(hz);
                        max = max.max(hz);
                        counted += 1;
                        if string.index > 0 {
                            string.beat_against_first_hz =
                                first.and_then(|f| f.f0_hz).map(|f0| (hz - f0).abs());
                        }
                    }
                }
                KeyReadout {
                    midi,
                    f0_hz: first.and_then(|s| s.f0_hz),
                    free_t60_s: first.and_then(|s| s.free_t60_s),
                    damped_t60_s: first.and_then(|s| s.damped_t60_s),
                    inharmonicity_b: first.and_then(|s| s.inharmonicity_b),
                    contact_mf_ms: 1000.0
                        * rigid_contact_seconds(
                            hammer.mass_kg,
                            hammer.felt_k,
                            hammer.felt_p,
                            speeds[1],
                        ),
                    hammer: Some(HammerReadout {
                        speed_m_s: speeds,
                        mass_g: hammer.mass_kg * 1000.0,
                        felt_k_n_mm_p: hammer.felt_k * 0.001f64.powf(hammer.felt_p),
                        felt_p: hammer.felt_p,
                        strike_position_ratio: hammer.strike_pos,
                        width_ratio: hammer.width_ratio,
                    }),
                    modal_mass_g: Some(key.modal_mass_kg * 1000.0),
                    unison_beat_hz: (counted >= 2 && min.is_finite() && max.is_finite())
                        .then_some(max - min),
                    geometry: geometry(file, midi),
                    strings: per_string,
                }
            });
            PianoReadouts { instrument, keys }
        }
        ParsedModel::Measured(model) => {
            let cents = key_cents(model, settings);
            let keys = std::array::from_fn(|k| {
                let key = &model.keys[k];
                let midi = FIRST_MIDI + k as u8;
                let ratio = ratio(
                    k,
                    cents[k] - recorded_cents(model, k),
                    recorded_hz(model, k),
                );
                let mode = key
                    .partial
                    .iter()
                    .position(|&partial| partial == 1)
                    .map(|i| &key.modes[i]);
                let sustain = (f64::from(settings.sustain)
                    * f64::from(notes.key_value(k, NoteField::Sustain)))
                .max(1e-6);
                let release = (f64::from(settings.release)
                    * f64::from(notes.key_value(k, NoteField::Release)))
                .max(1e-6);
                let contact = (f64::from(settings.contact)
                    * f64::from(notes.key_value(k, NoteField::Contact)))
                .max(1e-6);
                let free = mode.map(|m| m.decay / sustain);
                KeyReadout {
                    midi,
                    f0_hz: mode.map(|m| m.freq * ratio),
                    free_t60_s: free.and_then(t60),
                    damped_t60_s: mode
                        .zip(free)
                        .and_then(|(m, free)| t60((m.damped / release).max(free))),
                    inharmonicity_b: model
                        .log10_b
                        .as_ref()
                        .map(|log| 10f64.powf(log[k]))
                        .or_else(|| measured_estimated_b(key)),
                    contact_mf_ms: 1000.0 * model.contact_s(k, midi_vel[1]) * contact,
                    hammer: None,
                    modal_mass_g: None,
                    unison_beat_hz: None,
                    geometry: geometry(file, midi),
                    strings: Vec::new(),
                }
            });
            PianoReadouts {
                instrument: InstrumentReadout::default(),
                keys,
            }
        }
    }
}

#[cfg(test)]
mod tests;

/// Snapshot used by the local and remote inspectors.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PhysicalValues {
    pub instrument: InstrumentReadout,
    pub key: KeyReadout,
    pub baseline: Option<HammerReadout>,
    pub brightness_factor: f64,
    /// Voiced felt stiffness in `N/mm^p` at neutral `NoteField::FeltStiffness = 1`
    /// (with current Brightness, Hammer contact, Hammer mass and Felt exponent applied).
    #[serde(default)]
    pub felt_k_neutral_n_mm_p: Option<f64>,
    /// Power relating `NoteField::FeltStiffness` factor to voiced `K_H`: `(p + 1) / (p_0 + 1)`.
    #[serde(default)]
    pub felt_stiffness_exponent: Option<f64>,
}

#[derive(PartialEq)]
struct ReadoutInputs {
    settings: Settings,
    notes: NoteEdits,
    strings: StringEdits,
    velocity_curve: f32,
    hardest_touch: f32,
    targets: Option<KeyTargets>,
}

#[derive(Default)]
pub(crate) struct ReadoutCache {
    model: Option<std::sync::Arc<PianoModelV8>>,
    parsed: Option<ParsedModel>,
    baseline: Option<PianoReadouts>,
    current: Option<(ReadoutInputs, Option<PianoReadouts>)>,
    #[cfg(test)]
    builds: usize,
}

impl ReadoutCache {
    pub(crate) fn get(
        &mut self,
        model: std::sync::Arc<PianoModelV8>,
        params: &crate::params::SharedParams,
        note: u8,
    ) -> Option<PhysicalValues> {
        use crate::params::*;
        let cells = params.store.cells();
        let value = |index: usize| cells[index].value();
        let settings = Settings {
            sustain: value(SUSTAIN),
            a4_hz: value(A4),
            tuning: value(TUNING) as usize,
            stretch: value(STRETCH),
            temperament: value(TEMPERAMENT) as usize,
            root: value(ROOT) as usize,
            mts: value(MTS) >= 0.5,
            brightness: value(BRIGHTNESS),
            release: value(RELEASE),
            contact: value(CONTACT),
            ..Settings::default()
        };
        let inputs = ReadoutInputs {
            targets: params.recompute.targets(&settings),
            settings,
            notes: params.recompute.note_edits(),
            strings: params.recompute.string_edits(),
            velocity_curve: value(VELOCITY_CURVE),
            hardest_touch: value(HARDEST_TOUCH),
        };
        if self
            .model
            .as_ref()
            .is_none_or(|old| !std::sync::Arc::ptr_eq(old, &model))
        {
            self.parsed = ParsedModel::from_file(&model).ok();
            self.baseline = match self.parsed.as_ref() {
                Some(parsed @ ParsedModel::Physical(_)) => Some(readouts_from_parsed(
                    &model,
                    parsed,
                    &Settings::default(),
                    &NoteEdits::default(),
                    &StringEdits::default(),
                    DESCRIPTIONS[VELOCITY_CURVE].default,
                    DESCRIPTIONS[HARDEST_TOUCH].default,
                    None,
                )),
                _ => None,
            };
            self.model = Some(model.clone());
            self.current = None;
        }
        if self.current.as_ref().is_none_or(|(old, _)| old != &inputs) {
            let result = self.parsed.as_ref().map(|parsed| {
                readouts_from_parsed(
                    &model,
                    parsed,
                    &inputs.settings,
                    &inputs.notes,
                    &inputs.strings,
                    inputs.velocity_curve,
                    inputs.hardest_touch,
                    inputs.targets.as_ref(),
                )
            });
            self.current = Some((inputs, result));
            #[cfg(test)]
            {
                self.builds += 1;
            }
        }
        let (inputs, current) = self.current.as_ref()?;
        let current = current.as_ref()?;
        let index = usize::from(note.checked_sub(FIRST_MIDI)?);
        let key = current.keys.get(index)?.clone();
        let (felt_k_neutral_n_mm_p, felt_stiffness_exponent) = match self.parsed.as_ref() {
            Some(ParsedModel::Physical(phys)) => {
                let raw = phys.keys[index].hammer;
                let neutral_k = raw.voiced(phys.velocity, &inputs.settings, |field| {
                    if field == NoteField::FeltStiffness {
                        1.0
                    } else {
                        inputs.notes.key_value(index, field)
                    }
                });
                (
                    Some(neutral_k.felt_k * 0.001f64.powf(neutral_k.felt_p)),
                    Some((neutral_k.felt_p + 1.0) / (raw.felt_p + 1.0)),
                )
            }
            _ => (None, None),
        };
        Some(PhysicalValues {
            instrument: current.instrument.clone(),
            key,
            baseline: self
                .baseline
                .as_ref()
                .and_then(|base| base.keys[index].hammer),
            brightness_factor: 10f64.powf(
                f64::from(NoteField::Brightness.compose(
                    inputs.settings.brightness,
                    inputs.notes.value(note, NoteField::Brightness),
                )) / 4.0,
            ),
            felt_k_neutral_n_mm_p,
            felt_stiffness_exponent,
        })
    }
}
