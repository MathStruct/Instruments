//! Stereo microphone stage for a dry mono source. Compute coefficients off the audio thread.

use std::{error::Error, f64::consts::PI, fmt};

const TAPS: usize = 48;
const SPEED: f64 = 343.0;
pub(crate) const MIN_DISTANCE: f64 = 0.05;
/// Fixed fractional-delay latency in samples, in addition to the geometric delay.
pub const LATENCY: usize = TAPS / 2;

/// A microphone capsule. Azimuth is measured from +y toward +x, and elevation points toward +z.
#[derive(Clone, Copy, Debug)]
pub struct Capsule {
    pub position: [f64; 3],
    pub azimuth: f64,
    pub elevation: f64,
    pub directivity: f64,
    /// Raw [frequency, gain, Q] for the low shelf, two peaks, and high shelf.
    pub colour: [[f64; 3]; 4],
}

/// A reflected path with a broadband reflection logit.
#[derive(Clone, Copy, Debug)]
pub struct ImageSource {
    pub position: [f64; 3],
    pub reflection: f64,
}

/// All positions and distances are in metres, all angles in radians.
#[derive(Clone, Debug)]
pub struct MicScene {
    pub source: [f64; 3],
    pub capsules: [Capsule; 2],
    pub images: Vec<ImageSource>,
    /// Defaults to the shortest clamped direct path. For streaming it must be
    /// no greater than the length of any clamped path.
    pub r0: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MicError {
    InvalidParameter,
    NonCausalPath,
    RateMismatch,
    DelayOutOfRange,
    Capacity,
}

impl fmt::Display for MicError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidParameter => "invalid microphone parameter",
            Self::NonCausalPath => "a microphone path is shorter than the reference distance",
            Self::RateMismatch => "microphone coefficients use a different sample rate",
            Self::DelayOutOfRange => "a microphone path exceeds the prepared maximum delay",
            Self::Capacity => "microphone delay storage cannot be allocated",
        })
    }
}

impl Error for MicError {}

#[derive(Clone, Copy, Debug)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
}

impl Biquad {
    const IDENTITY: Self = Self {
        b: [1.0, 0.0, 0.0],
        a: [0.0; 2],
    };

    fn compute(kind: usize, [u, w, q]: [f64; 3], rate: f64) -> Self {
        let f = 50.0 * (0.44 * rate / 50.0).powf(sigmoid(u));
        let a = 10.0_f64.powf(0.3 * w.tanh()); // RBJ A = 10^(dB/40), dB = 12 tanh(w)
        let quality = 0.3 + 3.7 * sigmoid(q);
        let (sine, cosine) = (2.0 * PI * f / rate).sin_cos();
        let alpha = sine / (2.0 * quality);
        let plus = a + 1.0;
        let minus = a - 1.0;
        let t = 2.0 * a.sqrt() * alpha;
        let (b, [a0, a1, a2]) = match kind {
            0 => (
                [
                    a * (plus - minus * cosine + t),
                    2.0 * a * (minus - plus * cosine),
                    a * (plus - minus * cosine - t),
                ],
                [
                    plus + minus * cosine + t,
                    -2.0 * (minus + plus * cosine),
                    plus + minus * cosine - t,
                ],
            ),
            3 => (
                [
                    a * (plus + minus * cosine + t),
                    -2.0 * a * (minus + plus * cosine),
                    a * (plus + minus * cosine - t),
                ],
                [
                    plus - minus * cosine + t,
                    2.0 * (minus - plus * cosine),
                    plus - minus * cosine - t,
                ],
            ),
            _ => (
                [1.0 + alpha * a, -2.0 * cosine, 1.0 - alpha * a],
                [1.0 + alpha / a, -2.0 * cosine, 1.0 - alpha / a],
            ),
        };
        Self {
            b: b.map(|value| value / a0),
            a: [a1 / a0, a2 / a0],
        }
    }

    fn power(self, sine: f64, cosine: f64) -> f64 {
        let polynomial_power =
            |[b0, b1, b2]: [f64; 3]| (b1 + (b0 + b2) * cosine).powi(2) + ((b0 - b2) * sine).powi(2);
        polynomial_power(self.b) / polynomial_power([1.0, self.a[0], self.a[1]])
    }

