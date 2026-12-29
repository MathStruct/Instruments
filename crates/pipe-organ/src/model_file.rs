//! Reads the pipe organ's model file (Spec 005): one row of coefficients per pipe and rate.

use std::collections::BTreeMap;

use instruments_model_format::{
    Array, Error, Result, Source, TensorEntry, TensorFile, check_sources, decode_manifest, is_label,
};
use serde::Deserialize;

use crate::keys::Division;

macro_rules! fields {
    ($name:ident { $($field:ident),* $(,)? }) => {
        /// One pipe's coefficients. The names and units are those of `PipeOrgan.jl`.
        #[derive(Clone, Copy, Debug, Default, PartialEq)]
        pub struct $name { $(pub $field: f64),* }

        impl $name {
            pub const FIELDS: &[&str] = &[$(stringify!($field)),*];

            fn from_row(row: &[f64]) -> Self {
                let mut values = row.iter().copied();
                Self { $($field: values.next().expect("checked row length")),* }
            }
        }
    };
}

fields!(FluePipe {
    bore,
    loop_pole,
    reflection,
    jet_travel,
    jet_coef,
    edge_coef,
    jet_gain,
    jet_half,
    offset,
    jet_flow,
    drive,
    admittance,
    vortex,
    top_reach,
    top_gain,
    radiation,
    noise,
    foot_coef,
    wind_flow,
    frequency,
    pressure,
    pan,
});
fields!(ReedPipe {
    bore,
    loop_pole,
    reflection,
    cone,
    slit,
    stiffness,
    rest,
    damping,
    inverse_mass,
    contact,
    smoothing,
    radiation,
    foot_coef,
    wind_flow,
    frequency,
    pressure,
    pan,
});

/// kg/m³, at 20 °C.
pub(crate) const AIR_DENSITY: f64 = 1.2;

/// The loop of a pipe of the same losses in Hz at samples `step` times as long: its bore in
/// samples and the pole of its loss filter, whose loss at low frequencies is `1 - q w^2`.
fn loop_at_step(bore: f64, pole: f64, step: f64) -> (f64, f64) {
    let lag = |pole: f64| pole / (1.0 - pole);
    let q = pole / (1.0 - pole).powi(2) / (step * step);
    let new = 2.0 * q / (2.0 * q + 1.0 + (4.0 * q + 1.0).sqrt());
    ((bore + lag(pole)) / step - lag(new), new)
}

/// A one-pole filter's coefficient at samples `step` times as long. A pipe tuned far up can ask
/// for more than 1, a filter faster than the samples: it then passes everything.
fn follow_at_step(coef: f64, step: f64) -> f64 {
    // Without the rounding of `1 - (1 - coef)`, which makes a tiny coefficient zero.
    -(step * (-coef.min(1.0)).ln_1p()).exp_m1()
}

impl FluePipe {
    /// The loop's delay that does not follow the rate, in samples, from the same pipe tuned at
    /// two rates: `length = seconds * rate + excess`.
    pub fn excess(&self, rate: f64, other: &Self, other_rate: f64) -> f64 {
        let length = |p: &Self| p.bore + p.loop_pole / (1.0 - p.loop_pole);
        (length(self) * other_rate - length(other) * rate) / (other_rate - rate)
    }

    /// The response of the jet's three filters at the fundamental, `w` rad per sample, blown
    /// at `speed`: magnitude and lag in samples.
    fn jet_response(&self, w: f64, speed: f64) -> (f64, f64) {
        let (sin, cos) = w.sin_cos();
        let one_pole = |coef: f64| {
            let (re, im) = (1.0 - (1.0 - coef) * cos, (1.0 - coef) * sin);
            (coef / re.hypot(im), im.atan2(re) / w)
        };
        // As in the engine: a filter faster than the samples passes everything.
        let one_pole = |coef: f64| one_pole(coef.min(1.0));
        let (m, d) = one_pole(self.jet_coef * speed);
        let (n, e) = one_pole(self.edge_coef * speed);
        (m * m * n, 2.0 * d + e)
    }

