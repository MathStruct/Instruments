//! Stereo sample-rate conversion with Kaiser-windowed sinc filters.
//!
//! - [`Upsampler`]: upsampling by 2, 3 or 4 with 32 taps per phase and a cutoff of
//!   [`OUTPUT_CUTOFF`] times the input rate. At 48 kHz input it is flat to 0.2 dB up to 18 kHz
//!   and rejects the images of everything below 20 kHz by more than 70 dB (T-029 D6).
//! - [`QuarterRateUpsampler`]: upsampling by 4 with 16 taps per phase and a cutoff of half the
//!   input rate. At 48 kHz output the images of tones up to about 3.5 kHz lie > 70 dB down
//!   (the stopband begins near 7.9 kHz).
//! - [`Decimator`]: downsampling by 2 with 163 taps (exact integer 40-host-sample group delay).
//!   At both 44.1 and 48 kHz output it is flat to 0.2 dB up to 20 kHz and rejects aliases above
//!   23 kHz (44.1 kHz) / 25 kHz (48 kHz) by more than 70 dB.
//!
//! Each phase is normalised to unit DC gain. The tables are computed once, off the audio thread
//! ([`init`], called when an engine is built); the filters' state is a fixed array, so neither
//! allocates.

use std::f64::consts::PI;
use std::sync::OnceLock;

/// Taps per phase of the variable-factor filter.
const OUTPUT_TAPS: usize = 32;
/// Taps per phase of the quarter-rate filter.
const QUARTER_RATE_TAPS: usize = 16;
/// The engine output filter's cutoff (−6 dB), as a fraction of the input rate.
const OUTPUT_CUTOFF: f64 = 0.48;
/// The quarter-rate filter cutoff, as a fraction of the input rate.
const QUARTER_RATE_CUTOFF: f64 = 0.5;
/// The Kaiser window's shape: about 80 dB of stopband.
const BETA: f64 = 8.0;
// Type I symmetric 163-tap Kaiser FIR (centre = 81 = 2 * 40 + 1 internal ticks):
// aligns internal sample 0 (`x[0]`) to exact integer host sample 40 with zero fractional-sample
// phase shift, stays flat ≤ 0.2 dB through 20 kHz at both 44.1 and 48 kHz output, and rejects
// aliases from 23 kHz (44.1 kHz) / 25 kHz (48 kHz) upward by > 80 dB (T-093 review M1, M2).
const DECIMATE_TAPS: usize = 163;
const DECIMATE_CUTOFF: f64 = 0.48;
const MAX_TAPS: usize = 32;
const MAX_FACTOR: usize = 4;

type Phases = [[f32; MAX_TAPS]; MAX_FACTOR];

struct Tables {
    /// For factors 2, 3 and 4.
    output: [Phases; 3],
    quarter_rate: Phases,
    decimate: [f32; DECIMATE_TAPS],
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| Tables {
        output: [2, 3, 4].map(|factor| design(factor, OUTPUT_TAPS, OUTPUT_CUTOFF)),
        quarter_rate: design(4, QUARTER_RATE_TAPS, QUARTER_RATE_CUTOFF),
        decimate: design_decimator(),
    })
}

/// Computes the filter tables. Call off the audio thread before rendering; later calls are free.
pub fn init() {
    tables();
}

/// The modified Bessel function of the first kind, order 0.
fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > 1e-16 * sum {
        term *= (x / (2.0 * k)).powi(2);
        sum += term;
        k += 1.0;
    }
    sum
}

/// A `taps · factor` Kaiser-windowed sinc at `cutoff` (fraction of the input rate), split into
/// its `factor` phases (phase `p`, tap `j`: prototype tap `p + j · factor`, applied to the input
/// `j` samples back), each scaled to unit DC gain.
fn design(factor: usize, taps: usize, cutoff: f64) -> Phases {
    let len = taps * factor;
    let centre = (len - 1) as f64 / 2.0;
    let fc = cutoff / factor as f64;
    let norm = bessel_i0(BETA);
    let mut out = [[0.0; MAX_TAPS]; MAX_FACTOR];
    for (p, phase) in out.iter_mut().enumerate().take(factor) {
        let mut h = [0.0f64; MAX_TAPS];
        for (j, h) in h.iter_mut().enumerate().take(taps) {
            let x = (p + j * factor) as f64 - centre;
            let sinc = if x == 0.0 {
                2.0 * fc
            } else {
                (2.0 * PI * fc * x).sin() / (PI * x)
            };
            let r = x / centre;
            let window = bessel_i0(BETA * (1.0 - r * r).max(0.0).sqrt()) / norm;
            *h = sinc * window;
        }
        let sum: f64 = h[..taps].iter().sum();
        for (out, h) in phase.iter_mut().zip(&h[..taps]) {
            *out = (h / sum) as f32;
        }
    }
    out
}

