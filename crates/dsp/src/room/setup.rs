use std::{
    f64::consts::PI,
    str::{FromStr, SplitWhitespace},
};

use crate::mic::{Capsule, ImageSource, MIN_DISTANCE, MicScene};

use super::{
    CROSSOVERS, LateParams, LateResponse, OctaveImage, OctaveReflections, RoomError, RoomTail,
};

const TAIL_WINDOW_SECONDS: f64 = 0.01;

/// A room exported by the Julia `t076_room.jl rust-setup` command.
#[derive(Debug)]
pub struct RoomSetup {
    /// Sample rate in Hz.
    pub rate: f64,
    /// Source, neutral microphone pair, broadband images and optional distance gauge in metres.
    pub scene: MicScene,
    /// Octave-dependent images, when the setup uses octave walls.
    pub octave_images: Option<Vec<OctaveImage>>,
    /// Raw late-response parameters, including the noise seed.
    pub late: LateParams,
}

impl RoomSetup {
    /// Combine the octave reflections and diffuse tail at the requested rate.
    /// The kernel retains the microphone's time reference and excludes the direct path.
    pub fn octave_wet_kernel(&self, rate: f64) -> Result<Vec<[f64; 2]>, RoomError> {
        self.octave_wet_kernel_with_tail(rate, RoomTail::Full)
    }

    /// Build the octave wet kernel with complete early reflections and the selected late tail.
    pub fn octave_wet_kernel_with_tail(
        &self,
        rate: f64,
        tail: RoomTail,
    ) -> Result<Vec<[f64; 2]>, RoomError> {
        if tail == RoomTail::Ssm {
            return Err(RoomError::InvalidParameter);
        }
        let images = self
            .octave_images
            .as_deref()
            .ok_or(RoomError::InvalidSetup("expected octave walls"))?;
        let r0 = self
            .scene
            .r0
            .ok_or(RoomError::InvalidSetup("reference distance"))?;
        let early = OctaveReflections::compute(&self.scene, images, rate)?;
        let mut late = LateResponse::compute_at_distance(&self.late, rate, r0)?;
        if let Some(db) = tail.cut_db() {
            truncate_late(&mut late.samples, rate, db);
        }
        let mut kernel = super::zero_buffer(early.samples().len().max(late.len()))?;
        kernel[..early.samples().len()].copy_from_slice(early.samples());
        for (frame, &[l, r]) in kernel.iter_mut().zip(late.samples()) {
            frame[0] += l;
            frame[1] += r;
        }
        Ok(kernel)
    }