    /// The same pipe computed at `rate`, from its values at `calibrated` (both in Hz): the
    /// design of `PipeOrgan.jl` at that rate. Delays are shorter or longer in samples; what is a
    /// change per sample (the drive, the radiated sound) is weighted by the rate; the noise
    /// keeps its power per Hz. `excess` is the part of the loop that stays the same in samples
    /// ([`Self::excess`]).
    pub fn at_rate(mut self, calibrated: f64, rate: f64, excess: f64) -> Self {
        if rate == calibrated {
            return self;
        }
        let step = calibrated / rate;
        let speed = (2.0 * self.pressure / AIR_DENSITY).sqrt();
        let w = std::f64::consts::TAU * self.frequency / calibrated;
        let (old, old_lag) = self.jet_response(w, speed);
        self.jet_coef = follow_at_step(self.jet_coef * speed, step) / speed;
        self.edge_coef = follow_at_step(self.edge_coef * speed, step) / speed;
        let (new, new_lag) = self.jet_response(w * step, speed);
        // The filters' lag at the fundamental is part of the jet's travel.
        self.jet_travel = ((self.jet_travel / speed + old_lag) / step - new_lag).max(1.0) * speed;
        self.jet_gain *= old / new * step * (w / 2.0).sin() / (w * step / 2.0).sin();
        (self.bore, self.loop_pole) = loop_at_step(self.bore, self.loop_pole, step);
        self.bore += excess * (1.0 - 1.0 / step);
        self.drive /= step;
        self.radiation /= step;
        self.noise /= step.sqrt();
        self.foot_coef = follow_at_step(self.foot_coef, step);
        self.top_reach = (0.75 * self.bore).max(1.0);
        self
    }

    /// The pipe tuned to `ratio` times its frequency: the body shortens, and the jet's travel
    /// and filters keep their share of the period (as a pipe of that pitch would be voiced).
    pub fn tuned(mut self, ratio: f64) -> Self {
        let lag = self.loop_pole / (1.0 - self.loop_pole);
        self.bore = (self.bore + lag) / ratio - lag;
        self.frequency *= ratio;
        self.jet_travel /= ratio;
        self.jet_coef *= ratio;
        self.edge_coef *= ratio;
        self.top_reach = (0.75 * self.bore).max(1.0);
        self
    }
}

impl ReedPipe {
    /// As [`FluePipe::at_rate`]. The tongue moves further in a longer sample.
    pub fn at_rate(mut self, calibrated: f64, rate: f64) -> Self {
        if rate == calibrated {
            return self;
        }
        let step = calibrated / rate;
        (self.bore, self.loop_pole) = loop_at_step(self.bore, self.loop_pole, step);
        self.stiffness *= step * step;
        self.inverse_mass *= step * step;
        self.damping *= step;
        self.cone *= step;
        self.radiation /= step;
        self.foot_coef = follow_at_step(self.foot_coef, step);
        self
    }

