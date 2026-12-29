//! The engine of the struck bars, Tine Piano and Reed Piano (E-011): a [`Processor`] that plays a
//! [`BarModel`] as the direct signal, without amplifier and tremolo.
//!
//! Each key has its own state for good; there are no voices to steal. Per key: a half-sine push of
//! the hammer, the bar's modes in exact steps, the pickup's curve at the tip's place times the
//! tip's speed (the time derivative of the flux, as in the reference). The keys' sum passes the
//! model's linear stages and, below 88.2 kHz, one decimator from twice the rate (E-006).
//!
//! What depends on pedal or tuning is a handful of numbers per sounding key. The audio thread
//! computes them itself, so there is no worker and nothing to exchange.

use core::f64::consts::LN_2;

use instruments_dsp::{DenormalGuard, Event, Processor, half_band::HalfBand};

use crate::model_file::BarModel;

mod group;
mod mode;
mod stages;

use group::{Group, LANES, MODES, Pickup};
use mode::{Oscillator, Pulse};
use stages::Chain;

/// Steps between two looks at which keys still sound. Counted from the start and not from each
/// block, so that the output does not depend on the host's blocks.
const TICK: usize = 64;
/// From this host rate up the pickups are computed at the host's rate, below it at twice that.
const FULL_RATE: f64 = 88_200.0;
/// Modes from here up are left out, in shares of the computing rate.
const LIMIT: f64 = 0.45;
/// The same for a mode that sounds already: its motion is exact up to half the rate.
const HELD_LIMIT: f64 = 0.49;
/// The same at [`Quality::Low`], in Hz (Spec 006, requirement 3).
const LOW_LIMIT: f64 = 12_000.0;
/// A key whose signal stays below this is silent (-140 dB of full scale).
const SILENT: f32 = 1e-7;
/// The gain's way to a new value, s.
const GAIN_TIME: f64 = 0.01;
/// Sustain travel at which the dampers begin to lift and are fully lifted, as the piano's.
const HALF_PEDAL: [f32; 2] = [0.35, 0.65];
/// Largest output gain, +60 dB.
const LOUDEST: f32 = 1000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quality {
    /// The host's rate always, without modes above 12 kHz: cheaper, with some aliases.
    Low,
    #[default]
    High,
}

#[derive(Debug, Clone)]
struct Key {
    /// The modes at the present tuning and rate.
    modes: [Oscillator; MODES],
    /// Frequency over the model's.
    ratio: f64,
    held: bool,
    /// The sostenuto pedal holds the damper up.
    caught: bool,
    /// The bar moves, or the hammer touches it.
    active: bool,
    /// Decay by the damper that the group's steps hold (1/s).
    damped: f64,
}

/// Plays a [`BarModel`]. Silent until [`Processor::prepare`].
#[derive(Debug)]
pub struct BarEngine {
    model: BarModel,
    quality: Quality,
    /// Computing rate, Hz, and its samples per sample of the host.
    rate: f64,
    factor: usize,
    keys: Vec<Key>,
    groups: Vec<Group>,
    pulses: Vec<Option<Pulse<MODES>>>,
    chain: Chain,
    decimator: HalfBand,
    arch: pulp::Arch,
    /// Steps since the last look, below [`TICK`].
    clock: usize,
    /// Steps for which the filters still sound after the last key.
    tail: u64,
    /// What the pedal leaves of the dampers, 0 to 1.
    rest: f64,
    sostenuto: bool,
    /// Pedal, tuning or key up may have changed a sounding key's motion.
    stale: bool,
    gain: f32,
    target: f32,
    glide: f32,
}

impl BarEngine {
    pub fn new(model: BarModel) -> Self {
        let n = model.bars.len();
        let mut groups = vec![Group::new(); n.div_ceil(LANES)];
        for (k, b) in model.bars.iter().enumerate() {
            groups[k / LANES].fit(
                k % LANES,
                &Pickup {
                    rest: b.rest,
                    width: b.width,
                    width_far: b.width_far,
                    gain: b.gain,
                },
            );
        }
        let key = Key {
            modes: [Oscillator::default(); MODES],
            ratio: 1.0,
            held: false,
            caught: false,
            active: false,
            damped: 0.0,
        };
        Self {
            model,
            quality: Quality::default(),
            rate: 0.0,
            factor: 1,
            keys: vec![key; n],
            groups,
            pulses: vec![None; n],
            chain: Chain::default(),
            decimator: HalfBand::new(),
            arch: pulp::Arch::new(),
            clock: 0,
            tail: 0,
            rest: 1.0,
            sostenuto: false,
            stale: false,
            gain: 1.0,
            target: 1.0,
            glide: 1.0,
        }
    }