    #[inline]
    fn step(self, state: &mut [f64; 2], x: f64) -> f64 {
        let y = self.b[0] * x + state[0];
        *state = [
            self.b[1] * x - self.a[0] * y + state[1],
            self.b[2] * x - self.a[1] * y,
        ];
        y
    }
}

fn sigmoid(x: f64) -> f64 {
    if x >= 0.0 {
        1.0 / (1.0 + (-x).exp())
    } else {
        let e = x.exp();
        e / (1.0 + e)
    }
}

fn relative(position: [f64; 3], origin: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| position[i] - origin[i])
}

fn distance([x, y, z]: [f64; 3]) -> f64 {
    (x * x + y * y + z * z).sqrt()
}

fn windowed_sinc(x: f64) -> f64 {
    if x.abs() >= LATENCY as f64 {
        return 0.0;
    }
    let nearest = x.round();
    let sinc = if x.abs() < 1e-4 {
        let z = (PI * x).powi(2);
        1.0 - z / 6.0 + z * z / 120.0
    } else {
        let sign = if nearest as i32 % 2 == 0 { 1.0 } else { -1.0 };
        sign * (PI * (x - nearest)).sin() / (PI * x)
    };
    sinc * (PI * (LATENCY as f64 - x.abs()) / TAPS as f64)
        .sin()
        .powi(2)
}

#[derive(Clone, Copy, Debug)]
struct Tap {
    lag: usize,
    gain: f64,
}

#[derive(Clone, Debug)]
struct ChannelCoeffs {
    taps: Vec<Tap>,
    filters: [Biquad; 4],
    normalisation: f64,
}

impl ChannelCoeffs {
    fn compute(
        scene: &MicScene,
        capsule: Capsule,
        r0: f64,
        rate: f64,
        max_delay: &mut f64,
        direct: bool,
    ) -> Result<Self, MicError> {
        if capsule
            .position
            .into_iter()
            .chain([capsule.azimuth, capsule.elevation, capsule.directivity])
            .chain(capsule.colour.into_iter().flatten())
            .any(|value| !value.is_finite())
        {
            return Err(MicError::InvalidParameter);
        }

        let (sin_az, cos_az) = capsule.azimuth.sin_cos();
        let (sin_el, cos_el) = capsule.elevation.sin_cos();
        let axis = [sin_az * cos_el, cos_az * cos_el, sin_el];
        let alpha = sigmoid(capsule.directivity);
        let paths = direct.then_some((scene.source, 1.0)).into_iter().chain(
            scene
                .images
                .iter()
                .map(|image| (image.position, sigmoid(image.reflection))),
        );
        let mut taps = Vec::new();
        for (position, reflection) in paths {
            let [x, y, z] = relative(position, capsule.position);
            let r = distance([x, y, z]);
            let clamped = r.max(MIN_DISTANCE);
            let delay = (clamped - r0) / SPEED * rate;
            let cosine = if r == 0.0 {
                0.0
            } else {
                (axis[0] * x + axis[1] * y + axis[2] * z) / r
            };
            let gain = reflection * (alpha + (1.0 - alpha) * cosine) * (r0 / clamped);
            if !delay.is_finite() || !gain.is_finite() || delay >= (usize::MAX / 2) as f64 {
                return Err(MicError::InvalidParameter);
            }
            if delay < 0.0 {
                return Err(MicError::NonCausalPath);
            }
            *max_delay = max_delay.max(delay);
            let base = delay.floor();
            let fraction = delay - base;
            for k in 1..=TAPS {
                let weight = gain * windowed_sinc(k as f64 - LATENCY as f64 - fraction);
                if weight != 0.0 {
                    taps.push(Tap {
                        lag: base as usize + k,
                        gain: weight,
                    });
                }
            }
        }

        // A sparse FIR lets prepare bound storage by maximum delay, independently of
        // how many image paths contribute to the same sample.
        taps.sort_by_key(|tap| tap.lag);
        let mut unique = 0;
        for i in 0..taps.len() {
            let tap = taps[i];
            if unique != 0 && taps[unique - 1].lag == tap.lag {
                taps[unique - 1].gain += tap.gain;
            } else {
                taps[unique] = tap;
                unique += 1;
            }
        }
        taps.truncate(unique);

        let filters = std::array::from_fn(|i| Biquad::compute(i, capsule.colour[i], rate));
        let (sine, cosine) = (2.0 * PI * 1000.0 / rate).sin_cos();
        let power: f64 = filters
            .iter()
            .map(|filter| filter.power(sine, cosine))
            .product();
        let normalisation = 1.0 / power.sqrt();
        if !normalisation.is_finite() || normalisation <= 0.0 {
            return Err(MicError::InvalidParameter);
        }
        Ok(Self {
            taps,
            filters,
            normalisation,
        })
    }
}

