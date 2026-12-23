//! The room: a synthetic church-like reverberation, convolved with the organ's sound.

use std::sync::{Arc, OnceLock};

use instruments_convolution::{Convolver, Partitioning};
use instruments_dsp::mic::LATENCY;
use instruments_dsp::room::{LateParams, LateResponse};

use super::lanes::CHUNK;

/// Reverberation time in s per octave band from 63 Hz to 8 kHz. Estimates: a small stone church;
/// the treble falls off through the absorption of the air.
const DECAY_S: [f64; 8] = [3.0, 3.0, 2.9, 2.7, 2.5, 2.1, 1.5, 0.9];
/// First reflections arrive this long after the direct sound, and build up over the fade.
const ONSET_S: f64 = 0.018;
const FADE_S: f64 = 0.040;
const SWITCH_S: f32 = 0.05;

type Kernel = Arc<Vec<[f64; 2]>>;

fn inverse_softplus(y: f64) -> f64 {
    y + (-(-y).exp_m1()).ln()
}

/// The response with unit energy per ear, computed once per calibrated rate.
fn kernel(rate_index: usize, rate: f64) -> Result<Kernel, String> {
    static KERNELS: [OnceLock<Result<Kernel, String>>; 2] = [const { OnceLock::new() }; 2];
    KERNELS[rate_index]
        .get_or_init(|| {
            let params = LateParams {
                seed: 33,
                u_w: inverse_softplus(1.0),
                u_0: inverse_softplus(ONSET_S),
                u_decay: DECAY_S.map(|t| inverse_softplus(t - 0.05)),
                // The bass band is 3 dB down, the top 4 dB: neither booms nor hisses.
                v_level: [-3.0, 0.0, 0.0, 0.0, 0.0, -1.5, -4.0].map(|db: f64| (db / 12.0).atanh()),
                u_f: Some(inverse_softplus(FADE_S - 0.002)),
            };
            let response = LateResponse::compute(&params, rate).map_err(|e| e.to_string())?;
            Ok(Arc::new(response.samples()[LATENCY..].to_vec()))
        })
        .clone()
}

pub(super) struct Room {
    convolver: Convolver<2>,
    length: usize,
    /// Samples the reverberation can still sound after the last input.
    tail: usize,
    send: f32,
    level: f32,
    smooth: f32,
}

impl std::fmt::Debug for Room {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Room")
            .field("tail", &self.tail)
            .finish_non_exhaustive()
    }
}

impl Room {
    /// Call off the audio thread.
    pub(super) fn new(rate_index: usize, rate: f64, on: bool, level: f32) -> Result<Self, String> {
        let kernel = kernel(rate_index, rate)?;
        let mut convolver = Convolver::prepare(kernel.len(), CHUNK, Partitioning::default())
            .map_err(|e| e.to_string())?;
        convolver.set_kernel(&kernel).map_err(|e| e.to_string())?;
        Ok(Self {
            convolver,
            length: kernel.len(),
            tail: 0,
            send: f32::from(u8::from(on)),
            level,
            smooth: 1.0 - (-1.0 / (rate as f32 * SWITCH_S)).exp(),
        })
    }

    pub(super) fn reset(&mut self) {
        if self.tail > 0 {
            self.convolver.reset();
            self.tail = 0;
        }
    }

    pub(super) fn is_active(&self) -> bool {
        self.tail > 0
    }

    /// Adds the reverberation of `sound` to it. Switching off lets the tail ring out.
    pub(super) fn process(&mut self, on: bool, level: f32, sound: &mut [[f32; CHUNK]; 2]) {
        let target = f32::from(u8::from(on));
        let mut mono = [0.0; CHUNK];
        let mut heard = false;
        for (i, m) in mono.iter_mut().enumerate() {
            self.send += self.smooth * (target - self.send);
            if (self.send - target).abs() < 1e-5 {
                self.send = target;
            }
            *m = 0.5 * self.send * (sound[0][i] + sound[1][i]);
            heard |= *m != 0.0;
        }
        self.tail = if heard {
            self.length
        } else {
            self.tail.saturating_sub(CHUNK)
        };
        if self.tail == 0 {
            self.level = level;
            return;
        }
        let mut wet = [[0.0; CHUNK]; 2];
        let [l, r] = &mut wet;
        self.convolver.process_add(&mono, [l, r]);
        for i in 0..CHUNK {
            self.level += self.smooth * (level - self.level);
            for (x, w) in sound.iter_mut().zip(&wet) {
                x[i] += self.level * w[i];
            }
        }
    }
}