fn design_decimator() -> [f32; DECIMATE_TAPS] {
    let centre = (DECIMATE_TAPS - 1) as f64 / 2.0;
    let norm = bessel_i0(BETA);
    let mut taps = [0.0; DECIMATE_TAPS];
    for (j, tap) in taps.iter_mut().enumerate() {
        let x = j as f64 - centre;
        let sinc = if x == 0.0 {
            DECIMATE_CUTOFF
        } else {
            (PI * DECIMATE_CUTOFF * x).sin() / (PI * x)
        };
        let r = x / centre;
        *tap = sinc * bessel_i0(BETA * (1.0 - r * r).max(0.0).sqrt()) / norm;
    }
    let sum: f64 = taps.iter().sum();
    taps.map(|tap| (tap / sum) as f32)
}

/// A causal stereo 2× downsampler with a 163-tap Kaiser low-pass filter and exact integer
/// [`Self::LATENCY_HOST_SAMPLES`] host-sample group delay.
#[derive(Clone, Debug, Default)]
pub struct Decimator {
    history: [DecimatorHistory; 2],
    pos: usize,
}

#[derive(Clone, Debug)]
struct DecimatorHistory([f32; 2 * DECIMATE_TAPS]);

impl Default for DecimatorHistory {
    fn default() -> Self {
        Self([0.0; 2 * DECIMATE_TAPS])
    }
}

impl Decimator {
    /// Exact integer group delay in host output samples (`centre = 2 * LATENCY + 1`).
    pub const LATENCY_HOST_SAMPLES: usize = (DECIMATE_TAPS - 3) / 4;
    /// Consumes two consecutive stereo frames and returns one filtered stereo frame.
    pub fn output(&mut self, samples: [[f32; 2]; 2]) -> [f32; 2] {
        for frame in samples {
            self.pos = (self.pos + DECIMATE_TAPS - 1) % DECIMATE_TAPS;
            for (history, sample) in self.history.iter_mut().zip(frame) {
                history.0[self.pos] = sample;
                history.0[self.pos + DECIMATE_TAPS] = sample;
            }
        }
        let coeffs = &tables().decimate;
        self.history.each_ref().map(|history| {
            history.0[self.pos..self.pos + DECIMATE_TAPS]
                .iter()
                .zip(coeffs)
                .map(|(x, w)| x * w)
                .sum()
        })
    }

    /// Whether a stored frame can contribute to future output.
    pub fn is_active(&self) -> bool {
        self.history.iter().any(|history| {
            history.0[self.pos..self.pos + DECIMATE_TAPS - 2]
                .iter()
                .any(|&sample| sample != 0.0)
        })
    }
}

/// The input history of a stereo polyphase filter: each channel twice in a row, so the newest
/// `taps` samples are always one contiguous slice.
#[derive(Clone, Debug)]
struct Polyphase {
    history: [[f32; 2 * MAX_TAPS]; 2],
    pos: usize,
    /// The next output's phase; a new input sample arrives with phase 0.
    phase: usize,
}

impl Default for Polyphase {
    fn default() -> Self {
        Self {
            history: [[0.0; 2 * MAX_TAPS]; 2],
            pos: 0,
            phase: 0,
        }
    }
}

impl Polyphase {
    #[inline]
    fn output(
        &mut self,
        phases: &Phases,
        taps: usize,
        factor: usize,
        input: Option<[f32; 2]>,
    ) -> [f32; 2] {
        if let Some(frame) = input {
            self.pos = (self.pos + taps - 1) % taps;
            for (h, x) in self.history.iter_mut().zip(frame) {
                h[self.pos] = x;
                h[self.pos + taps] = x;
            }
        }
        let coeffs = &phases[self.phase][..taps];
        self.phase = (self.phase + 1) % factor;
        let pos = self.pos;
        self.history.each_ref().map(|h| {
            h[pos..pos + taps]
                .iter()
                .zip(coeffs)
                .map(|(x, w)| x * w)
                .sum()
        })
    }
}