    /// Parse a whitespace-separated T-076 setup.
    ///
    /// The header is the sample rate, noise seed, number of raw parameters (17 or 18), and
    /// the raw parameters in [`LateParams`] order. It is followed by the source and two capsule
    /// positions (three coordinates each), then `octave` or `broadband`, an image count, and
    /// the images (three coordinates and eight or one reflection coefficients, respectively).
    /// A final optional reference distance sets [`MicScene::r0`]: the `t076_room.jl rust-setup`
    /// command appends it; the extension golden file's setups omit it (`r0` is then `None`).
    ///
    /// Missing, malformed, out-of-range and extra tokens return [`RoomError::InvalidSetup`].
    /// Raw late parameters allow negative infinity to select their bounds.
    pub fn parse(text: &str) -> Result<Self, RoomError> {
        let mut tokens = text.split_whitespace();
        let rate = finite(&mut tokens, "sample rate")?;
        if rate <= 2.0 * CROSSOVERS[6] {
            return Err(RoomError::InvalidSetup("sample rate"));
        }
        let seed = read(&mut tokens, "noise seed")?;
        let raw_len: usize = read(&mut tokens, "raw parameter count")?;
        if !matches!(raw_len, 17 | 18) {
            return Err(RoomError::InvalidSetup("raw parameter count"));
        }
        let mut raw = || {
            let value: f64 = read(&mut tokens, "raw late parameter")?;
            if value.is_finite() || value == f64::NEG_INFINITY {
                Ok(value)
            } else {
                Err(RoomError::InvalidSetup("raw late parameter"))
            }
        };
        let late = LateParams {
            seed,
            u_w: raw()?,
            u_0: raw()?,
            u_decay: array(&mut raw)?,
            v_level: array(&mut raw)?,
            u_f: (raw_len == 18).then(raw).transpose()?,
        };
        let source = coordinates(&mut tokens)?;
        let positions: [[f64; 3]; 2] = array(|| coordinates(&mut tokens))?;
        let capsules = positions.map(|position| Capsule {
            position,
            azimuth: 0.0,
            elevation: 0.0,
            directivity: 50.0,
            colour: [[0.0; 3]; 4],
        });
        let kind = tokens.next();
        let count: usize = read(&mut tokens, "image count")?;
        let mut scene = MicScene {
            source,
            capsules,
            r0: None,
            images: Vec::new(),
        };
        let octave_images = match kind {
            Some("octave") => Some(
                (0..count)
                    .map(|_| {
                        Ok(OctaveImage {
                            position: coordinates(&mut tokens)?,
                            reflection: array(|| finite(&mut tokens, "reflection coefficient"))?,
                        })
                    })
                    .collect::<Result<_, RoomError>>()?,
            ),
            Some("broadband") => {
                scene.images = (0..count)
                    .map(|_| {
                        Ok(ImageSource {
                            position: coordinates(&mut tokens)?,
                            reflection: finite(&mut tokens, "reflection coefficient")?,
                        })
                    })
                    .collect::<Result<_, RoomError>>()?;
                None
            }
            _ => return Err(RoomError::InvalidSetup("image mode")),
        };
        if let Some(distance) = tokens.next() {
            let r0: f64 = distance
                .parse()
                .map_err(|_| RoomError::InvalidSetup("reference distance"))?;
            if !r0.is_finite() || r0 < MIN_DISTANCE {
                return Err(RoomError::InvalidSetup("reference distance"));
            }
            scene.r0 = Some(r0);
        }
        if tokens.next().is_some() {
            return Err(RoomError::InvalidSetup("trailing data"));
        }
        Ok(Self {
            rate,
            scene,
            octave_images,
            late,
        })
    }
}

/// Truncate using a trailing 10 ms average of stereo energy. At the start of
/// the buffer, average only the samples available so far.
pub(crate) fn truncate_late(samples: &mut Vec<[f64; 2]>, rate: f64, db: f64) {
    let window = (rate * TAIL_WINDOW_SECONDS).round().max(1.) as usize;
    let energy = |[l, r]: [f64; 2]| (l * l + r * r) * 0.5;
    let envelope = || {
        samples
            .iter()
            .copied()
            .enumerate()
            .scan(0., |sum, (i, frame)| {
                if i >= window {
                    *sum -= energy(samples[i - window]);
                }
                *sum += energy(frame);
                Some(*sum / (i + 1).min(window) as f64)
            })
    };
    let peak = envelope().fold(0., f64::max);
    if peak == 0. {
        return;
    }
    let threshold = peak * 10_f64.powf(-db / 10.);
    let cut = envelope()
        .enumerate()
        .filter_map(|(i, value)| (value >= threshold).then_some(i + 1))
        .last()
        .unwrap_or(0);
    samples.truncate(cut);
    let fade = &mut samples[cut.saturating_sub(window)..];
    if let Some((last, rest)) = fade.split_last_mut() {
        let steps = rest.len() as f64;
        for (i, [l, r]) in rest.iter_mut().enumerate().skip(1) {
            let gain = 0.5 * (1. + (PI * i as f64 / steps).cos());
            *l *= gain;
            *r *= gain;
        }
        *last = [0.; 2];
    }
}

fn read<T: FromStr>(tokens: &mut SplitWhitespace<'_>, field: &'static str) -> Result<T, RoomError> {
    tokens
        .next()
        .and_then(|token| token.parse().ok())
        .ok_or(RoomError::InvalidSetup(field))
}

fn finite(tokens: &mut SplitWhitespace<'_>, field: &'static str) -> Result<f64, RoomError> {
    let value: f64 = read(tokens, field)?;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(RoomError::InvalidSetup(field))
    }
}

fn array<T: Default, const N: usize>(
    mut read_item: impl FnMut() -> Result<T, RoomError>,
) -> Result<[T; N], RoomError> {
    let mut values = std::array::from_fn(|_| T::default());
    for value in &mut values {
        *value = read_item()?;
    }
    Ok(values)
}

