use super::{Palette, Ui, eyebrow, texts};
use crate::dsp::NoteField;
use crate::dsp::readouts::{InstrumentReadout, KeyReadout, PhysicalValues, StringReadout};

#[derive(Clone, Copy)]
pub(super) struct Absolute {
    pub(super) field: NoteField,
    pub(super) base: f64,
    pub(super) raw_base: f64,
    pub(super) power: f64,
}

impl Absolute {
    pub(super) fn is_physical(field: NoteField) -> bool {
        matches!(
            field,
            NoteField::HammerMass
                | NoteField::FeltStiffness
                | NoteField::FeltExponent
                | NoteField::StrikePosition
                | NoteField::HammerWidth
        )
    }

    pub(super) fn for_values(field: NoteField, values: &PhysicalValues) -> Option<Self> {
        let hammer = values.baseline?;
        let (base, raw_base, power) = match field {
            NoteField::HammerMass => (hammer.mass_g, hammer.mass_g, 1.0),
            NoteField::FeltStiffness => (
                values.felt_k_neutral_n_mm_p.unwrap_or(hammer.felt_k_n_mm_p),
                hammer.felt_k_n_mm_p,
                values.felt_stiffness_exponent.unwrap_or(1.0),
            ),
            NoteField::FeltExponent => (hammer.felt_p, hammer.felt_p, 1.0),
            NoteField::StrikePosition => (
                hammer.strike_position_ratio,
                hammer.strike_position_ratio,
                1.0,
            ),
            NoteField::HammerWidth => (hammer.width_ratio, hammer.width_ratio, 1.0),
            _ => return None,
        };
        (base.is_finite()
            && base > 0.0
            && raw_base.is_finite()
            && raw_base > 0.0
            && power.is_finite()
            && power > 0.0)
            .then_some(Self {
                field,
                base,
                raw_base,
                power,
            })
    }

    fn unit(self) -> &'static str {
        match self.field {
            NoteField::HammerMass => "g",
            NoteField::FeltStiffness => "N/mm^p",
            _ => "",
        }
    }

    fn value(self, stored: f64) -> f64 {
        match self.field {
            NoteField::FeltExponent if stored != 0.0 => (self.base + stored).clamp(1.5, 5.0),
            NoteField::FeltExponent => self.base,
            NoteField::StrikePosition if stored != 1.0 => (self.base * stored).clamp(0.02, 0.45),
            NoteField::FeltStiffness if self.power != 1.0 => self.base * stored.powf(self.power),
            _ => self.base * stored,
        }
    }

    pub(super) fn format(self, stored: f64) -> String {
        format_field(self.field, self.value(stored))
    }

    pub(super) fn parse(self, input: &str) -> Option<f64> {
        let text = input.trim();
        let number = text
            .strip_suffix(self.unit())
            .or_else(|| {
                if self.field == NoteField::FeltStiffness {
                    text.strip_suffix("N/mmᵖ")
                } else {
                    None
                }
            })
            .unwrap_or(text)
            .trim()
            .parse::<f64>()
            .ok()?;
        if !number.is_finite() {
            return None;
        }
        let positive = match self.field {
            NoteField::HammerWidth => number >= 0.0,
            _ => number > 0.0,
        };
        if !positive {
            return None;
        }
        let stored = if self.field == NoteField::FeltExponent {
            number - self.base
        } else if self.field == NoteField::FeltStiffness && self.power != 1.0 {
            (number / self.base).powf(self.power.recip())
        } else {
            number / self.base
        };
        stored.is_finite().then_some(stored)
    }

    pub(super) fn voiced_from_other_controls(self) -> bool {
        self.field == NoteField::FeltStiffness
            && (self.power != 1.0 || (self.base - self.raw_base).abs() > 1e-9 * self.raw_base)
    }

    pub(super) fn source(self, stored: f32) -> String {
        let model = if self.field == NoteField::FeltStiffness && self.power == 1.0 {
            format_field(self.field, self.raw_base)
        } else {
            self.format(f64::from(self.field.neutral()))
        };
        let mut source = texts::RELATIVE_MODEL.fill(&[("value", &model)]);
        if self.field == NoteField::StrikePosition {
            source.push_str(&format!(
                " · 1/{:.1}",
                self.value(f64::from(stored)).recip()
            ));
        }
        source
    }
}

fn format_field(field: NoteField, value: f64) -> String {
    match field {
        NoteField::HammerMass => format!("{value:.1} g"),
        NoteField::FeltStiffness => format!("{} N/mm^p", significant(value, 3, 0)),
        NoteField::FeltExponent => format!("{value:.2}"),
        _ => format!("{value:.3}"),
    }
}

fn significant(value: f64, digits: i32, minimum_decimals: usize) -> String {
    if value == 0.0 || !value.is_finite() {
        return value.to_string();
    }
    let places = digits - 1 - value.abs().log10().floor() as i32;
    let scale = 10f64.powi(places);
    let rounded = (value * scale).round() / scale;
    format!(
        "{rounded:.decimals$}",
        decimals = (places.max(0) as usize).max(minimum_decimals)
    )
}

fn hz(value: f64) -> String {
    format!(
        "{value:.decimals$} Hz",
        decimals = if value.abs() < 100.0 { 2 } else { 1 }
    )
}

pub(super) fn seconds(value: f64) -> String {
    if value > 1.0 {
        format!("{} s", significant(value, 2, 0))
    } else {
        format!("{value:.2} s")
    }
}

fn speed(value: f64) -> String {
    format!("{} m/s", significant(value, 2, 0))
}