/// The variable-factor upsampler by 2, 3 or 4.
#[derive(Clone, Debug, Default)]
pub struct Upsampler {
    core: Polyphase,
}

impl Upsampler {
    /// The next output frame; `input` is the next input frame, given exactly when
    /// [`Self::phase`] is 0.
    #[inline]
    pub fn output(&mut self, factor: usize, input: Option<[f32; 2]>) -> [f32; 2] {
        let phases = &tables().output[factor - 2];
        self.core.output(phases, OUTPUT_TAPS, factor, input)
    }

    /// The next output phase.
    #[inline]
    pub fn phase(&self) -> usize {
        self.core.phase
    }
}

/// The quarter-rate upsampler by 4.
#[derive(Clone, Debug, Default)]
pub struct QuarterRateUpsampler {
    core: Polyphase,
}

impl QuarterRateUpsampler {
    /// The output rate as a multiple of the input rate.
    pub const FACTOR: usize = 4;

    /// The next output frame; `input` is the next ¼-rate frame, given exactly when
    /// [`Self::phase`] is 0.
    #[inline]
    pub fn output(&mut self, input: Option<[f32; 2]>) -> [f32; 2] {
        self.core.output(
            &tables().quarter_rate,
            QUARTER_RATE_TAPS,
            Self::FACTOR,
            input,
        )
    }

    /// The next output phase.
    #[inline]
    pub fn phase(&self) -> usize {
        self.core.phase
    }
}