fn coordinates(tokens: &mut SplitWhitespace<'_>) -> Result<[f64; 3], RoomError> {
    array(|| finite(tokens, "position"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room::SELECTED_SETUP;

    #[test]
    fn room_tail_names_and_levels() {
        for (tail, name, db) in [
            (RoomTail::Full, "full", None),
            (RoomTail::Cut60, "60db", Some(60.)),
            (RoomTail::Cut40, "40db", Some(40.)),
        ] {
            assert_eq!(tail.as_str(), name);
            assert_eq!(name.parse::<RoomTail>(), Ok(tail));
            assert_eq!(tail.cut_db(), db);
        }
        assert!("50db".parse::<RoomTail>().is_err());
    }

    #[test]
    fn selected_kernel_preserves_early_reflections_and_uncut_samples() {
        let setup = RoomSetup::parse(SELECTED_SETUP).unwrap();
        let bits = |frame: [f64; 2]| frame.map(f64::to_bits);
        for rate in [44_100., 48_000.] {
            let early = OctaveReflections::compute(
                &setup.scene,
                setup.octave_images.as_ref().unwrap(),
                rate,
            )
            .unwrap();
            let late =
                LateResponse::compute_at_distance(&setup.late, rate, setup.scene.r0.unwrap())
                    .unwrap();
            let mut reference = vec![[0.; 2]; early.samples().len().max(late.len())];
            reference[..early.samples().len()].copy_from_slice(early.samples());
            for (frame, &[l, r]) in reference.iter_mut().zip(late.samples()) {
                frame[0] += l;
                frame[1] += r;
            }
            let full = setup.octave_wet_kernel(rate).unwrap();
            let explicit_full = setup
                .octave_wet_kernel_with_tail(rate, RoomTail::Full)
                .unwrap();
            assert!(
                full.iter()
                    .copied()
                    .map(bits)
                    .eq(reference.into_iter().map(bits))
            );
            assert!(
                full.iter()
                    .copied()
                    .map(bits)
                    .eq(explicit_full.into_iter().map(bits))
            );

            let mut longer = full.len();
            for tail in [RoomTail::Cut60, RoomTail::Cut40] {
                let cut = setup.octave_wet_kernel_with_tail(rate, tail).unwrap();
                assert!(cut.len() < longer);
                longer = cut.len();
                let fade_start = cut.len() - (rate * 0.01).round() as usize;
                assert!(fade_start >= early.samples().len());
                assert!(
                    cut[..fade_start]
                        .iter()
                        .copied()
                        .map(bits)
                        .eq(full[..fade_start].iter().copied().map(bits))
                );
                assert_eq!(cut.last(), Some(&[0.; 2]));
            }
        }
    }

    #[test]
    fn exponential_late_tail_cut_and_fade() {
        let rate = 48_000.;
        let window = 480;
        let amplitude = |i: usize| 10_f64.powf(-3. * i as f64 / rate);
        let original: Vec<_> = (0..96_000).map(|i| [amplitude(i); 2]).collect();

        for db in [60., 40.] {
            let mut cut = original.clone();
            truncate_late(&mut cut, rate, db);
            let analytic_index = (db * rate / 60.) as usize;
            assert!(cut.len().abs_diff(analytic_index) <= window);
            let fade_start = cut.len() - window;
            assert_eq!(cut[..=fade_start], original[..=fade_start]);
            let (mut previous, mut last) = (1., 1.);
            for (faded, unfaded) in cut[fade_start..].iter().zip(&original[fade_start..]) {
                last = faded[0] / unfaded[0];
                assert!((0. ..=previous).contains(&last));
                previous = last;
            }
            assert_eq!(last, 0.);
        }
    }

    #[test]
    fn empty_and_silent_late_tails() {
        let mut empty = Vec::new();
        truncate_late(&mut empty, 48_000., 40.);
        assert!(empty.is_empty());
        let mut silent = vec![[0.; 2]; 1_000];
        truncate_late(&mut silent, 48_000., 60.);
        assert!(silent.iter().all(|frame| *frame == [0.; 2]));
    }
}