    pub fn model(&self) -> &BarModel {
        &self.model
    }

    /// Takes effect at the next [`Processor::prepare`].
    pub fn set_quality(&mut self, quality: Quality) {
        self.quality = quality;
    }

    /// Delay of the output, in samples of the host.
    pub fn latency_samples(&self) -> u32 {
        if self.factor == 2 {
            HalfBand::DOWN_DELAY
        } else {
            0
        }
    }

    /// Whether the key of MIDI key `midi` is down.
    pub fn held(&self, midi: u8) -> bool {
        self.index(midi).is_some_and(|k| self.keys[k].held)
    }

    /// Whether the bar of MIDI key `midi` moves.
    pub fn sounds(&self, midi: u8) -> bool {
        self.index(midi).is_some_and(|k| self.keys[k].active)
    }

    /// Whether the bar of MIDI key `midi` can ring on, wholly or partly, with its key up and the
    /// pedals as they are now.
    pub fn rings_released(&self, midi: u8) -> bool {
        self.index(midi).is_some_and(|k| {
            self.keys[k].caught || self.rest < 1.0 || self.model.bars[k].damper_rate == 0.0
        })
    }

    /// Stops the bar of MIDI key `midi` at once and lets its key go. The pedals stay.
    pub fn choke(&mut self, midi: u8) {
        let Some(k) = self.index(midi) else {
            return;
        };
        let key = &mut self.keys[k];
        (key.held, key.caught) = (false, false);
        if key.active {
            key.active = false;
            self.pulses[k] = None;
            self.groups[k / LANES].clear(k % LANES);
            // What it fed into the filters dies away.
            self.tail = self.chain.tail + 64;
        }
    }

    /// Keys that sound.
    pub fn active_keys(&self) -> usize {
        self.keys.iter().filter(|k| k.active).count()
    }

    /// Whether the sostenuto pedal holds the damper of MIDI key `midi`.
    pub fn caught(&self, midi: u8) -> bool {
        self.index(midi).is_some_and(|k| self.keys[k].caught)
    }

    /// Jumps to a linear output gain.
    pub fn set_gain(&mut self, gain: f32) {
        if gain.is_finite() {
            self.target = gain.clamp(-LOUDEST, LOUDEST);
            self.gain = self.target;
        }
    }

    /// Moves MIDI key `midi` by `cents` from the model's own pitch, at most two octaves. A sounding
    /// note glides there at once, without a click. For the audio thread too.
    pub fn tune(&mut self, midi: u8, cents: f64) {
        let Some(k) = self.index(midi).filter(|_| cents.is_finite()) else {
            return;
        };
        let ratio = (cents.clamp(-2400.0, 2400.0) / 1200.0 * LN_2).exp();
        if ratio != self.keys[k].ratio {
            self.keys[k].ratio = ratio;
            self.revoice(k);
            if let Some(pulse) = &mut self.pulses[k] {
                pulse.retune(&self.keys[k].modes);
            }
            self.stale |= self.keys[k].active;
            self.keys[k].damped = f64::NAN; // so that the steps are computed anew
        }
    }

    fn index(&self, midi: u8) -> Option<usize> {
        self.model.manifest.keys.index(midi)
    }

    /// The modes of key `k` at a new tuning. While it sounds, the modes that its strike has set in
    /// motion stay and no other joins them: a mode that crossed the limit would leave with a jump
    /// and could not come back.
    fn revoice(&mut self, k: usize) {
        if !self.keys[k].active {
            return self.voice(k);
        }
        let limit = HELD_LIMIT * self.rate;
        let ratio = self.keys[k].ratio;
        for (to, m) in self.keys[k].modes.iter_mut().zip(&self.model.bars[k].modes) {
            if to.w != 0.0 {
                // A mode that the last strike left out of its push stays out of it.
                *to = Oscillator::new(m.freq_hz * ratio, m.t60_s, to.amp, limit);
            }
        }
    }

