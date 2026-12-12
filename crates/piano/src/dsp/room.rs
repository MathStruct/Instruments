//! Optional zero-latency room on the piano's host-rate output.

use std::{error::Error, fmt};

use instruments_convolution::{Convolver, Partitioning};
use instruments_dsp::{
    db_to_gain,
    mic::LATENCY,
    room::{RoomError, RoomSetup, RoomTail, SELECTED_SETUP},
};

use super::{engine::GAIN_SMOOTH_S, resonator::MAX_BLOCK};

const SWITCH_SECONDS: f64 = 0.020;

#[derive(Clone)]
pub(super) struct Room {
    convolver: Convolver<2>,
    kernel_len: usize,
    mono: [f32; MAX_BLOCK],
    wet: [[f32; MAX_BLOCK]; 2],
    tail: usize,
    requested: bool,
    enabled: bool,
    blend: f32,
    ramp_start: f32,
    ramp_pos: usize,
    ramp_len: usize,
    level_db: f32,
    level: f32,
    level_target: f32,
    level_coef: f32,
}

impl fmt::Debug for Room {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Room")
            .field("kernel_len", &self.kernel_len)
            .field("enabled", &self.enabled)
            .field("tail", &self.tail)
            .finish_non_exhaustive()
    }
}

fn shift_kernel(kernel: &[[f64; 2]]) -> Result<&[[f64; 2]], RoomError> {
    let (leading, shifted) = kernel
        .split_at_checked(LATENCY)
        .ok_or(RoomError::InvalidSetup(
            "room kernel shorter than microphone latency",
        ))?;
    if leading.iter().any(|tap| *tap != [0.0; 2]) {
        return Err(RoomError::InvalidSetup(
            "room kernel has signal before microphone latency",
        ));
    }
    Ok(shifted)
}

impl Room {
    pub(super) fn selected(rate: f64, tail: RoomTail) -> Result<Self, Box<dyn Error>> {
        let setup = RoomSetup::parse(SELECTED_SETUP)?;
        Self::new(rate, &setup.octave_wet_kernel_with_tail(rate, tail)?)
    }

    pub(super) fn new(rate: f64, kernel: &[[f64; 2]]) -> Result<Self, Box<dyn Error>> {
        let kernel = shift_kernel(kernel)?;
        let kernel_len = kernel.len();
        let mut convolver = Convolver::prepare(kernel_len, MAX_BLOCK, Partitioning::default())?;
        convolver.set_kernel(kernel)?;
        let ramp_len = (rate * SWITCH_SECONDS).round().max(1.0) as usize;
        Ok(Self {
            convolver,
            kernel_len,
            mono: [0.; MAX_BLOCK],
            wet: [[0.; MAX_BLOCK]; 2],
            tail: 0,
            requested: false,
            enabled: false,
            blend: 0.,
            ramp_start: 0.,
            ramp_pos: ramp_len,
            ramp_len,
            level_db: 0.,
            level: 1.,
            level_target: 1.,
            level_coef: (1. - (-1. / (GAIN_SMOOTH_S * rate)).exp()) as f32,
        })
    }

    pub(super) fn initialize(&mut self, enabled: bool, db: f32) {
        self.set(enabled, db);
        self.enabled = enabled;
        self.blend = f32::from(u8::from(enabled));
        self.ramp_pos = self.ramp_len;
        self.level = self.level_target;
    }

    pub(super) fn set(&mut self, enabled: bool, db: f32) {
        self.requested = enabled;
        // The level is inaudible during bypass and starts at the selected level on enable.
        if self.level_db != db {
            self.level_db = db;
            self.level_target = db_to_gain(db);
        }
    }

    pub(super) fn reset(&mut self) {
        self.convolver.reset();
        self.tail = 0;
    }

    pub(super) fn is_active(&self) -> bool {
        self.tail > 0
    }

    pub(super) fn configuration(&self) -> (bool, usize) {
        (self.enabled, self.kernel_len)
    }

    pub(super) fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if !self.requested && !self.enabled && self.ramp_pos == self.ramp_len {
            return;
        }
        if self.requested != self.enabled {
            // From full bypass the stale history is cleared; during an off ramp the
            // convolver is still fed, so the ramp turns around from the current blend.
            if self.requested && self.blend == 0. {
                self.reset();
                self.level = self.level_target;
            }
            self.enabled = self.requested;
            self.ramp_start = self.blend;
            self.ramp_pos = 0;
        }
        let count = if self.enabled {
            left.len()
        } else {
            left.len().min(self.ramp_len - self.ramp_pos)
        };
        for (left, right) in left[..count]
            .chunks_mut(MAX_BLOCK)
            .zip(right[..count].chunks_mut(MAX_BLOCK))
        {
            self.process_chunk(left, right);
        }
        if !self.enabled && self.ramp_pos == self.ramp_len {
            self.tail = 0;
        }
    }

    fn process_chunk(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len();
        let mono = &mut self.mono[..n];
        for ((x, &l), &r) in mono.iter_mut().zip(left.iter()).zip(right.iter()) {
            *x = ((f64::from(l) + f64::from(r)) * 0.5) as f32;
        }
        self.tail = match mono.iter().rposition(|&x| x != 0.) {
            Some(last) => self.kernel_len.saturating_sub(n - last - 1),
            None => self.tail.saturating_sub(n),
        };
        let [wet_l, wet_r] = &mut self.wet;
        wet_l[..n].fill(0.);
        wet_r[..n].fill(0.);
        self.convolver.process_add(mono, [wet_l, wet_r]);

        let target = f32::from(u8::from(self.enabled));
        for (((l, r), &wl), &wr) in left
            .iter_mut()
            .zip(right)
            .zip(wet_l.iter())
            .zip(wet_r.iter())
        {
            self.level += (self.level_target - self.level) * self.level_coef;
            let gain = self.blend * self.level;
            if gain != 0. {
                *l += gain * wl;
                *r += gain * wr;
            }
            if self.ramp_pos < self.ramp_len {
                self.ramp_pos += 1;
                self.blend = if self.ramp_pos == self.ramp_len {
                    target
                } else {
                    let t = self.ramp_pos as f32 / self.ramp_len as f32;
                    self.ramp_start + (target - self.ramp_start) * t
                };
            }
        }
    }
}

#[cfg(test)]
mod tests;
