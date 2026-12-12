//! Stereo room response with an offline-designed, energy-normalised late IR.
//! The streaming convolver is direct form. Long tails are intended for validation.

use crate::mic::{ImageSource, LATENCY, MIN_DISTANCE, MicCoeffs, MicError, MicScene, MicStage};
use std::{error::Error, f64::consts::PI, fmt};

mod setup;

pub use setup::RoomSetup;

const CROSSOVERS: [f64; 7] = [88., 177., 354., 707., 1414., 2828., 5657.];
const FADE_SECONDS: f64 = 0.01;
const MIN_FADE_SECONDS: f64 = 0.002;
const REFLECTION_SETTLING_SECONDS: f64 = 0.25;

#[derive(Clone, Debug)]
pub struct LateParams {
    pub seed: u64,
    /// Raw wet gain at 1 m. Negative infinity selects exact bypass. Every raw value may be
    /// negative infinity (its bound: onset 0, decay 0.05 s, level −12 dB), never NaN or +∞.
    pub u_w: f64,
    pub u_0: f64,
    pub u_decay: [f64; 8],
    /// In ascending band order, omitting 707–1414 Hz (fixed at 0 dB).
    pub v_level: [f64; 7],
    /// Raw fade time above 2 ms. None selects the original 10 ms fade.
    pub u_f: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomError {
    InvalidParameter,
    /// A missing or invalid field in a T-076 setup export.
    InvalidSetup(&'static str),
    RateMismatch,
    LateResponseTooLong,
    Capacity,
    Mic(MicError),
}

impl fmt::Display for RoomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidParameter => f.write_str("invalid room parameter or sample rate"),
            Self::InvalidSetup(field) => write!(f, "invalid room setup: {field}"),
            Self::RateMismatch => f.write_str("late response uses a different sample rate"),
            Self::LateResponseTooLong => {
                f.write_str("convolution response exceeds the prepared capacity")
            }
            Self::Capacity => f.write_str("room response storage cannot be allocated"),
            Self::Mic(error) => error.fmt(f),
        }
    }
}

impl Error for RoomError {}

impl From<MicError> for RoomError {
    fn from(error: MicError) -> Self {
        Self::Mic(error)
    }
}