/// Prepared control-thread coefficients.
#[derive(Clone, Debug)]
pub struct MicCoeffs {
    rate: f64,
    max_delay: f64,
    channels: [ChannelCoeffs; 2],
}

impl MicCoeffs {
    pub fn compute(scene: &MicScene, rate: f64) -> Result<Self, MicError> {
        Self::compute_paths(scene, rate, true)
    }

    pub(crate) fn compute_paths(
        scene: &MicScene,
        rate: f64,
        direct: bool,
    ) -> Result<Self, MicError> {
        if !rate.is_finite()
            || rate <= 2000.0
            || scene.source.iter().any(|value| !value.is_finite())
            || scene.images.iter().any(|image| {
                !image.reflection.is_finite()
                    || image.position.iter().any(|value| !value.is_finite())
            })
        {
            return Err(MicError::InvalidParameter);
        }
        let r0 = scene.r0.unwrap_or_else(|| {
            let [left, right] = scene
                .capsules
                .map(|c| distance(relative(scene.source, c.position)));
            left.min(right).max(MIN_DISTANCE)
        });
        if !r0.is_finite() || r0 <= 0.0 {
            return Err(MicError::InvalidParameter);
        }
        let mut max_delay = 0.0;
        let [left, right] = scene.capsules;
        let channels = [
            ChannelCoeffs::compute(scene, left, r0, rate, &mut max_delay, direct)?,
            ChannelCoeffs::compute(scene, right, r0, rate, &mut max_delay, direct)?,
        ];
        Ok(Self {
            rate,
            max_delay,
            channels,
        })
    }

    pub(crate) fn geometry_samples(&self) -> usize {
        self.max_delay.floor() as usize + TAPS + 1
    }

    /// Offline f64 impulse response of the selected paths and capsule filters.
    pub(crate) fn write_impulse(&self, output: &mut [f64], c: usize) {
        let channel = &self.channels[c];
        output.fill(0.0);
        for tap in &channel.taps {
            output[tap.lag] += tap.gain;
        }
        for filter in &channel.filters {
            let mut state = [0.0; 2];
            for x in &mut *output {
                *x = filter.step(&mut state, *x);
            }
        }
        for x in output {
            *x *= channel.normalisation;
        }
    }

    /// Last FIR lag, plus a conservative f32 settling window for capsule colour.
    pub(crate) fn settling_samples(&self) -> usize {
        self.channels
            .iter()
            .map(|channel| {
                let last_lag = channel.taps.last().map_or(0, |tap| tap.lag);
                let mut radius = 0.0_f64;
                for filter in &channel.filters {
                    let [a1, a2] = filter.a;
                    if filter.b == [1.0, a1, a2] {
                        continue;
                    }
                    let discriminant = a1 * a1 - 4.0 * a2;
                    let pole = if discriminant < 0.0 {
                        a2.sqrt()
                    } else {
                        0.5 * (a1.abs() + discriminant.sqrt())
                    };
                    radius = radius.max(pole);
                }
                // 300 e-folds cover the f32 dynamic range plus a margin for the cascade.
                let settle = if radius == 0.0 {
                    0
                } else {
                    (-300.0 / radius.ln()).ceil() as usize
                };
                last_lag.saturating_add(settle)
            })
            .max()
            .unwrap_or(0)
    }
}