    /// The modes of key `k` for a new strike at its tuning. A mode that still moves goes on past the
    /// limit, but the hammer no longer pushes it there, so that it dies away.
    fn voice(&mut self, k: usize) {
        let mut limit = LIMIT * self.rate;
        if self.quality == Quality::Low {
            limit = limit.min(LOW_LIMIT);
        }
        let ratio = self.keys[k].ratio;
        let sounds = self.keys[k].active;
        for (to, m) in self.keys[k].modes.iter_mut().zip(&self.model.bars[k].modes) {
            let hz = m.freq_hz * ratio;
            *to = if sounds && to.w != 0.0 && hz >= limit {
                Oscillator::new(hz, m.t60_s, 0.0, HELD_LIMIT * self.rate)
            } else {
                Oscillator::new(hz, m.t60_s, m.amp, limit)
            };
        }
    }

    /// Brings the steps of key `k` in line with its damper and tuning.
    fn follow(&mut self, k: usize) {
        let key = &mut self.keys[k];
        let lifted = key.held || key.caught || self.pulses[k].is_some();
        let damped = if lifted {
            0.0
        } else {
            self.rest * self.model.bars[k].damper_rate
        };
        if damped != key.damped {
            key.damped = damped;
            let used = self.model.manifest.max_modes;
            for (m, mode) in key.modes.iter().enumerate().take(used) {
                let step = mode.step(damped, 1.0 / self.rate);
                self.groups[k / LANES].set(k % LANES, m, mode, step);
            }
        }
    }

    fn strike(&mut self, k: usize, velocity: f32) {
        if self.rate == 0.0 || !velocity.is_finite() {
            return;
        }
        self.keys[k].held = true;
        if self.model.bars[k].gain == 0.0 {
            return;
        }
        let velocity = (f64::from(velocity) * 127.0).min(127.0);
        let (impulse, contact) = self.model.strike(k, velocity);
        self.voice(k);
        self.keys[k].damped = f64::NAN; // so that the steps are computed anew
        // The hammer is one body: a strike while it still touches ends the earlier push.
        let dt = 1.0 / self.rate;
        self.pulses[k] = Some(Pulse::new(&self.keys[k].modes, impulse, contact, dt));
        self.keys[k].active = true;
        self.follow(k);
    }

    /// The next `out.len()` samples at the computing rate; no longer than to the next look.
    fn compute(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        let modes = self.model.manifest.max_modes;
        let (rate, rest) = (self.rate, self.rest);
        let Self {
            model,
            keys,
            groups,
            pulses,
            arch,
            ..
        } = self;
        arch.dispatch(
            #[inline(always)]
            || {
                let lanes = keys
                    .chunks_mut(LANES)
                    .zip(pulses.chunks_mut(LANES))
                    .zip(model.bars.chunks(LANES));
                for (group, ((keys, pulses), bars)) in groups.iter_mut().zip(lanes) {
                    if pulses.iter().any(Option::is_some) {
                        group.run_driven(modes, out, pulses, |group, l| {
                            let key = &mut keys[l];
                            let damped = rest * bars[l].damper_rate;
                            if key.held || key.caught || damped == 0.0 {
                                return;
                            }
                            // Key up before the hammer had left: the damper lands with this step's end, at
                            // most one step after the hammer has left.
                            key.damped = damped;
                            for (m, mode) in key.modes.iter().enumerate().take(modes) {
                                group.set(l, m, mode, mode.step(damped, 1.0 / rate));
                            }
                        });
                    } else if keys.iter().any(|k| k.active) {
                        group.run(modes, out);
                    }
                }
            },
        );
    }

    /// Lets keys go that have died away.
    fn look(&mut self) {
        let mut fed = false;
        let silent = SILENT / self.gain.abs().max(self.target.abs()).max(1.0);
        for k in 0..self.keys.len() {
            if !self.keys[k].active {
                continue;
            }
            fed = true;
            let (group, l) = (&mut self.groups[k / LANES], k % LANES);
            if self.pulses[k].is_none() && group.bound(l) < silent {
                group.clear(l);
                self.keys[k].active = false;
            }
        }
        // The last key has fed the filters until now.
        if fed {
            self.tail = self.chain.tail + 64;
        } else if self.tail > 0 {
            self.tail = self.tail.saturating_sub(TICK as u64);
            if self.tail == 0 {
                self.chain.clear();
                self.decimator.clear();
            }
        }
    }

