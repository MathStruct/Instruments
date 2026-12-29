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

/// Below this rate the bands of the response do not fit; it is then too slow and too low.
const LOWEST_RATE: f64 = 16_000.0;

/// The response with unit energy per ear, kept once computed for the two rates in common use.
fn kernel(rate: f64) -> Result<Kernel, String> {
    static KERNELS: [OnceLock<Result<Kernel, String>>; 2] = [const { OnceLock::new() }; 2];
    match [44_100.0, 48_000.0].iter().position(|&known| known == rate) {
        Some(i) => KERNELS[i].get_or_init(|| compute(rate)).clone(),
        None => compute(rate.max(LOWEST_RATE)),
    }
}

fn compute(rate: f64) -> Result<Kernel, String> {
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
    pub(super) fn new(rate: f64, on: bool, level: f32) -> Result<Self, String> {
        let kernel = kernel(rate)?;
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
        if heard {
            self.tail = self.length + CHUNK;
        }
        if self.tail == 0 {
            self.level = level;
            return;
        }
        self.tail = self.tail.saturating_sub(CHUNK);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn play(room: &mut Room, at: usize, chunks: usize) -> [Vec<f32>; 2] {
        let mut out = [vec![], vec![]];
        for chunk in 0..chunks {
            let mut sound = [[0.0; CHUNK]; 2];
            if chunk == 0 {
                sound[0][at] = 1.0;
                sound[1][at] = 1.0;
            }
            room.process(true, 1.0, &mut sound);
            for (out, sound) in out.iter_mut().zip(&sound) {
                out.extend(sound);
            }
        }
        out.iter_mut().for_each(|out| out[at] = 0.0);
        out
    }

    /// Seconds in which the energy still to come falls from -5 to -25 dB.
    fn decay_s(x: &[f32], rate: f64) -> f64 {
        let mut rest: f64 = x.iter().map(|x| f64::from(*x).powi(2)).sum();
        let whole = rest;
        let mut times = [None; 2];
        for (i, x) in x.iter().enumerate() {
            rest -= f64::from(*x).powi(2);
            for (time, db) in times.iter_mut().zip([-5.0, -25.0]) {
                if time.is_none() && rest < whole * 10f64.powf(db / 10.0) {
                    *time = Some(i as f64 / rate);
                }
            }
        }
        times[1].unwrap() - times[0].unwrap()
    }

    #[test]
    fn the_response_is_as_long_at_every_rate() {
        let measure = |rate: f64| {
            let mut room = Room::new(rate, true, 1.0).unwrap();
            let [x, _] = play(&mut room, 0, (4.0 * rate) as usize / CHUNK);
            let energy: f64 = x.iter().map(|x| f64::from(*x).powi(2)).sum();
            (decay_s(&x, rate), energy)
        };
        let expected = measure(48_000.0);
        // 384 kHz computes at 96 kHz.
        for rate in [32_000.0, 44_100.0, 64_000.0, 96_000.0] {
            let got = measure(rate);
            for (got, expected) in [(got.0, expected.0), (got.1, expected.1)] {
                assert!(
                    (got / expected - 1.0).abs() < 0.12,
                    "{rate}: {got}, not {expected}"
                );
            }
        }
    }

    #[test]
    fn the_whole_response_is_heard_and_a_reset_leaves_nothing() {
        let kernel = kernel(48_000.0).unwrap();
        let mut room = Room::new(48_000.0, true, 1.0).unwrap();
        let at = CHUNK - 1;
        let chunks = kernel.len() / CHUNK + 4;
        let first = play(&mut room, at, chunks);
        assert!(!room.is_active());
        for (side, out) in first.iter().enumerate() {
            for (i, k) in kernel.iter().enumerate().skip(1) {
                assert!((f64::from(out[at + i]) - k[side]).abs() < 1e-6, "{i}");
            }
        }
        assert!(kernel[kernel.len() - CHUNK..].iter().any(|k| k[0] != 0.0));
        room.reset();
        let fresh = play(&mut Room::new(48_000.0, true, 1.0).unwrap(), at, 200);
        let again = play(&mut room, at, 200);
        for (a, b) in again.iter().flatten().zip(fresh.iter().flatten()) {
            assert!((a - b).abs() < 1e-12);
        }
    }
}