struct ChannelState {
    taps: Vec<Tap>,
    filters: [Biquad; 4],
    states: [[f64; 2]; 4],
    normalisation: f64,
}

impl ChannelState {
    #[inline]
    fn step(&mut self, ring: &[f64], write: usize, mask: usize) -> f32 {
        let mut value = 0.0;
        for tap in &self.taps {
            value += tap.gain * ring[write.wrapping_sub(tap.lag) & mask];
        }
        for (filter, state) in self.filters.iter().zip(&mut self.states) {
            value = filter.step(state, value);
        }
        (value * self.normalisation) as f32
    }
}

/// Causal streaming stage, initially silent until coefficients are set.
pub struct MicStage {
    rate: f64,
    max_block: usize,
    max_delay: f64,
    ring: Vec<f64>,
    write: usize,
    channels: [ChannelState; 2],
}

impl MicStage {
    /// Reserve storage for blocks up to `max_block` and geometric delays up to
    /// `max_delay_s`, plus the fractional delay filter's history.
    pub fn prepare(rate: f64, max_block: usize, max_delay_s: f64) -> Result<Self, MicError> {
        let max_delay = max_delay_s * rate;
        if !rate.is_finite()
            || rate <= 2000.0
            || max_block == 0
            || !max_delay.is_finite()
            || max_delay_s < 0.0
        {
            return Err(MicError::InvalidParameter);
        }
        let required = (max_delay.floor() as usize)
            .checked_add(TAPS + 1)
            .ok_or(MicError::Capacity)?;
        let ring_len = required
            .checked_next_power_of_two()
            .ok_or(MicError::Capacity)?;
        let mut ring = Vec::new();
        ring.try_reserve_exact(ring_len)
            .map_err(|_| MicError::Capacity)?;
        ring.resize(ring_len, 0.0);
        let channel = || {
            let mut taps = Vec::new();
            taps.try_reserve_exact(required)
                .map_err(|_| MicError::Capacity)?;
            Ok(ChannelState {
                taps,
                filters: [Biquad::IDENTITY; 4],
                states: [[0.0; 2]; 4],
                normalisation: 1.0,
            })
        };
        Ok(Self {
            rate,
            max_block,
            max_delay,
            ring,
            write: 0,
            channels: [channel()?, channel()?],
        })
    }

    /// Copy coefficients for the next block, retaining history and filter state.
    /// A rate mismatch or excessive geometric delay returns an error before any
    /// changes are made. This method does not allocate.
    pub fn set_coeffs(&mut self, coeffs: &MicCoeffs) -> Result<(), MicError> {
        if self.rate != coeffs.rate {
            return Err(MicError::RateMismatch);
        }
        if coeffs.max_delay > self.max_delay {
            return Err(MicError::DelayOutOfRange);
        }
        for (channel, new) in self.channels.iter_mut().zip(&coeffs.channels) {
            channel.taps.clear();
            channel.taps.extend_from_slice(&new.taps);
            channel.filters = new.filters;
            channel.normalisation = new.normalisation;
        }
        Ok(())
    }

    /// Clear signal history and IIR state, retaining the current coefficients.
    pub fn reset(&mut self) {
        self.ring.fill(0.0);
        self.write = 0;
        for channel in &mut self.channels {
            channel.states = [[0.0; 2]; 4];
        }
    }

    /// Overwrite two output buffers of the same length as the input.
    /// Panics for mismatched lengths or a block longer than the prepared maximum.
    pub fn process(&mut self, input: &[f32], left: &mut [f32], right: &mut [f32]) {
        assert_eq!(input.len(), left.len());
        assert_eq!(input.len(), right.len());
        assert!(input.len() <= self.max_block);
        let mask = self.ring.len() - 1;
        let [left_channel, right_channel] = &mut self.channels;
        for ((&sample, l), r) in input.iter().zip(left).zip(right) {
            self.ring[self.write] = f64::from(sample);
            *l = left_channel.step(&self.ring, self.write, mask);
            *r = right_channel.step(&self.ring, self.write, mask);
            self.write = (self.write + 1) & mask;
        }
    }
}