    fn silence(&mut self) {
        for (k, key) in self.keys.iter_mut().enumerate() {
            key.active = false;
            self.groups[k / LANES].clear(k % LANES);
        }
        self.pulses.fill(None);
        self.chain.clear();
        self.decimator.clear();
        self.tail = 0;
    }

    fn pedal(&mut self, travel: f32) {
        let [from, to] = HALF_PEDAL;
        self.rest = f64::from(1.0 - ((travel - from) / (to - from)).clamp(0.0, 1.0));
        self.stale = true;
    }
}

impl Processor for BarEngine {
    fn prepare(&mut self, sample_rate: f64, _max_block: usize) {
        self.factor = if sample_rate < FULL_RATE && self.quality != Quality::Low {
            2
        } else {
            1
        };
        self.rate = sample_rate * self.factor as f64;
        self.chain = Chain::new(&self.model.manifest.stages, self.rate);
        self.glide = (1.0 - (-1.0 / (GAIN_TIME * sample_rate)).exp()) as f32;
        for k in 0..self.keys.len() {
            self.voice(k);
        }
        self.reset();
    }

    fn reset(&mut self) {
        self.silence();
        for key in &mut self.keys {
            key.held = false;
            key.caught = false;
            key.damped = f64::NAN;
        }
        self.clock = 0;
        self.rest = 1.0;
        self.sostenuto = false;
        self.stale = false;
        self.gain = self.target;
    }

    /// The soft pedal is ignored: neither instrument has one.
    fn event(&mut self, event: Event) {
        match event {
            Event::NoteOn { key, velocity } if velocity > 0.0 => {
                if let Some(k) = self.index(key) {
                    self.strike(k, velocity);
                }
            }
            // A note-on without velocity is a note-off, as in MIDI; one with NaN is nothing.
            Event::NoteOn { velocity, .. } if velocity.is_nan() => {}
            Event::NoteOff { key } | Event::NoteOn { key, .. } => {
                if let Some(k) = self.index(key) {
                    self.keys[k].held = false;
                    self.stale = true;
                }
            }
            Event::Sustain(travel) => {
                if travel.is_finite() {
                    self.pedal(travel);
                }
            }
            Event::Sostenuto(down) => {
                if down != self.sostenuto {
                    self.sostenuto = down;
                    for key in &mut self.keys {
                        key.caught = down && key.held;
                    }
                    self.stale = true;
                }
            }
            Event::Soft(_) => {}
            Event::AllNotesOff => self.reset(),
            Event::Gain(gain) => {
                if gain.is_finite() {
                    self.target = gain.clamp(-LOUDEST, LOUDEST);
                }
            }
        }
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let _guard = DenormalGuard::new();
        if self.stale {
            self.stale = false;
            for k in 0..self.keys.len() {
                if self.keys[k].active {
                    self.follow(k);
                }
            }
        }
        let mut done = 0;
        let mut buffer = [0.0; TICK];
        while done < left.len() && self.rate > 0.0 {
            let n = ((TICK - self.clock) / self.factor).min(left.len() - done);
            let out = &mut left[done..done + n];
            if self.is_active() {
                let block = &mut buffer[..n * self.factor];
                self.compute(block);
                self.chain.process(block);
                if self.factor == 2 {
                    for (o, x) in out.iter_mut().zip(block.as_chunks::<2>().0) {
                        *o = self.decimator.down(*x);
                    }
                } else {
                    out.copy_from_slice(block);
                }
            } else {
                out.fill(0.0);
            }
            for o in out {
                self.gain += self.glide * (self.target - self.gain);
                *o *= self.gain;
            }
            done += n;
            self.clock += n * self.factor;
            if self.clock == TICK {
                self.clock = 0;
                self.look();
            }
        }
        left[done..].fill(0.0);
        right.copy_from_slice(left);
    }

    fn is_active(&self) -> bool {
        self.tail > 0 || self.keys.iter().any(|k| k.active)
    }
}
