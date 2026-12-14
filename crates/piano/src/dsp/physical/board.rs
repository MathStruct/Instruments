//! Stereo soundboard convolution. Construction and kernel resampling run off the audio thread.

use std::sync::Arc;

use instruments_convolution::{Convolver, Partitioning};
use instruments_dsp::resample::resample_impulse;
use rtrb::{Consumer, Producer, RingBuffer};

use crate::dsp::quality::EngineRateCap;

use super::super::resonator::MAX_BLOCK;

#[derive(Debug, Clone, PartialEq)]
pub(in crate::dsp) struct BoardResponse {
    pub rate: f64,
    pub taps: Vec<[f64; 2]>,
}

impl BoardResponse {
    pub(in crate::dsp) fn from_model(model: &crate::model_file::PianoModelV8) -> Option<Self> {
        let (spec, ir) = model
            .manifest()
            .board_response
            .zip(model.board_response())?;
        let (frames, _) = ir.data().as_chunks::<2>();
        Some(Self {
            rate: f64::from(spec.rate_hz),
            taps: frames.iter().map(|frame| frame.map(f64::from)).collect(),
        })
    }

    fn prepare(&self, rate: f64) -> BoardConvolution {
        let taps = resample_impulse(&self.taps, self.rate, rate);
        let mut convolver = Convolver::prepare(taps.len(), MAX_BLOCK, Partitioning::default())
            .expect("validated nonempty board response and fixed partitioning");
        convolver
            .set_kernel(&taps)
            .expect("prepared for this kernel");
        BoardConvolution {
            convolver,
            len: taps.len(),
            remaining: 0,
        }
    }
}

const RATE_SLOTS: usize = EngineRateCap::MAX_FACTOR + 1;

fn rate_slot(factor: usize, oversample: usize) -> usize {
    if oversample == 2 {
        debug_assert_eq!(factor, 1);
        EngineRateCap::MAX_FACTOR
    } else {
        factor.wrapping_sub(1)
    }
}

fn slot_rate(host_rate: f64, slot: usize) -> f64 {
    if slot == EngineRateCap::MAX_FACTOR {
        host_rate * 2.0
    } else {
        host_rate / (slot + 1) as f64
    }
}

type RateEntry = (usize, BoardConvolution);

/// The engine keeps one convolver for each requested rate at this host rate. The worker
/// delivers each missing entry once, before publishing any coefficients that use it.
#[derive(Debug, Default)]
pub(super) struct BoardConvolutions {
    host_rate: f64,
    slots: [Option<BoardConvolution>; RATE_SLOTS],
    incoming: Option<Consumer<RateEntry>>,
}

impl Clone for BoardConvolutions {
    fn clone(&self) -> Self {
        Self {
            host_rate: self.host_rate,
            slots: self.slots.clone(),
            incoming: None,
        }
    }
}

impl BoardConvolutions {
    pub(super) fn receive(&mut self) {
        if let Some(incoming) = &mut self.incoming {
            while let Ok((index, convolver)) = incoming.pop() {
                debug_assert!(self.slots[index].is_none());
                self.slots[index] = Some(convolver);
            }
        }
    }

    pub(super) fn prepare(
        &mut self,
        response: &BoardResponse,
        host_rate: f64,
        factor: usize,
        oversample: usize,
    ) {
        self.receive();
        self.incoming = None;
        if self.host_rate != host_rate {
            // Different host rates may still use the same engine rate.
            let mut old = std::mem::take(&mut self.slots);
            for (index, slot) in self.slots.iter_mut().enumerate() {
                let rate = slot_rate(host_rate, index);
                if let Some(i) = (0..old.len()).find(|i| slot_rate(self.host_rate, *i) == rate) {
                    *slot = old[i].take();
                }
            }
            self.host_rate = host_rate;
        }
        let index = rate_slot(factor, oversample);
        self.slots[index].get_or_insert_with(|| response.prepare(slot_rate(host_rate, index)));
    }

    pub(super) fn worker(&mut self, response: Arc<BoardResponse>) -> BoardConvolutionWorker {
        let (outgoing, incoming) = RingBuffer::new(self.slots.len());
        self.incoming = Some(incoming);
        BoardConvolutionWorker {
            outgoing,
            ready: std::array::from_fn(|i| self.slots[i].is_some()),
            response,
        }
    }

    pub(super) fn at(&mut self, factor: usize, oversample: usize) -> Option<&mut BoardConvolution> {
        self.slots.get_mut(rate_slot(factor, oversample))?.as_mut()
    }
}

