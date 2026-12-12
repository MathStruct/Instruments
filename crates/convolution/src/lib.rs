#![doc = "Mono-to-multichannel, zero-latency convolution with a direct head and an FFT tail."]

mod level;
#[cfg(test)]
mod tests;

use level::Level;
use realfft::RealFftPlanner;
use std::fmt;

/// The head length is twice `head_block`. FFT blocks double up to `max_block`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Partitioning {
    pub head_block: usize,
    pub max_block: usize,
    pub per_level: usize,
}

impl Default for Partitioning {
    fn default() -> Self {
        Self {
            head_block: 64,
            max_block: 8192,
            per_level: 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConvolutionError {
    InvalidPartitioning,
    Capacity,
    KernelTooLong,
}

impl fmt::Display for ConvolutionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidPartitioning => "invalid partitioning or channel count",
            Self::Capacity => "convolution storage cannot be allocated",
            Self::KernelTooLong => "kernel exceeds the prepared capacity",
        })
    }
}

impl std::error::Error for ConvolutionError {}

fn buffer<T: Clone>(len: usize, value: T) -> Result<Vec<T>, ConvolutionError> {
    let mut buffer = Vec::new();
    buffer
        .try_reserve_exact(len)
        .map_err(|_| ConvolutionError::Capacity)?;
    buffer.resize(len, value);
    Ok(buffer)
}

/// A convolver with one input, `C` outputs, and double-precision internal arithmetic.
#[derive(Clone)]
pub struct Convolver<const C: usize> {
    capacity: usize,
    kernel_len: usize,
    head: Vec<[f64; C]>,
    head_start: usize,
    head_end: usize,
    levels: Vec<Level<C>>,
    history: Vec<f64>,
    ring_len: usize,
    write: usize,
    silence: usize,
    tick: usize,
    within_tick: usize,
}

impl<const C: usize> Convolver<C> {
    /// Allocate for up to `max_len` kernel taps, initially with a silent kernel.
    ///
    /// The maximum FFT block must be the head block times a power of two.
    /// Input is streamed sample by sample, so host block size needs no storage.
    pub fn prepare(
        max_len: usize,
        _max_host_block: usize,
        partitioning: Partitioning,
    ) -> Result<Self, ConvolutionError> {
        let Partitioning {
            head_block,
            max_block,
            per_level,
        } = partitioning;
        if C == 0
            || head_block == 0
            || per_level == 0
            || !max_block.is_multiple_of(head_block)
            || !(max_block / head_block).is_power_of_two()
        {
            return Err(ConvolutionError::InvalidPartitioning);
        }
        let head_len = head_block
            .checked_mul(2)
            .ok_or(ConvolutionError::Capacity)?;
        let head = buffer(head_len.min(max_len), [0.0; C])?;
        let mut planner = RealFftPlanner::new();
        let mut levels = Vec::new();
        let (mut offset, mut block) = (head_len, head_block);
        while offset < max_len {
            let remaining = (max_len - offset).div_ceil(block);
            let delay = offset / block;
            let partitions = if block == max_block {
                remaining
            } else {
                // The next offset must be at least four current blocks and
                // aligned to the next (doubled) block size.
                let count = per_level.max(4_usize.saturating_sub(delay)).min(remaining);
                if count < remaining && !(delay + count).is_multiple_of(2) {
                    count + 1
                } else {
                    count
                }
            };
            levels.push(Level::new(
                block,
                head_block,
                delay,
                partitions,
                &mut planner,
            )?);
            if partitions == remaining {
                break;
            }
            offset += partitions * block;
            block *= 2;
        }
        // A level reads its preceding 2N-sample frame at the first tick of
        // the next period. Keep those samples plus the newly arrived tick.
        let history_len = match levels.last() {
            Some(level) => level
                .block
                .checked_mul(2)
                .and_then(|len| len.checked_add(head_block))
                .ok_or(ConvolutionError::Capacity)?,
            None => head.len().max(1),
        };
        let ring_len = history_len
            .checked_next_power_of_two()
            .ok_or(ConvolutionError::Capacity)?;
        let history = buffer(
            ring_len.checked_mul(2).ok_or(ConvolutionError::Capacity)?,
            0.0,
        )?;
        Ok(Self {
            capacity: max_len,
            kernel_len: 0,
            head,
            head_start: 0,
            head_end: 0,
            levels,
            history,
            ring_len,
            write: 0,
            silence: usize::MAX,
            tick: head_block,
            within_tick: 0,
        })
    }

    /// Install a forward, tap-major kernel. All previous input remains available
    /// and the new kernel applies at the next sample. Suitable for loading off
    /// the audio thread, as this transforms the kernel and rebuilds pending output.
    pub fn set_kernel(&mut self, kernel: &[[f64; C]]) -> Result<(), ConvolutionError> {
        if kernel.len() > self.capacity {
            return Err(ConvolutionError::KernelTooLong);
        }
        self.kernel_len = kernel.iter().rposition(nonzero).map_or(0, |i| i + 1);
        let head = &kernel[..self.head.len().min(self.kernel_len)];
        self.head_start = head.iter().position(nonzero).unwrap_or(head.len());
        self.head_end = head.len();
        let head = &head[self.head_start..];
        for (tap, &value) in self.head[..head.len()].iter_mut().zip(head.iter().rev()) {
            *tap = value;
        }
        for level in &mut self.levels {
            level.set_kernel(kernel);
        }
        Ok(())
    }

    /// Discard input history and pending output, retaining the installed kernel.
    pub fn reset(&mut self) {
        self.history.fill(0.0);
        self.write = 0;
        self.silence = usize::MAX;
        self.within_tick = 0;
        for level in &mut self.levels {
            level.reset();
        }
    }

    /// Add convolved samples to the output slices. Every output slice must
    /// contain at least as many samples as the input slice.
    pub fn process_add(&mut self, input: &[f32], mut outputs: [&mut [f32]; C]) {
        assert!(outputs.iter().all(|output| output.len() >= input.len()));
        for (i, &x) in input.iter().enumerate() {
            let wet = self.process_sample(x);
            for (output, wet) in outputs.iter_mut().zip(wet) {
                if wet != 0.0 {
                    output[i] = (f64::from(output[i]) + wet) as f32;
                }
            }
        }
    }

    fn process_sample(&mut self, x: f32) -> [f64; C] {
        let end = self.write + self.ring_len + 1;
        self.history[self.write] = f64::from(x);
        self.history[end - 1] = f64::from(x);
        self.silence = if x == 0.0 {
            self.silence.saturating_add(1)
        } else {
            0
        };

        let mut wet = [0.0; C];
        if self.silence < self.kernel_len {
            let history = &self.history[end - self.head_end..end - self.head_start];
            for (&sample, taps) in history.iter().zip(&self.head) {
                for (sum, &tap) in wet.iter_mut().zip(taps) {
                    *sum += sample * tap;
                }
            }
            for level in &self.levels {
                level.add_output(self.within_tick, &mut wet);
            }
        }

        self.write = end & (self.ring_len - 1);
        self.within_tick += 1;
        if self.within_tick == self.tick {
            self.within_tick = 0;
            for level in &mut self.levels {
                level.tick(
                    self.tick,
                    &self.history,
                    self.ring_len,
                    self.write,
                    self.silence,
                );
            }
        }
        wet
    }
}

fn nonzero<const C: usize>(tap: &[f64; C]) -> bool {
    tap.iter().any(|&value| value != 0.0)
}
