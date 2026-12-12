use super::{ConvolutionError, buffer};
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex, num_complex::Complex64};
use std::{mem, sync::Arc};

#[derive(Clone)]
struct Output<const C: usize> {
    samples: Vec<f64>,
    live: [bool; C],
}

impl<const C: usize> Output<C> {
    fn new(len: usize) -> Result<Self, ConvolutionError> {
        Ok(Self {
            samples: buffer(len, 0.0)?,
            live: [false; C],
        })
    }
}

/// A uniform overlap-save level. In output period q, slot `newest` receives
/// the input frame ending just before qN. The level prepares wet block q+1
/// while block q plays. Shifting that work by an extra period would add latency.
#[derive(Clone)]
pub(super) struct Level<const C: usize> {
    pub(super) block: usize,
    delay: usize,
    partitions: usize,
    spectra: Vec<Complex64>,
    input_live: Vec<bool>,
    newest: usize,
    filter: Vec<Complex64>,
    filter_live: Vec<[bool; C]>,
    accumulator: Vec<Complex64>,
    accumulated: [bool; C],
    forward: Arc<dyn RealToComplex<f64>>,
    inverse: Arc<dyn ComplexToReal<f64>>,
    scratch: Vec<Complex64>,
    frame: Vec<f64>,
    current: Output<C>,
    next: Output<C>,
    elapsed: usize,
    steps_done: usize,
    ticks: usize,
}

impl<const C: usize> Level<C> {
    pub(super) fn new(
        block: usize,
        tick: usize,
        delay: usize,
        partitions: usize,
        planner: &mut RealFftPlanner<f64>,
    ) -> Result<Self, ConvolutionError> {
        let fft_len = block.checked_mul(2).ok_or(ConvolutionError::Capacity)?;
        let bins = block + 1;
        let slots = (delay - 1)
            .checked_add(partitions)
            .ok_or(ConvolutionError::Capacity)?;
        let spectrum_len = product(slots, bins)?;
        let filter_len = product(product(partitions, C)?, bins)?;
        let output_len = product(C, fft_len)?;
        let spectra = buffer(spectrum_len, Complex64::ZERO)?;
        let filter = buffer(filter_len, Complex64::ZERO)?;
        let frame = buffer(fft_len, 0.0)?;
        let forward = planner.plan_fft_forward(fft_len);
        let inverse = planner.plan_fft_inverse(fft_len);
        let scratch = buffer(
            forward.get_scratch_len().max(inverse.get_scratch_len()),
            Complex64::ZERO,
        )?;
        Ok(Self {
            block,
            delay,
            partitions,
            spectra,
            input_live: buffer(slots, false)?,
            newest: 0,
            filter,
            filter_live: buffer(partitions, [false; C])?,
            accumulator: buffer(product(C, bins)?, Complex64::ZERO)?,
            accumulated: [false; C],
            forward,
            inverse,
            scratch,
            frame,
            current: Output::new(output_len)?,
            next: Output::new(output_len)?,
            elapsed: 0,
            steps_done: 0,
            ticks: block / tick,
        })
    }

    pub(super) fn reset(&mut self) {
        self.input_live.fill(false);
        self.newest = 0;
        self.accumulated.fill(false);
        self.current.live.fill(false);
        self.next.live.fill(false);
        self.elapsed = 0;
        self.steps_done = 0;
    }

    pub(super) fn set_kernel(&mut self, kernel: &[[f64; C]]) {
        let bins = self.block + 1;
        let scale = 1.0 / self.frame.len() as f64;
        for (p, live) in self.filter_live.iter_mut().enumerate() {
            let start = (self.delay + p) * self.block;
            let taps = kernel.get(start..).unwrap_or_default();
            let taps = &taps[..taps.len().min(self.block)];
            for (c, live) in live.iter_mut().enumerate() {
                *live = taps.iter().any(|tap| tap[c] != 0.0);
                if *live {
                    self.frame.fill(0.0);
                    for (dst, src) in self.frame.iter_mut().zip(taps) {
                        *dst = src[c];
                    }
                    let start = (p * C + c) * bins;
                    let spectrum = &mut self.filter[start..start + bins];
                    self.forward
                        .process_with_scratch(&mut self.frame, spectrum, &mut self.scratch)
                        .expect("prepared kernel FFT buffers");
                    // Fold realfft's inverse normalisation into the kernel.
                    for bin in spectrum {
                        *bin *= scale;
                    }
                }
            }
        }

        // Rebuild the playing block from the retained spectra, then replay
        // the completed steps for the next block in their original order.
        self.accumulated.fill(false);
        for p in 0..self.partitions {
            self.accumulate(p, self.delay - 1);
        }
        for c in 0..C {
            self.render_channel(c);
        }
        mem::swap(&mut self.current, &mut self.next);
        self.accumulated.fill(false);
        for step in 1..self.steps_done {
            self.run_step(step);
        }
    }

