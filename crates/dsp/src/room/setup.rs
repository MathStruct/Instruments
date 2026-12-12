use std::str::{FromStr, SplitWhitespace};

use crate::mic::{Capsule, ImageSource, MIN_DISTANCE, MicScene};

use super::{CROSSOVERS, LateParams, LateResponse, OctaveImage, OctaveReflections, RoomError};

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
        let images = self
            .octave_images
            .as_deref()
            .ok_or(RoomError::InvalidSetup("expected octave walls"))?;
        let r0 = self
            .scene
            .r0
            .ok_or(RoomError::InvalidSetup("reference distance"))?;
        let early = OctaveReflections::compute(&self.scene, images, rate)?;
        let late = LateResponse::compute_at_distance(&self.late, rate, r0)?;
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