/// Resamples a causal, discrete impulse response off the audio thread. The instantaneous tap
/// stays at time zero with its original gain. The remaining taps use a Kaiser-windowed sinc
/// at the lower Nyquist limit, with unit tap sum even at the ends of the response.
pub fn resample_impulse<const C: usize>(
    taps: &[[f64; C]],
    from_rate: f64,
    to_rate: f64,
) -> Vec<[f64; C]> {
    if from_rate == to_rate || taps.len() <= 1 {
        return taps.to_vec();
    }

    let ratio = to_rate / from_rate;
    let cutoff = ratio.max(1.0).recip();
    let radius = (OUTPUT_TAPS / 2) as f64 / cutoff;
    let count = (taps.len() as f64 * ratio).ceil() as usize;
    let mut out = vec![[0.0; C]; count];

    // Common rate ratios repeat exactly after a small number of input taps. For other ratios
    // use fractional-delay rows with interpolation between neighboring phases.
    // A wider output stencil needs fewer phases for the same fractional-delay resolution.
    let phase_count = (512.0 * cutoff).ceil() as usize;
    let cycle = (1..=phase_count).find_map(|period| {
        let advance = (ratio * period as f64).round() as usize;
        (advance as f64 / period as f64 == ratio).then_some((period, advance))
    });
    let half_width = (radius.ceil() as usize).min(count);
    let norm = bessel_i0(BETA);
    let phases: Vec<Vec<f64>> = (0..cycle.map_or(phase_count + 1, |(period, _)| period))
        .map(|p| {
            let frac = match cycle {
                Some((period, advance)) => (p * advance % period) as f64 / period as f64,
                None => p as f64 / phase_count as f64,
            };
            let mut weights = Vec::with_capacity(2 * half_width + 1);
            for j in 0..=2 * half_width {
                let d = j as f64 - half_width as f64 - frac;
                let r = d / radius;
                let weight = if r.abs() > 1.0 {
                    0.0
                } else {
                    let phase = PI * cutoff * d;
                    let sinc = if d == 0.0 { 1.0 } else { phase.sin() / phase };
                    sinc * bessel_i0(BETA * (1.0 - r * r).sqrt()) / norm
                };
                weights.push(weight);
            }
            let sum: f64 = weights.iter().sum();
            weights.iter_mut().for_each(|weight| *weight /= sum);
            weights
        })
        .collect();

    for (i, tap) in taps.iter().enumerate().skip(1) {
        let (centre, first_phase, second_phase, mix) = match cycle {
            Some((period, advance)) => {
                let p = i % period;
                let centre = (i / period) * advance + p * advance / period;
                (centre, p, p, 0.0)
            }
            None => {
                let x = i as f64 * ratio;
                let phase = x.fract() * phase_count as f64;
                let p = (phase as usize).min(phase_count - 1);
                (x as usize, p, p + 1, phase - p as f64)
            }
        };
        let start = centre.saturating_sub(half_width);
        let end = (centre + half_width + 1).min(count);
        let skip = half_width.saturating_sub(centre);
        let weights = &phases[first_phase][skip..skip + end - start];
        let next = &phases[second_phase][skip..skip + end - start];
        let weight = |(a, b): (&f64, &f64)| a + mix * (b - a);
        // Keep unit DC gain when the finite causal response clips the interpolation window.
        let gain: f64 = if weights.len() == phases[first_phase].len() {
            1.0
        } else {
            weights.iter().zip(next).map(weight).sum()
        };
        let tap = tap.map(|v| v / gain);
        for (frame, w) in out[start..end]
            .iter_mut()
            .zip(weights.iter().zip(next).map(weight))
        {
            for (dst, src) in frame.iter_mut().zip(tap) {
                *dst += src * w;
            }
        }
    }
    for (dst, src) in out[0].iter_mut().zip(taps[0]) {
        *dst += src;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn impulse_resampling_preserves_tap_sum() {
        let taps = [[0.5, -0.5], [0.25, 0.125], [0.125, -0.25]];
        for rate in [44_100.0, 44_100.125, 96_000.0] {
            let out = resample_impulse(&taps, 48_000.0, rate);
            let restored = resample_impulse(&out, rate, 48_000.0);
            for channel in 0..2 {
                let want: f64 = taps.iter().map(|t| t[channel]).sum();
                for ir in [&out, &restored] {
                    let got: f64 = ir.iter().map(|t| t[channel]).sum();
                    assert!((got - want).abs() < 1e-12, "{rate} Hz: {got} vs {want}");
                }
            }
        }
    }

    #[test]
    fn impulse_response_magnitude_survives_round_trips() {
        let response = |ir: &[[f64; 1]], rate: f64, hz: f64| {
            let (re, im) = ir.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, t)| {
                let (sin, cos) = (2.0 * PI * hz * i as f64 / rate).sin_cos();
                (re + t[0] * cos, im + t[0] * sin)
            });
            re.hypot(im)
        };
        // A delayed Hann-windowed tone keeps the passband check clear of the FIR boundaries.
        let taps: Vec<_> = (0..544)
            .map(|i| {
                let t = f64::from(i - 16) / 512.0;
                let hann = if (0.0..=1.0).contains(&t) {
                    0.5 - 0.5 * (2.0 * PI * t).cos()
                } else {
                    0.0
                };
                [hann * (2.0 * PI * 6_000.0 * f64::from(i) / 48_000.0).cos()]
            })
            .collect();
        for rate in [44_100.0, 44_100.125, 96_000.0] {
            let out = resample_impulse(&taps, 48_000.0, rate);
            let restored = resample_impulse(&out, rate, 48_000.0);
            for hz in [5_950.0, 6_000.0, 6_050.0] {
                let want = response(&taps, 48_000.0, hz);
                for (ir, fs) in [(&out, rate), (&restored, 48_000.0)] {
                    let got = response(ir, fs, hz);
                    assert!(
                        (got / want - 1.0).abs() < 2e-4,
                        "{rate} Hz at {hz} Hz: {got} vs {want}"
                    );
                }
            }
        }
    }

    #[test]
    fn direct_tap_has_no_added_latency() {
        let mut taps = [[0.0; 2]; 64];
        taps[0] = [1.0, -0.25];
        for rate in [44_100.0, 44_100.125, 96_000.0] {
            let out = resample_impulse(&taps, 48_000.0, rate);
            assert_eq!(out[0], taps[0]);
            assert!(out[1..].iter().all(|t| *t == [0.0; 2]));
        }
    }

    /// Magnitude of `x` at `hz` (Hann window, Goertzel), normalised so a unit sine reads 1.
    fn magnitude(x: &[f64], rate: f64, hz: f64) -> f64 {
        let n = x.len() as f64;
        let k = 2.0 * (2.0 * PI * hz / rate).cos();
        let (mut s1, mut s2) = (0.0, 0.0);
        for (i, &v) in x.iter().enumerate() {
            let w = 0.5 - 0.5 * (2.0 * PI * i as f64 / n).cos();
            let s0 = v * w + k * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        (s1 * s1 + s2 * s2 - k * s1 * s2).max(0.0).sqrt() / (n / 4.0)
    }

    /// Upsamples a unit sine at `hz` (input rate `rate`) by `factor` with `step`; returns the
    /// output after the filter has settled.
    fn upsample(
        rate: f64,
        hz: f64,
        factor: usize,
        mut step: impl FnMut(Option<[f32; 2]>) -> [f32; 2],
    ) -> Vec<f64> {
        let inputs = 16_384;
        let mut out = Vec::with_capacity(inputs * factor);
        for n in 0..inputs {
            let x = (2.0 * PI * hz * n as f64 / rate).sin() as f32;
            for p in 0..factor {
                let y = step((p == 0).then_some([x, x]));
                out.push(f64::from(y[0]));
            }
        }
        out.split_off(256 * factor)
    }

    fn engine_response(factor: usize, hz: f64) -> (f64, f64) {
        let rate = 48_000.0;
        let mut up = Upsampler::default();
        let out = upsample(rate, hz, factor, |x| up.output(factor, x));
        let out_rate = rate * factor as f64;
        let pass = magnitude(&out, out_rate, hz);
        // every image of the sine below the output's Nyquist
        let mut worst_image = 0.0f64;
        for k in 1..factor {
            for image in [k as f64 * rate - hz, k as f64 * rate + hz] {
                if image < out_rate / 2.0 {
                    worst_image = worst_image.max(magnitude(&out, out_rate, image));
                }
            }
        }
        (pass, worst_image)
    }

    fn db(x: f64) -> f64 {
        20.0 * x.log10()
    }

    /// Review regression (M6): the variable-factor upsampler meets D6 at a 48 kHz engine rate,
    /// for factors 2 and 4 (and 3): flat within 0.2 dB to 18 kHz and 0.5 dB at 19 kHz, every
    /// image of a tone up to 18 kHz at least 70 dB down. (The old 8-tap filter drooped 2.1 dB
    /// and left an image 13 dB down.)
    #[test]
    fn engine_upsampler_is_flat_and_rejects_images_by_70_db() {
        for factor in [2, 3, 4] {
            for hz in [
                100.0, 1000.0, 6000.0, 10_000.0, 15_000.0, 18_000.0, 19_000.0,
            ] {
                let (pass, image) = engine_response(factor, hz);
                let droop = db(pass);
                let rejection = db(pass) - db(image.max(1e-300));
                eprintln!(
                    "factor {factor}, {hz} Hz: passband {droop:+.3} dB, image -{rejection:.1} dB"
                );
                let limit = if hz > 18_000.0 { 0.5 } else { 0.2 };
                assert!(
                    droop.abs() <= limit,
                    "factor {factor}, {hz} Hz: passband {droop:+.3} dB"
                );
                if hz <= 18_000.0 {
                    assert!(
                        rejection >= 70.0,
                        "factor {factor}, {hz} Hz: image only {rejection:.1} dB down"
                    );
                }
            }
        }
    }

    /// Every phase has unit DC gain: a constant input gives the same constant output.
    #[test]
    fn every_phase_has_unit_dc_gain() {
        for factor in [2, 3, 4] {
            let mut up = Upsampler::default();
            for n in 0..200 {
                for p in 0..factor {
                    let y = up.output(factor, (p == 0).then_some([0.5, -0.25]));
                    if n > 40 {
                        assert!((y[0] - 0.5).abs() < 1e-6, "factor {factor}: {y:?}");
                        assert!((y[1] + 0.25).abs() < 1e-6, "factor {factor}: {y:?}");
                    }
                }
            }
            assert_eq!(up.phase(), 0);
        }
    }

    /// Review regression (M7): the ¼-rate sympathetic path's upsampler puts the images of a
    /// 1 kHz partial (11 and 13 kHz at a 48 kHz engine) more than 70 dB below it; the old
    /// linear interpolation left them 42 dB down. Its passband covers the prefix's partials
    /// within 0.5 dB. (At the 4 kHz maximum the image at 8 kHz sits at the 16-tap filter's
    /// stopband edge, about 7.9 kHz at a 48 kHz engine, so the bound is checked up to 3.5 kHz.)
    #[test]
    fn symp_upsampler_rejects_images_of_the_quarter_rate_prefix() {
        let engine = 48_000.0;
        let rate = engine / 4.0;
        for hz in [250.0, 1000.0, 2000.0, 3500.0] {
            let mut up = QuarterRateUpsampler::default();
            let out = upsample(rate, hz, 4, |x| up.output(x));
            let pass = magnitude(&out, engine, hz);
            let image = [rate - hz, rate + hz, 2.0 * rate - hz, 2.0 * rate + hz]
                .into_iter()
                .map(|f| magnitude(&out, engine, f))
                .fold(0.0, f64::max);
            let rejection = db(pass) - db(image.max(1e-300));
            eprintln!(
                "symp {hz} Hz: passband {:+.3} dB, image -{rejection:.1} dB",
                db(pass)
            );
            assert!(
                db(pass).abs() <= 0.5,
                "{hz} Hz: passband {:+.3} dB",
                db(pass)
            );
            assert!(
                rejection >= 70.0,
                "{hz} Hz: image only {rejection:.1} dB down"
            );
        }
    }

    // -------------------------------------------------------------------------------------
    // T-093: the 2× decimator (the offline Reference tier's output filter)
    // -------------------------------------------------------------------------------------

    use assert_no_alloc::assert_no_alloc;

    /// Decimates 2×-rate frames produced by `input` (a function of the input frame index);
    /// returns the two settled output channels (the first 64 input frames cover the filter's
    /// 64 taps).
    fn decimated(input: impl Fn(usize) -> [f32; 2]) -> (Vec<f64>, Vec<f64>) {
        init();
        let mut decimator = Decimator::default();
        let frames = 16_384;
        let mut left = Vec::with_capacity(frames / 2);
        let mut right = Vec::with_capacity(frames / 2);
        for n in 0..frames / 2 {
            let y = decimator.output([input(2 * n), input(2 * n + 1)]);
            left.push(f64::from(y[0]));
            right.push(f64::from(y[1]));
        }
        let settled = DECIMATE_TAPS.div_ceil(2);
        (left.split_off(settled), right.split_off(settled))
    }

    /// A constant stereo pair passes exactly: unit DC gain in both channels.
    #[test]
    fn decimator_has_unit_dc_gain() {
        let (left, right) = decimated(|_| [1.0, -0.5]);
        assert!(!left.is_empty());
        for (l, r) in left.iter().zip(&right) {
            assert!((l - 1.0).abs() < 1e-5, "left {l}");
            assert!((r + 0.5).abs() < 1e-5, "right {r}");
        }
    }

    /// Tones from 1 kHz to 18 kHz at a 48 kHz output (96 kHz input) stay within 0.2 dB of
    /// unity.
    #[test]
    fn decimator_passband_is_flat_to_18_khz() {
        let out_rate = 48_000.0;
        for hz in [1000.0, 2000.0, 4000.0, 8000.0, 12_000.0, 16_000.0, 18_000.0] {
            let (left, _) = decimated(|i| {
                let x = (2.0 * PI * hz * i as f64 / (2.0 * out_rate)).sin() as f32;
                [x, 0.0]
            });
            let droop = db(magnitude(&left, out_rate, hz));
            eprintln!("{hz} Hz: passband {droop:+.3} dB");
            assert!(droop.abs() <= 0.2, "{hz} Hz: passband {droop:+.3} dB");
        }
    }

    /// Tones from 26 kHz to 46 kHz at the 96 kHz input are more than 70 dB down in the 48 kHz
    /// output: each folds to 48 kHz − f.
    #[test]
    fn decimator_rejects_the_stopband_by_70_db() {
        let out_rate = 48_000.0;
        for hz in [26_000.0, 30_000.0, 36_000.0, 40_000.0, 46_000.0] {
            let (left, _) = decimated(|i| {
                let x = (2.0 * PI * hz * i as f64 / (2.0 * out_rate)).sin() as f32;
                [x, 0.0]
            });
            let alias = magnitude(&left, out_rate, 48_000.0 - hz);
            let rejection = -db(alias.max(1e-300));
            eprintln!("{hz} Hz: alias {rejection:.1} dB down");
            assert!(
                rejection >= 70.0,
                "{hz} Hz: alias only {rejection:.1} dB down"
            );
        }
    }

    /// Silence in gives exact silence out; an impulse stays finite and, the filter being a
    /// finite FIR, rings down to exact silence again; nothing allocates; and the two channels
    /// are independent (a left-only tone does not leak into the right channel).
    #[test]
    fn decimator_is_quiet_finite_fir_and_channel_independent() {
        init();
        let mut decimator = Decimator::default();
        for _ in 0..100 {
            assert_eq!(
                assert_no_alloc(|| decimator.output([[0.0, 0.0], [0.0, 0.0]])),
                [0.0, 0.0]
            );
        }
        // one impulse on the left only: finite, bounded, exactly quiet again afterwards
        let y = assert_no_alloc(|| decimator.output([[1.0, 0.0], [0.0, 0.0]]));
        assert!(y[0].is_finite() && y[1].is_finite());
        assert!(decimator.is_active());
        let mut loudest = y[0].abs();
        for _ in 0..DECIMATE_TAPS {
            let y = assert_no_alloc(|| decimator.output([[0.0, 0.0], [0.0, 0.0]]));
            assert!(y[0].is_finite() && y[1].is_finite());
            loudest = loudest.max(y[0].abs());
        }
        assert!(
            loudest > 0.0 && loudest <= 1.5,
            "impulse response peak {loudest}"
        );
        let y = decimator.output([[0.0, 0.0], [0.0, 0.0]]);
        assert_eq!(y, [0.0, 0.0], "the FIR never settles to silence");
        assert!(!decimator.is_active());

        // stereo independence: the right channel of the impulse stayed exactly quiet, and a
        // left-only tone does not leak into the right channel either
        let out_rate = 48_000.0;
        let (left, right) = decimated(|i| {
            let x = (2.0 * PI * 1000.0 * i as f64 / (2.0 * out_rate)).sin() as f32;
            [x, 0.0]
        });
        let l = magnitude(&left, out_rate, 1000.0);
        let r = magnitude(&right, out_rate, 1000.0);
        assert!(
            db(l).abs() <= 0.2,
            "the left tone must pass ({:+.3} dB)",
            db(l)
        );
        assert!(
            r <= l * 1e-6,
            "the left tone leaks into the right channel ({r:e})"
        );
    }

    /// Review M2: at 44.1 kHz output (88.2 kHz input), Reference must stay flat across the
    /// audible band up to 20 kHz (≤ 0.2 dB) and reject aliases from 23 kHz upward by ≥ 70 dB.
    #[test]
    fn decimator_44k1_passband_and_stopband() {
        let out_rate = 44_100.0;
        for hz in [1000.0, 12_000.0, 18_000.0, 19_000.0, 20_000.0] {
            let (left, _) = decimated(|i| {
                let x = (2.0 * PI * hz * i as f64 / (2.0 * out_rate)).sin() as f32;
                [x, 0.0]
            });
            let droop = db(magnitude(&left, out_rate, hz));
            assert!(
                droop.abs() <= 0.2,
                "44.1 kHz passband {hz} Hz: {droop:+.3} dB"
            );
        }
        for hz in [23_000.0, 26_000.0, 32_000.0, 42_000.0] {
            let (left, _) = decimated(|i| {
                let x = (2.0 * PI * hz * i as f64 / (2.0 * out_rate)).sin() as f32;
                [x, 0.0]
            });
            let alias = magnitude(&left, out_rate, out_rate - hz);
            let rejection = -db(alias.max(1e-300));
            assert!(
                rejection >= 70.0,
                "44.1 kHz stopband {hz} Hz: alias only {rejection:.1} dB down"
            );
        }
    }

    /// Review M1: an impulse at internal sample 0 (`x[0]`) peaks at exact integer host sample
    /// `Decimator::LATENCY_HOST_SAMPLES` with symmetric neighbors (zero fractional-sample lag).
    #[test]
    fn decimator_impulse_has_exact_integer_host_latency() {
        init();
        let mut decimator = Decimator::default();
        let mut out = Vec::with_capacity(DECIMATE_TAPS);
        for k in 0..DECIMATE_TAPS {
            let input = if k == 0 {
                [[1.0, 0.0], [0.0, 0.0]]
            } else {
                [[0.0, 0.0], [0.0, 0.0]]
            };
            out.push(decimator.output(input)[0]);
        }
        let peak_i = out
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| a.abs().total_cmp(&b.abs()))
            .unwrap()
            .0;
        assert_eq!(peak_i, Decimator::LATENCY_HOST_SAMPLES);
        assert!(
            (out[peak_i - 1] - out[peak_i + 1]).abs() < 1e-5,
            "asymmetric impulse around peak: {} vs {}",
            out[peak_i - 1],
            out[peak_i + 1]
        );
    }
}