fn softplus(x: f64) -> f64 {
    x.max(0.0) + (-x.abs()).exp().ln_1p()
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

type Biquad = [f64; 5];

fn crossover(frequency: f64, rate: f64) -> [Biquad; 3] {
    let (sin, cos) = (2.0 * PI * frequency / rate).sin_cos();
    let alpha = sin / 2.0_f64.sqrt();
    let a0 = 1.0 + alpha;
    let a1 = -2.0 * cos / a0;
    let a2 = (1.0 - alpha) / a0;
    let low = (1.0 - cos) / (2.0 * a0);
    let high = (1.0 + cos) / (2.0 * a0);
    [
        [low, 2.0 * low, low, a1, a2],
        [high, -2.0 * high, high, a1, a2],
        [a2, a1, 1.0, a1, a2],
    ]
}

fn filter(samples: &mut [f64], [b0, b1, b2, a1, a2]: Biquad) {
    let (mut s1, mut s2) = (0.0, 0.0);
    for x in samples {
        let y = b0 * *x + s1;
        s1 = b1 * *x - a1 * y + s2;
        s2 = b2 * *x - a2 * y;
        *x = y;
    }
}

fn apply_band(samples: &mut [f64], band: usize, crossovers: &[[Biquad; 3]; 7]) {
    for (k, &[low, high, allpass]) in crossovers.iter().enumerate() {
        use std::cmp::Ordering::*;
        match k.cmp(&band) {
            Less => {
                filter(samples, high);
                filter(samples, high);
            }
            Equal => {
                filter(samples, low);
                filter(samples, low);
            }
            Greater => filter(samples, allpass),
        }
    }
}

fn zero_buffer<T: Default + Clone>(len: usize) -> Result<Vec<T>, RoomError> {
    let mut buffer = Vec::new();
    buffer
        .try_reserve_exact(len)
        .map_err(|_| RoomError::Capacity)?;
    buffer.resize(len, T::default());
    Ok(buffer)
}

/// Control-thread result. Samples are stereo, with the shared wet gain applied.
#[derive(Clone, Debug)]
pub struct LateResponse {
    rate: f64,
    samples: Vec<[f64; 2]>,
    first_live: usize,
}

impl LateResponse {
    /// Compute the response in the 1 m gauge.
    pub fn compute(params: &LateParams, rate: f64) -> Result<Self, RoomError> {
        Self::compute_at_distance(params, rate, 1.0)
    }

    /// Compute the late response at the microphone scene's reference distance
    /// in metres. Its mean stereo energy is `(softplus(u_w) * r0)^2`.
    pub fn compute_at_distance(params: &LateParams, rate: f64, r0: f64) -> Result<Self, RoomError> {
        if !r0.is_finite()
            || r0 < MIN_DISTANCE
            || !rate.is_finite()
            || rate <= 2.0 * CROSSOVERS[6]
            || std::iter::once(&params.u_w)
                .chain([&params.u_0])
                .chain(&params.u_decay)
                .chain(&params.v_level)
                .chain(params.u_f.iter())
                .any(|&x| !(x.is_finite() || x == f64::NEG_INFINITY))
        {
            return Err(RoomError::InvalidParameter);
        }
        let wet = softplus(params.u_w) * r0;
        if wet == 0.0 {
            return Ok(Self {
                rate,
                samples: Vec::new(),
                first_live: 0,
            });
        }
        let onset = softplus(params.u_0);
        let fade_seconds = params
            .u_f
            .map_or(FADE_SECONDS, |u| MIN_FADE_SECONDS + softplus(u));
        let decays = params.u_decay.map(|u| 0.05 + softplus(u));
        let max_decay = decays.into_iter().fold(0.0_f64, f64::max);
        let len = (((onset + fade_seconds + 1.2 * max_decay) * rate).ceil() as usize)
            .checked_add(LATENCY)
            .ok_or(RoomError::Capacity)?;
        let mut samples: Vec<[f64; 2]> = zero_buffer(len)?;
        let mut noise: Vec<f64> = zero_buffer(len)?;
        let mut branch = zero_buffer(len)?;
        let crossovers = CROSSOVERS.map(|frequency| crossover(frequency, rate));

        for channel in 0..2 {
            let mut state = params.seed.wrapping_add(channel as u64);
            for sample in &mut noise {
                let u = (splitmix64(&mut state) >> 11) as f64 * (1.0 / (1_u64 << 53) as f64);
                *sample = 3.0_f64.sqrt() * (2.0 * u - 1.0);
            }
            for (band, decay) in decays.into_iter().enumerate() {
                branch.copy_from_slice(&noise);
                apply_band(&mut branch, band, &crossovers);
                let level = match band {
                    4 => 0.0,
                    0..4 => 12.0 * params.v_level[band].tanh(),
                    _ => 12.0 * params.v_level[band - 1].tanh(),
                };
                let gain = (10.0_f64.ln() * level / 20.0).exp();
                let slope = -3.0 * 10.0_f64.ln() / decay;
                for (i, (out, filtered)) in samples.iter_mut().zip(&branch).enumerate() {
                    let t = (i as f64 - LATENCY as f64) / rate - onset;
                    if t > 0.0 {
                        let fade = if t >= fade_seconds {
                            1.0
                        } else {
                            (PI * t / (2.0 * fade_seconds)).sin().powi(2)
                        };
                        out[channel] += gain * fade * (slope * t).exp() * filtered;
                    }
                }
            }
        }

        let energy: f64 = (0..2)
            .flat_map(|c| samples.iter().map(move |sample| sample[c].powi(2)))
            .sum();
        let scale = wet / (energy / 2.0).sqrt();
        if !scale.is_finite() {
            return Err(RoomError::InvalidParameter);
        }
        for [l, r] in &mut samples {
            *l *= scale;
            *r *= scale;
        }
        let first_live = samples.iter().position(|&s| s != [0.0; 2]).unwrap_or(len);
        Ok(Self {
            rate,
            samples,
            first_live,
        })
    }

    pub fn samples(&self) -> &[[f64; 2]] {
        &self.samples
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}

/// A reflection location with raw pressure reflection logits in octave order.
#[derive(Clone, Copy, Debug)]
pub struct OctaveImage {
    pub position: [f64; 3],
    pub reflection: [f64; 8],
}

/// Offline stereo reflection FIR and its matching direct-only microphone path.
pub struct OctaveReflections {
    rate: f64,
    direct: MicCoeffs,
    samples: Vec<[f64; 2]>,
    first_live: usize,
}

impl OctaveReflections {
    /// Use the scene's capsules, source and distance gauge. Retain 250 ms of
    /// filter settling after the final fractional-delay kernel.
    pub fn compute(scene: &MicScene, images: &[OctaveImage], rate: f64) -> Result<Self, RoomError> {
        if !rate.is_finite() || rate <= 2.0 * CROSSOVERS[6] {
            return Err(RoomError::InvalidParameter);
        }
        let mut scene = MicScene {
            images: Vec::new(),
            ..scene.clone()
        };
        let direct = MicCoeffs::compute(&scene, rate)?;
        if images.is_empty() {
            return Ok(Self {
                rate,
                direct,
                samples: Vec::new(),
                first_live: 0,
            });
        }
        let mut bands = Vec::with_capacity(8);
        for b in 0..8 {
            scene.images.clear();
            scene.images.extend(images.iter().map(|image| ImageSource {
                position: image.position,
                reflection: image.reflection[b],
            }));
            bands.push(MicCoeffs::compute_paths(&scene, rate, false)?);
        }
        let len = bands[0]
            .geometry_samples()
            .checked_add((REFLECTION_SETTLING_SECONDS * rate).ceil() as usize)
            .ok_or(RoomError::Capacity)?;
        let mut samples: Vec<[f64; 2]> = zero_buffer(len)?;
        let mut branch = zero_buffer(len)?;
        let crossovers = CROSSOVERS.map(|frequency| crossover(frequency, rate));
        for (b, coeffs) in bands.iter().enumerate() {
            for c in 0..2 {
                coeffs.write_impulse(&mut branch, c);
                apply_band(&mut branch, b, &crossovers);
                for (frame, value) in samples.iter_mut().zip(&branch) {
                    frame[c] += value;
                }
            }
        }
        let first_live = samples.iter().position(|&s| s != [0.0; 2]).unwrap_or(len);
        Ok(Self {
            rate,
            direct,
            samples,
            first_live,
        })
    }

    /// Stereo reflection taps in the microphone's 24-sample gauge, excluding the direct path.
    pub fn samples(&self) -> &[[f64; 2]] {
        &self.samples
    }
}

/// A microphone stage with a parallel wet convolution, initially silent.
pub struct RoomStage {
    rate: f64,
    mic: MicStage,
    capacity: usize,
    history: Vec<f64>,
    write: usize,
    kernel: Vec<[f64; 2]>,
    first_live: usize,
    tail: usize,
    silence: usize,
}

impl RoomStage {
    /// Reserve capacity for the entire merged impulse, including its leading zeros.
    pub fn prepare(
        rate: f64,
        max_block: usize,
        max_delay_s: f64,
        max_late_len: usize,
    ) -> Result<Self, RoomError> {
        if !rate.is_finite() || rate <= 2.0 * CROSSOVERS[6] {
            return Err(RoomError::InvalidParameter);
        }
        let mic = MicStage::prepare(rate, max_block, max_delay_s)?;
        let history = zero_buffer(
            max_late_len
                .max(1)
                .checked_mul(2)
                .ok_or(RoomError::Capacity)?,
        )?;
        let mut kernel = Vec::new();
        kernel
            .try_reserve_exact(max_late_len)
            .map_err(|_| RoomError::Capacity)?;
        Ok(Self {
            rate,
            mic,
            capacity: max_late_len,
            history,
            write: 0,
            kernel,
            first_live: 0,
            tail: 0,
            silence: usize::MAX,
        })
    }

    /// Retain the input history. The new response takes effect at the next block.
    pub fn set_response(&mut self, mic: &MicCoeffs, late: &LateResponse) -> Result<(), RoomError> {
        if self.rate != late.rate {
            return Err(RoomError::RateMismatch);
        }
        if late.len() > self.capacity {
            return Err(RoomError::LateResponseTooLong);
        }
        self.mic.set_coeffs(mic)?;
        self.kernel.clear();
        self.kernel
            .extend(late.samples[late.first_live..].iter().rev().copied());
        self.first_live = late.first_live;
        self.tail = mic.settling_samples().max(late.len().saturating_sub(1));
        Ok(())
    }

    /// Install the matching direct path and sum the offline reflection FIR
    /// with the late kernel in prepared storage. Retains signal history.
    pub fn set_octave_response(
        &mut self,
        early: &OctaveReflections,
        late: &LateResponse,
    ) -> Result<(), RoomError> {
        if self.rate != early.rate || self.rate != late.rate {
            return Err(RoomError::RateMismatch);
        }
        let len = early.samples.len().max(late.len());
        if len > self.capacity {
            return Err(RoomError::LateResponseTooLong);
        }
        self.mic.set_coeffs(&early.direct)?;
        self.kernel.clear();
        let first_early = if early.samples.is_empty() {
            len
        } else {
            early.first_live
        };
        let first_late = if late.is_empty() {
            len
        } else {
            late.first_live
        };
        self.first_live = first_early.min(first_late);
        self.kernel.extend((self.first_live..len).rev().map(|i| {
            let [el, er] = early.samples.get(i).copied().unwrap_or([0.0; 2]);
            let [ll, lr] = late.samples.get(i).copied().unwrap_or([0.0; 2]);
            [el + ll, er + lr]
        }));
        self.tail = early.direct.settling_samples().max(len.saturating_sub(1));
        Ok(())
    }

    pub fn reset(&mut self) {
        self.mic.reset();
        self.history.fill(0.0);
        self.write = 0;
        self.silence = usize::MAX;
    }

    pub fn latency(&self) -> usize {
        LATENCY
    }

    /// Number of potentially nonzero output frames following the last nonzero input frame.
    pub fn tail_samples(&self) -> usize {
        self.tail
    }

    pub fn process(&mut self, input: &[f32], left: &mut [f32], right: &mut [f32]) {
        self.mic.process(input, left, right);
        let period = self.history.len() / 2;
        for ((&x, l), r) in input.iter().zip(left).zip(right) {
            let value = f64::from(x);
            self.history[self.write] = value;
            self.history[self.write + period] = value;
            self.silence = if x == 0.0 {
                self.silence.saturating_add(1)
            } else {
                0
            };
            if self.silence > self.tail {
                *l = 0.0;
                *r = 0.0;
            } else if !self.kernel.is_empty() {
                // Both copies of the ring make the whole dot product contiguous.
                let end = self.write + period + 1 - self.first_live;
                let start = end - self.kernel.len();
                let (mut wet_l, mut wet_r) = (0.0, 0.0);
                for (&sample, &[hl, hr]) in self.history[start..end].iter().zip(&self.kernel) {
                    wet_l += sample * hl;
                    wet_r += sample * hr;
                }
                *l = (f64::from(*l) + wet_l) as f32;
                *r = (f64::from(*r) + wet_r) as f32;
            }
            self.write += 1;
            if self.write == period {
                self.write = 0;
            }
        }
    }
}
