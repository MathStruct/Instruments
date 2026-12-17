//! Optional zero-latency room on the piano's host-rate output.

use std::{error::Error, fmt};

use instruments_convolution::{Convolver, Partitioning};
use instruments_dsp::{
    db_to_gain,
    mic::LATENCY,
    room::{
        RoomError, RoomSetup, RoomTail, SELECTED_SETUP, SELECTED_SSM_SETUP, SsmRoom, SsmRoomSetup,
    },
};

use super::{engine::GAIN_SMOOTH_S, resonator::MAX_BLOCK};

const SWITCH_SECONDS: f64 = 0.020;
// Longer than the longest FDN delay line (56 ms) so single-sample zero crossings cannot reset it.
const QUIET_HOLD_SECONDS: f64 = 0.060;

/// Both room engines, fed by one mono input. Changing the engine moves only the *input* from one
/// to the other over the switch ramp. Both are linear, so the old tail rings out and the sum has
/// no click.
#[derive(Clone)]
pub(super) struct Room {
    convolver: Convolver<2>,
    kernel_len: usize,
    tail: usize,
    ssm: SsmRoom,
    ssm_len: usize,
    ssm_tail: usize,
    quiet_samples: usize,
    quiet_hold: usize,
    mono: [f32; MAX_BLOCK],
    ssm_mono: [f32; MAX_BLOCK],
    wet: [[f32; MAX_BLOCK]; 2],
    /// The engine that receives the input, or will at the end of the ramp.
    use_ssm: bool,
    requested_ssm: bool,
    /// Share of the input that feeds the SSM room.
    split: f32,
    split_start: f32,
    split_pos: usize,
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
    /// Builds both engines. `Ssm` starts on the SSM room, with the full convolution as the other.
    pub(super) fn selected(rate: f64, tail: RoomTail) -> Result<Self, Box<dyn Error>> {
        let ssm = tail == RoomTail::Ssm;
        let tail = if ssm { RoomTail::Full } else { tail };
        let setup = RoomSetup::parse(SELECTED_SETUP)?;
        let mut room = Self::new(rate, &setup.octave_wet_kernel_with_tail(rate, tail)?)?;
        room.set_engine(ssm);
        room.snap_engine();
        Ok(room)
    }