fn value(ui: &mut Ui, label: &str, value: impl std::fmt::Display) {
    ui.label(format!("{label} · {value}"));
}

fn optional(ui: &mut Ui, label: &str, number: Option<f64>, format: impl FnOnce(f64) -> String) {
    if let Some(number) = number {
        value(ui, label, format(number));
    }
}

fn heading(ui: &mut Ui, palette: Palette) {
    ui.add_space(4.0);
    ui.label(eyebrow(texts::PHYSICAL_VALUES.text(), palette));
}

fn decay(ui: &mut Ui, f0: Option<f64>, free: Option<f64>, damped: Option<f64>, b: Option<f64>) {
    optional(ui, "f₀", f0, hz);
    optional(ui, texts::FREE_T60.text(), free, seconds);
    optional(ui, texts::DAMPED_T60.text(), damped, seconds);
    optional(ui, "B", b, |v| format!("{v:.1e}"));
}

pub(super) fn show_note(ui: &mut Ui, palette: Palette, key: &KeyReadout) {
    heading(ui, palette);
    decay(
        ui,
        key.f0_hz,
        key.free_t60_s,
        key.damped_t60_s,
        key.inharmonicity_b,
    );
    value(
        ui,
        contact_label(key),
        format!("{:.2} ms", key.contact_mf_ms),
    );
    optional(ui, texts::UNISON_BEAT.text(), key.unison_beat_hz, hz);
    if let Some(hammer) = key.hammer {
        value(
            ui,
            "v_H (pp / mf / ff)",
            hammer.speed_m_s.map(speed).join(" / "),
        );
        for (label, field, number) in [
            ("m_H", NoteField::HammerMass, hammer.mass_g),
            ("K_H", NoteField::FeltStiffness, hammer.felt_k_n_mm_p),
            ("p", NoteField::FeltExponent, hammer.felt_p),
            (
                "x₀/L",
                NoteField::StrikePosition,
                hammer.strike_position_ratio,
            ),
            ("w_H/L", NoteField::HammerWidth, hammer.width_ratio),
        ] {
            value(ui, label, format_field(field, number));
        }
    }
    optional(ui, "M_s", key.modal_mass_g, |v| format!("{v:.2} g"));
    if let Some(geometry) = key.geometry {
        value(ui, "L", format!("{:.1} mm", geometry.length_mm));
        value(ui, "T", format!("{:.0} N", geometry.tension_n));
        value(ui, "d", format!("{:.1} mm", geometry.core_diameter_mm));
        value(ui, "μ", format!("{:.2} g/m", geometry.linear_density_g_m));
    }
}

pub(super) fn contact_label(key: &KeyReadout) -> &'static str {
    if key.hammer.is_some() {
        texts::CONTACT_ESTIMATE.text()
    } else {
        "T_c (mf)"
    }
}

pub(super) fn show_string(ui: &mut Ui, palette: Palette, string: &StringReadout) {
    heading(ui, palette);
    decay(
        ui,
        string.f0_hz,
        string.free_t60_s,
        string.damped_t60_s,
        string.inharmonicity_b,
    );
    optional(
        ui,
        texts::BEAT_FIRST.text(),
        string.beat_against_first_hz,
        hz,
    );
}

pub(super) fn show_instrument(ui: &mut Ui, palette: Palette, instrument: &InstrumentReadout) {
    let Some([min, max]) = instrument.hammer_speed_range_m_s else {
        return;
    };
    heading(ui, palette);
    value(ui, "v_H", format!("{}–{}", speed(min), speed(max)));
    optional(ui, "v_H (mf)", instrument.hammer_speed_mf_m_s, speed);
    optional(ui, "Y₀", instrument.bridge_admittance_s_kg, |v| {
        format!("{v:.1e} s/kg")
    });
    optional(ui, "Z_b", instrument.bridge_impedance_kg_s, |v| {
        format!("{v:.1e} kg/s")
    });
}

pub(in crate::editor) fn hover(physical: bool, index: usize) -> Option<&'static str> {
    use crate::params::{BRIGHTNESS, CONTACT};
    match (index, physical) {
        (BRIGHTNESS, true) => Some(texts::BRIGHT_PHYSICAL.text()),
        (BRIGHTNESS, false) => Some(texts::BRIGHT_MEASURED.text()),
        (CONTACT, true) => Some(texts::CONTACT_PHYSICAL.text()),
        (CONTACT, false) => Some(texts::CONTACT_MEASURED.text()),
        _ => None,
    }
}

pub(super) fn effect(
    values: &crate::dsp::readouts::PhysicalValues,
    index: usize,
) -> Option<String> {
    use crate::params::{BRIGHTNESS, CONTACT, RELEASE, SUSTAIN};
    let key = &values.key;
    match index {
        SUSTAIN => Some(format!(
            "{} {}",
            texts::FREE_T60.text(),
            seconds(key.free_t60_s?)
        )),
        RELEASE => Some(format!(
            "{} {}",
            texts::DAMPED_T60.text(),
            seconds(key.damped_t60_s?)
        )),
        CONTACT => Some(format!(
            "{} {:.2} ms",
            contact_label(key),
            key.contact_mf_ms
        )),
        BRIGHTNESS if key.hammer.is_some() => Some(format!(
            "{} ×{}, {} {:.2} ms",
            texts::FELT_K.text(),
            significant(values.brightness_factor, 2, 0),
            contact_label(key),
            key.contact_mf_ms
        )),
        BRIGHTNESS => Some(format!(
            "{} {:+.1} dB/oct",
            texts::SPECTRAL_TILT.text(),
            4.0 * values.brightness_factor.log10()
        )),
        _ => None,
    }
}