    pub(super) fn add_output(&self, within_tick: usize, wet: &mut [f64; C]) {
        let sample = self.block + self.elapsed + within_tick;
        for (c, sum) in wet.iter_mut().enumerate() {
            if self.current.live[c] {
                *sum += self.current.samples[c * 2 * self.block + sample];
            }
        }
    }

    pub(super) fn tick(
        &mut self,
        tick: usize,
        history: &[f64],
        ring_len: usize,
        write: usize,
        silence: usize,
    ) {
        self.elapsed += tick;
        let steps = 1 + self.partitions + C;
        let due = (steps * (self.elapsed / tick)).div_ceil(self.ticks);
        if self.steps_done == 0 {
            self.accumulated.fill(false);
            let end = ring_len + write - tick;
            let frame = &history[end - 2 * self.block..end];
            self.capture(frame, silence >= 2 * self.block + tick);
            self.steps_done = 1;
        }
        for step in self.steps_done..due {
            self.run_step(step);
        }
        self.steps_done = due;
        if self.elapsed == self.block {
            mem::swap(&mut self.current, &mut self.next);
            self.elapsed = 0;
            self.steps_done = 0;
            self.newest = (self.newest + 1) % self.input_live.len();
        }
    }

    fn capture(&mut self, frame: &[f64], silent: bool) {
        let live = !silent && frame.iter().any(|&x| x != 0.0);
        self.input_live[self.newest] = live;
        if live {
            let bins = self.block + 1;
            let start = self.newest * bins;
            self.frame.copy_from_slice(frame);
            self.forward
                .process_with_scratch(
                    &mut self.frame,
                    &mut self.spectra[start..start + bins],
                    &mut self.scratch,
                )
                .expect("prepared input FFT buffers");
        }
    }

    fn run_step(&mut self, step: usize) {
        if step <= self.partitions {
            self.accumulate(step - 1, self.delay - 2);
        } else {
            self.render_channel(step - 1 - self.partitions);
        }
    }

    fn accumulate(&mut self, partition: usize, lag: usize) {
        let slots = self.input_live.len();
        let slot = (self.newest + slots - lag - partition) % slots;
        if !self.input_live[slot] {
            return;
        }
        let bins = self.block + 1;
        let input = &self.spectra[slot * bins..][..bins];
        for (c, &live) in self.filter_live[partition].iter().enumerate() {
            if !live {
                continue;
            }
            let filter = &self.filter[(partition * C + c) * bins..][..bins];
            let accumulator = &mut self.accumulator[c * bins..][..bins];
            if self.accumulated[c] {
                for ((sum, &x), &h) in accumulator.iter_mut().zip(input).zip(filter) {
                    *sum += x * h;
                }
            } else {
                for ((sum, &x), &h) in accumulator.iter_mut().zip(input).zip(filter) {
                    *sum = x * h;
                }
                self.accumulated[c] = true;
            }
        }
    }

    fn render_channel(&mut self, channel: usize) {
        let live = self.accumulated[channel];
        self.next.live[channel] = live;
        if live {
            let bins = self.block + 1;
            let fft_len = 2 * self.block;
            let spectrum = &mut self.accumulator[channel * bins..][..bins];
            spectrum[0].im = 0.0;
            spectrum[self.block].im = 0.0;
            self.inverse
                .process_with_scratch(
                    spectrum,
                    &mut self.next.samples[channel * fft_len..][..fft_len],
                    &mut self.scratch,
                )
                .expect("prepared inverse FFT buffers");
        }
    }
}

fn product(a: usize, b: usize) -> Result<usize, ConvolutionError> {
    a.checked_mul(b).ok_or(ConvolutionError::Capacity)
}