    /// The pipe tuned to `ratio` times its frequency: resonator and tongue move together.
    pub fn tuned(mut self, ratio: f64) -> Self {
        let lag = self.loop_pole / (1.0 - self.loop_pole);
        self.bore = (self.bore + lag) / ratio - lag;
        self.frequency *= ratio;
        self.stiffness *= ratio * ratio;
        self.inverse_mass *= ratio * ratio;
        self.damping *= ratio;
        self.cone *= ratio; // a cone of the same angles, shorter
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PipeKind {
    Flue,
    Reed,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Rank {
    pub division: String,
    pub stop: String,
    pub voice: String,
    pub kind: PipeKind,
    pub first_key: u8,
    pub pipes: usize,
    /// The rank's first row in the tensor of its kind.
    pub first_pipe: usize,
}

impl Rank {
    pub fn division(&self) -> Option<Division> {
        Division::ALL
            .into_iter()
            .find(|d| d.name().eq_ignore_ascii_case(&self.division))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub format_version: u32,
    pub name: String,
    pub model_version: String,
    pub license: String,
    pub rates_hz: Vec<u32>,
    pub reed_oversampling: usize,
    pub flue_fields: Vec<String>,
    pub reed_fields: Vec<String>,
    pub ranks: Vec<Rank>,
    pub sources: Vec<Source>,
    pub tensors: BTreeMap<String, TensorEntry>,
}

#[derive(Clone, Debug)]
pub struct OrganModel {
    pub manifest: Manifest,
    flue: Vec<Vec<FluePipe>>,
    reed: Vec<Vec<ReedPipe>>,
}

fn invalid<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::Invalid(message.into()))
}

fn pipes<P>(
    file: &TensorFile<'_>,
    name: &str,
    rates: usize,
    fields: usize,
    from_row: fn(&[f64]) -> P,
) -> Result<Vec<Vec<P>>> {
    let tensor: Array<f64> = file.take(name, &[Some(rates), None, Some(fields)])?;
    // The engine computes in f32.
    if tensor.data().iter().any(|&x| !(x as f32).is_finite()) {
        return invalid(format!(
            "tensor `{name}` holds a value that is not finite in single precision"
        ));
    }
    Ok((0..rates)
        .map(|r| {
            (0..tensor.shape()[1])
                .map(|p| from_row(tensor.row(&[r, p])))
                .collect()
        })
        .collect())
}

impl OrganModel {
    pub fn from_bytes(manifest: &str, tensors: &[u8]) -> Result<Self> {
        let manifest: Manifest = decode_manifest(manifest)?;
        if manifest.format != "pipe-organ" || manifest.format_version != 1 {
            return invalid(format!(
                "expected pipe-organ format 1, found {} {}",
                manifest.format, manifest.format_version
            ));
        }
        if manifest.flue_fields != FluePipe::FIELDS || manifest.reed_fields != ReedPipe::FIELDS {
            return invalid("the pipe fields are not those of format 1");
        }
        if manifest.rates_hz != [44_100, 48_000] || manifest.reed_oversampling != 2 {
            return invalid("the rates are not those of format 1");
        }
        check_sources(&manifest.license, &manifest.sources)?;
        let file = TensorFile::parse(instruments_model_format::MODEL_FILE, tensors)?;
        file.check_header(&manifest.tensors)?;
        let rates = manifest.rates_hz.len();
        let model = Self {
            flue: pipes(
                &file,
                "flue",
                rates,
                FluePipe::FIELDS.len(),
                FluePipe::from_row,
            )?,
            reed: pipes(
                &file,
                "reed",
                rates,
                ReedPipe::FIELDS.len(),
                ReedPipe::from_row,
            )?,
            manifest,
        };
        model.check()?;
        Ok(model)
    }

    fn check(&self) -> Result<()> {
        if !is_label(&self.manifest.name) || !is_label(&self.manifest.model_version) {
            return invalid("the model's name or version is empty or too long");
        }
        // The engine numbers its pipes in 16 bits.
        let pipes = self
            .manifest
            .ranks
            .iter()
            .try_fold(0usize, |sum, rank| sum.checked_add(rank.pipes));
        if pipes.is_none_or(|pipes| pipes > usize::from(u16::MAX)) {
            return invalid("too many pipes");
        }
        for rank in &self.manifest.ranks {
            let rows = match rank.kind {
                PipeKind::Flue => self.flue[0].len(),
                PipeKind::Reed => self.reed[0].len(),
            };
            let end = rank.first_pipe.checked_add(rank.pipes);
            if rank.division().map(Division::keys) != Some(rank.pipes)
                || rank.first_key != crate::keys::FIRST_MIDI
                || end.is_none_or(|end| end > rows)
            {
                return invalid(format!("rank `{}` does not fit its keyboard", rank.stop));
            }
        }
        // Neither the value nor its reciprocal may leave the range of f32.
        let divides = |x: f64| x > 0.0 && (x as f32).is_normal() && (1.0 / x as f32).is_normal();
        let none_negative = |values: &[f64]| values.iter().all(|&x| x >= 0.0);
        let sound = |bore: f64, pole: f64, reflection: f64, frequency: f64, pressure: f64| {
            bore > 4.0
                && (0.0..1.0).contains(&pole)
                && pole as f32 != 1.0
                && reflection.abs() < 1.0
                && frequency > 0.0
                && pressure > 0.0
        };
        let flue = self.flue.iter().flatten().all(|p| {
            sound(p.bore, p.loop_pole, p.reflection, p.frequency, p.pressure)
                && divides(p.admittance)
                && divides(p.jet_half)
                && (0.0..=1.0).contains(&p.foot_coef)
                && divides(p.jet_coef)
                && divides(p.edge_coef)
                && none_negative(&[p.vortex, p.jet_travel, p.wind_flow])
        });
        let reed = self.reed.iter().flatten().all(|p| {
            sound(p.bore, p.loop_pole, p.reflection, p.frequency, p.pressure)
                && p.cone >= 0.0
                && p.stiffness > 0.0
                && (0.0..=1.0).contains(&p.foot_coef)
                && none_negative(&[p.damping, p.slit, p.inverse_mass, p.contact, p.wind_flow])
        });
        if !flue || !reed {
            return invalid("a pipe's coefficients are out of range");
        }
        Ok(())
    }

    /// The calibrated rate (index and Hz) nearest to `hz`.
    pub fn nearest_rate(&self, hz: f64) -> (usize, f64) {
        self.manifest
            .rates_hz
            .iter()
            .map(|&rate| f64::from(rate))
            .enumerate()
            .min_by(|a, b| (a.1 / hz).ln().abs().total_cmp(&(b.1 / hz).ln().abs()))
            .expect("format 1 has two rates")
    }

    /// A calibrated rate in Hz.
    pub fn rate(&self, index: usize) -> f64 {
        f64::from(self.manifest.rates_hz[index])
    }

    pub fn flue(&self, rate: usize) -> &[FluePipe] {
        &self.flue[rate]
    }

    pub fn reed(&self, rate: usize) -> &[ReedPipe] {
        &self.reed[rate]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn altered(change: impl FnOnce(&mut OrganModel)) -> Result<()> {
        let mut model = (**crate::model::model().unwrap()).clone();
        change(&mut model);
        model.check()
    }

    #[test]
    fn values_that_would_break_the_engine_are_refused() {
        altered(|_| ()).unwrap();
        altered(|m| m.manifest.name = "é".repeat(512)).unwrap();
        type Change = fn(&mut OrganModel);
        let changes: [(&str, Change); 13] = [
            ("admittance", |m| m.flue[1][0].admittance = 1e-100),
            ("half", |m| m.flue[0][3].jet_half = 1e-300),
            ("flue foot", |m| m.flue[0][0].foot_coef = -0.5),
            ("jet", |m| m.flue[0][0].jet_coef = -0.1),
            ("edge", |m| m.flue[0][0].edge_coef = -0.1),
            ("no jet", |m| m.flue[0][0].jet_coef = 0.0),
            ("no edge", |m| m.flue[0][0].edge_coef = 0.0),
            ("pole", |m| m.flue[0][0].loop_pole = 1.0 - 1e-12),
            ("reed foot", |m| m.reed[0][0].foot_coef = 1.5),
            ("slit", |m| m.reed[0][0].slit = -1.0),
            ("name", |m| m.manifest.name = "é".repeat(513)),
            ("version", |m| m.manifest.model_version = " ".into()),
            ("ranks", |m| {
                let rank = m.manifest.ranks[0].clone();
                m.manifest.ranks.extend(vec![rank; 3_000]);
            }),
        ];
        for (name, change) in changes {
            assert!(altered(change).is_err(), "{name}");
        }
    }

    #[test]
    fn a_tiny_coefficient_survives_another_rate() {
        assert_eq!(follow_at_step(0.0, 1.5), 0.0);
        assert_eq!(follow_at_step(1.0, 1.5), 1.0);
        assert!((follow_at_step(1e-30, 1.5) / 1.5e-30 - 1.0).abs() < 1e-12);
        assert!((follow_at_step(0.19, 0.5) - 0.1).abs() < 1e-15);
    }

    #[test]
    fn a_pipe_tuned_far_up_keeps_a_sound_jet_at_another_rate() {
        let model = crate::model::model().unwrap();
        for (p, other) in model.flue(0).iter().zip(model.flue(1)) {
            let excess = p.excess(model.rate(0), other, model.rate(1));
            for rate in [32_000.0, 64_000.0] {
                let speed = (2.0 * p.pressure / AIR_DENSITY).sqrt();
                let tuned = p.tuned((5.0f64 / 12.0).exp2());
                let q = tuned.at_rate(model.rate(0), rate, excess);
                assert!(q.jet_coef * speed <= 1.0 + 1e-9 && q.edge_coef * speed <= 1.0 + 1e-9);
                let w = std::f64::consts::TAU * tuned.frequency / model.rate(0);
                let (size, lag) = tuned.jet_response(w, speed);
                assert!((0.0..=1.0).contains(&size) && lag >= 0.0, "{size} {lag}");
                assert!(q.jet_gain.is_finite() && q.jet_gain > 0.0);
            }
        }
    }
}