pub(in crate::dsp) struct BoardConvolutionWorker {
    outgoing: Producer<RateEntry>,
    ready: [bool; RATE_SLOTS],
    response: Arc<BoardResponse>,
}

impl BoardConvolutionWorker {
    pub(in crate::dsp) fn prepare(&mut self, rate: f64, factor: usize, oversample: usize) {
        let index = rate_slot(factor, oversample);
        if !self.ready[index] {
            let convolver = self.response.prepare(rate);
            self.outgoing
                .push((index, convolver))
                .expect("one delivery per empty rate slot");
            self.ready[index] = true;
        }
    }
}

#[derive(Clone)]
pub(super) struct BoardConvolution {
    convolver: Convolver<2>,
    len: usize,
    remaining: usize,
}

impl std::fmt::Debug for BoardConvolution {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BoardConvolution")
            .field("len", &self.len)
            .field("remaining", &self.remaining)
            .finish_non_exhaustive()
    }
}

impl BoardConvolution {
    pub(super) fn reset(&mut self) {
        self.convolver.reset();
        self.remaining = 0;
    }

    pub(super) fn process(&mut self, force: &[f32], left: &mut [f32], right: &mut [f32]) -> bool {
        let last = force.iter().rposition(|&x| x != 0.0);
        if last.is_none() && self.remaining == 0 {
            return false;
        }
        self.convolver.process_add(force, [left, right]);
        self.remaining = match last {
            Some(i) => self.len.saturating_sub(force.len() - i),
            None => self.remaining.saturating_sub(force.len()),
        };
        if self.remaining == 0 {
            self.reset();
        }
        self.remaining > 0
    }
}

/// Renders the model's feed-forward board at the supplied rate, including the direct tap.
/// An impulse is supplied to both feeds, as for a transverse force with phantoms disabled.
/// Decays are observed for at most 10 seconds, including undamped modes.
pub fn feed_forward_board_ir(board: &super::SoundboardData, rate: f64) -> Vec<[f32; 2]> {
    use pulp::{Arch, Simd, WithSimd};
    use std::hash::DefaultHasher;

    use super::{coeffs::FfBank, kernel::ff_board_block_simd};

    struct Render<'a> {
        bank: &'a FfBank,
        direct: [f64; 2],
        frames: usize,
    }

    impl WithSimd for Render<'_> {
        type Output = Vec<[f32; 2]>;

        fn with_simd<S: Simd>(self, simd: S) -> Self::Output {
            let mut u = vec![0.0; self.bank.len];
            let mut p = vec![0.0; self.bank.len];
            let mut force = [0.0; MAX_BLOCK];
            force[0] = 1.0;
            let mut taps = Vec::with_capacity(self.frames);
            for start in (0..self.frames).step_by(MAX_BLOCK) {
                let mut l = [0.0; MAX_BLOCK];
                let mut r = [0.0; MAX_BLOCK];
                if start == 0 {
                    [l[0], r[0]] = self.direct.map(|x| x as f32);
                }
                let n = (self.frames - start).min(MAX_BLOCK);
                ff_board_block_simd(
                    simd,
                    self.bank,
                    &mut u,
                    &mut p,
                    [&force[..n], &force[..n]],
                    &mut l[..n],
                    &mut r[..n],
                );
                taps.extend(l.into_iter().zip(r).take(n).map(|(l, r)| [l, r]));
                force[0] = 0.0;
            }
            taps
        }
    }

    let coeff = super::coeffs::board_coeffs(
        board,
        crate::dsp::Board::FeedForward,
        rate,
        f64::INFINITY,
        &mut DefaultHasher::new(),
    );
    // Look for the final threshold crossing after observing up to 180 dB of decay.
    let decay = board
        .modes
        .iter()
        .map(|m| m.sigma)
        .fold(f64::INFINITY, f64::min);
    let len = (((21.0 / decay).min(10.0) * rate).ceil() as usize).max(1);
    let mut taps = Arch::new().dispatch(Render {
        bank: &coeff.ff,
        direct: coeff.direct_gain,
        frames: len,
    });
    let amplitude = |t: &[f32; 2]| t[0].abs().max(t[1].abs());
    let peak = taps.iter().map(amplitude).fold(0.0, f32::max);
    let threshold = peak * 10_f32.powf(-90.0 / 20.0);
    taps.truncate(
        taps.iter()
            .rposition(|t| amplitude(t) > threshold)
            .map_or(1, |i| i + 1),
    );
    taps
}