    pub(super) fn new(rate: f64, kernel: &[[f64; 2]]) -> Result<Self, Box<dyn Error>> {
        let kernel = shift_kernel(kernel)?;
        let kernel_len = kernel.len();
        let mut convolver = Convolver::prepare(kernel_len, MAX_BLOCK, Partitioning::default())?;
        convolver.set_kernel(kernel)?;
        let ssm = SsmRoom::new(&SsmRoomSetup::parse(SELECTED_SSM_SETUP)?, rate)?;
        let ramp_len = (rate * SWITCH_SECONDS).round().max(1.0) as usize;
        let quiet_hold = (rate * QUIET_HOLD_SECONDS).round().max(1.0) as usize;
        Ok(Self {
            convolver,
            kernel_len,
            tail: 0,
            ssm_len: ssm.tail_samples(),
            ssm,
            ssm_tail: 0,
            quiet_samples: 0,
            quiet_hold,
            mono: [0.; MAX_BLOCK],
            ssm_mono: [0.; MAX_BLOCK],
            wet: [[0.; MAX_BLOCK]; 2],
            use_ssm: false,
            requested_ssm: false,
            split: 0.,
            split_start: 0.,
            split_pos: ramp_len,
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

    /// Starts at the requested state without a ramp.
    pub(super) fn initialize(&mut self, enabled: bool, db: f32) {
        self.set(enabled, db);
        self.snap_engine();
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

    /// Selects the SSM room or the convolution from the next block on.
    pub(super) fn set_engine(&mut self, ssm: bool) {
        self.requested_ssm = ssm;
    }

    fn snap_engine(&mut self) {
        self.use_ssm = self.requested_ssm;
        self.split = f32::from(u8::from(self.use_ssm));
        self.split_pos = self.ramp_len;
    }

    pub(super) fn is_ssm(&self) -> bool {
        self.requested_ssm
    }

    pub(super) fn reset(&mut self) {
        self.convolver.reset();
        self.tail = 0;
        self.reset_ssm();
        self.snap_engine();
    }

    fn reset_ssm(&mut self) {
        self.ssm.reset();
        self.ssm_tail = 0;
        self.quiet_samples = 0;
    }

    pub(super) fn is_active(&self) -> bool {
        self.tail > 0 || self.ssm_tail > 0
    }

    pub(super) fn configuration(&self) -> (bool, usize) {
        let len = if self.requested_ssm {
            self.ssm_len
        } else {
            self.kernel_len
        };
        (self.enabled, len)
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
        if !self.is_active() {
            // Nothing rings, so there is nothing to fade, and the host may now stop calling.
            self.snap_engine();
        } else if self.requested_ssm != self.use_ssm {
            self.use_ssm = self.requested_ssm;
            self.split_start = self.split;
            self.split_pos = 0;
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
            self.reset_ssm();
        }
    }

    fn process_chunk(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len();
        let mono = &mut self.mono[..n];
        for ((x, &l), &r) in mono.iter_mut().zip(left.iter()).zip(right.iter()) {
            *x = ((f64::from(l) + f64::from(r)) * 0.5) as f32;
        }
        let ssm_mono = &mut self.ssm_mono[..n];
        ssm_mono.fill(0.);
        if self.split_pos < self.ramp_len {
            let target = f32::from(u8::from(self.use_ssm));
            for (x, s) in mono.iter_mut().zip(ssm_mono.iter_mut()) {
                *s = *x * self.split;
                *x -= *s;
                if self.split_pos < self.ramp_len {
                    self.split_pos += 1;
                    self.split = if self.split_pos == self.ramp_len {
                        target
                    } else {
                        let t = self.split_pos as f32 / self.ramp_len as f32;
                        self.split_start + (target - self.split_start) * t
                    };
                }
            }
        } else if self.use_ssm {
            ssm_mono.copy_from_slice(mono);
            mono.fill(0.);
        }
        let [wet_l, wet_r] = &mut self.wet;
        wet_l[..n].fill(0.);
        wet_r[..n].fill(0.);

        let last = mono.iter().rposition(|&x| x != 0.);
        // The selected convolver always runs, the other one only until its tail has rung out.
        if !self.use_ssm || self.tail > 0 || last.is_some() {
            self.convolver.process_add(mono, [wet_l, wet_r]);
            self.tail = match last {
                Some(last) => self.kernel_len.saturating_sub(n - last - 1),
                None => self.tail.saturating_sub(n),
            };
            if self.use_ssm && self.tail == 0 {
                self.convolver.reset();
            }
        }

        let last = ssm_mono.iter().rposition(|&x| x != 0.);
        if self.ssm_tail > 0 || last.is_some() {
            // Measure the SSM room alone: the convolution may still ring in `wet`.
            let mut out = [[0.; MAX_BLOCK]; 2];
            let [l, r] = &mut out;
            self.ssm.process_add(ssm_mono, [&mut l[..n], &mut r[..n]]);
            self.ssm_tail = match last {
                Some(last) => {
                    self.quiet_samples = 0;
                    self.ssm_len.saturating_sub(n - last - 1)
                }
                None => self.ssm_tail.saturating_sub(n),
            };
            if self.ssm_tail == 0 {
                let loud = l[..n].iter().chain(&r[..n]).any(|x| x.abs() > 1e-6);
                self.quiet_samples = if loud { 0 } else { self.quiet_samples + n };
                if self.quiet_samples >= self.quiet_hold {
                    self.ssm.reset();
                    self.quiet_samples = 0;
                } else {
                    self.ssm_tail = 1;
                }
            }
            for (wet, out) in [(wet_l, l), (wet_r, r)] {
                for (wet, out) in wet[..n].iter_mut().zip(out.iter()) {
                    *wet += out;
                }
            }
        }
        let [wet_l, wet_r] = &self.wet;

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
