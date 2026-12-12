//! Offline stereo room versions of the demo renders.

use std::sync::Arc;

use instruments_dsp::mic::LATENCY;
use instruments_dsp::room::{LateResponse, OctaveReflections, RoomError, RoomSetup};
use realfft::{ComplexToReal, FftError, RealFftPlanner, RealToComplex, num_complex::Complex64};

use crate::{SAMPLE_RATE, fade_samples, render};

const SETUP: &str = include_str!("../data/room-t076.txt");

/// Multiplier on the fitted T-076 reflections and late tail. Unity keeps the fitted wet level.
pub const WET_GAIN: f64 = 1.0;

/// The selected T-076 room, prepared once for all demo pieces.
pub struct DemoRoom {
    convolver: Convolver,
}

impl DemoRoom {
    /// Build the reflection and late kernels, without the modelled microphone direct path.
    pub fn selected() -> Result<Self, String> {
        let setup = RoomSetup::parse(SETUP).map_err(|error| error.to_string())?;
        let (early, late) = responses(&setup).map_err(|error| error.to_string())?;
        let convolver =
            Convolver::new(&kernel(&early, &late)).map_err(|error| error.to_string())?;
        Ok(Self { convolver })
    }

    /// Mix the room with the piano and fade the end of the extended release tail.
    pub fn render(&self, left: &[f32], right: &[f32]) -> Result<[Vec<f32>; 2], FftError> {
        let [mut left, mut right] = self.mix(left, right, WET_GAIN)?.map(|channel| {
            channel
                .into_iter()
                .map(|sample| sample as f32)
                .collect::<Vec<_>>()
        });
        render::fade_out(&mut left, &mut right, fade_samples());
        Ok([left, right])
    }

    fn mix(&self, left: &[f32], right: &[f32], wet: f64) -> Result<[Vec<f64>; 2], FftError> {
        assert_eq!(left.len(), right.len());
        let len = left.len() + self.convolver.kernel_len.max(LATENCY);
        if wet == 0.0 {
            return Ok([left, right].map(|dry| {
                let mut channel = vec![0.0; len];
                for (sample, &direct) in channel[LATENCY..].iter_mut().zip(dry) {
                    *sample = f64::from(direct);
                }
                channel
            }));
        }
        let mono: Vec<_> = left
            .iter()
            .zip(right)
            .map(|(&l, &r)| (f64::from(l) + f64::from(r)) * 0.5)
            .collect();
        let mut output = self.convolver.convolve(&mono)?;
        for (channel, dry) in output.iter_mut().zip([left, right]) {
            channel.resize(len, 0.0);
            for sample in channel.iter_mut() {
                *sample *= wet;
            }
            for (sample, &direct) in channel[LATENCY..].iter_mut().zip(dry) {
                *sample += f64::from(direct);
            }
        }
        Ok(output)
    }
}

fn responses(setup: &RoomSetup) -> Result<(OctaveReflections, LateResponse), RoomError> {
    if setup.rate != f64::from(SAMPLE_RATE) {
        return Err(RoomError::RateMismatch);
    }
    let images = setup
        .octave_images
        .as_deref()
        .ok_or(RoomError::InvalidSetup("expected octave walls"))?;
    let r0 = setup
        .scene
        .r0
        .ok_or(RoomError::InvalidSetup("reference distance"))?;
    let early = OctaveReflections::compute(&setup.scene, images, setup.rate)?;
    let late = LateResponse::compute_at_distance(&setup.late, setup.rate, r0)?;
    Ok((early, late))
}

fn kernel(early: &OctaveReflections, late: &LateResponse) -> Vec<[f64; 2]> {
    let mut kernel = vec![[0.0; 2]; early.samples().len().max(late.len())];
    kernel[..early.samples().len()].copy_from_slice(early.samples());
    for (frame, &[l, r]) in kernel.iter_mut().zip(late.samples()) {
        frame[0] += l;
        frame[1] += r;
    }
    kernel
}

struct Convolver {
    kernel_len: usize,
    spectra: [Vec<Complex64>; 2],
    forward: Arc<dyn RealToComplex<f64>>,
    inverse: Arc<dyn ComplexToReal<f64>>,
}

impl Convolver {
    fn new(kernel: &[[f64; 2]]) -> Result<Self, FftError> {
        assert!(!kernel.is_empty());
        let fft_len = 2 * kernel.len().next_power_of_two();
        let mut planner = RealFftPlanner::new();
        let forward = planner.plan_fft_forward(fft_len);
        let inverse = planner.plan_fft_inverse(fft_len);
        let mut buffer = forward.make_input_vec();
        let mut scratch = forward.make_scratch_vec();
        let mut spectra = [forward.make_output_vec(), forward.make_output_vec()];
        for (channel, spectrum) in spectra.iter_mut().enumerate() {
            buffer.fill(0.0);
            for (value, tap) in buffer.iter_mut().zip(kernel) {
                *value = tap[channel];
            }
            forward.process_with_scratch(&mut buffer, spectrum, &mut scratch)?;
            // realfft leaves the inverse unnormalised. Fold the scale into the kernel.
            for bin in spectrum {
                *bin /= fft_len as f64;
            }
        }
        Ok(Self {
            kernel_len: kernel.len(),
            spectra,
            forward,
            inverse,
        })
    }

    fn convolve(&self, mono: &[f64]) -> Result<[Vec<f64>; 2], FftError> {
        if mono.is_empty() {
            return Ok([Vec::new(), Vec::new()]);
        }
        let len = mono.len() + self.kernel_len - 1;
        let mut output = [vec![0.0; len], vec![0.0; len]];
        let mut buffer = self.forward.make_input_vec();
        let mut input_spectrum = self.forward.make_output_vec();
        let mut product = self.inverse.make_input_vec();
        let mut forward_scratch = self.forward.make_scratch_vec();
        let mut inverse_scratch = self.inverse.make_scratch_vec();
        // Each padded block contains its entire linear convolution. Add the overlapping tails.
        let block_len = buffer.len() - self.kernel_len + 1;
        for (block, chunk) in mono.chunks(block_len).enumerate() {
            buffer.fill(0.0);
            buffer[..chunk.len()].copy_from_slice(chunk);
            self.forward.process_with_scratch(
                &mut buffer,
                &mut input_spectrum,
                &mut forward_scratch,
            )?;
            let start = block * block_len;
            let count = chunk.len() + self.kernel_len - 1;
            for (channel, kernel_spectrum) in output.iter_mut().zip(&self.spectra) {
                for ((bin, x), h) in product.iter_mut().zip(&input_spectrum).zip(kernel_spectrum) {
                    *bin = x * h;
                }
                self.inverse.process_with_scratch(
                    &mut product,
                    &mut buffer,
                    &mut inverse_scratch,
                )?;
                for (out, sample) in channel[start..start + count].iter_mut().zip(&buffer) {
                    *out += sample;
                }
            }
        }
        Ok(output)
    }
}

/// Whole-piece RMS across both stereo channels, including the release tail.
pub fn rms(left: &[f32], right: &[f32]) -> f64 {
    let energy: f64 = left
        .iter()
        .chain(right)
        .map(|&x| f64::from(x).powi(2))
        .sum();
    (energy / (left.len() + right.len()) as f64).sqrt()
}

#[cfg(test)]
mod tests;
