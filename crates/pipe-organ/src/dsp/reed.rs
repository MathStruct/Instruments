//! Reed pipes: a tongue beating on its shallot, coupled to a conical resonator.
//!
//! The same arithmetic as `reed` in `training/src/organ/PipeOrgan.jl`, at twice the engine's
//! internal rate. The junction of tongue, wind and cone is a quadratic in √Δp, solved in closed
//! form, so there is no iteration that could fail.

use super::lanes::{BUSES, Bus, LANES, Mix, Reads, V, Valves, map};
use crate::model_file::ReedPipe;

/// Longest bore at the oversampled rate. The longest is 2937 (Posaune C, 32.7 Hz).
/// Samples of a delay line at oversampled rates up to 132 kHz: the longest pipe (32.7 Hz) fits.
const RING: usize = 4096;

#[derive(Clone, Copy, Debug, Default)]
struct Coefficients {
    bore: Reads,
    loss: V,
    reflection: V,
    cone: V,
    cone_inverse: V,
    slit: V,
    stiffness: V,
    rest: V,
    damping: V,
    inverse_mass: V,
    contact: V,
    contact_damping: V,
    smoothing: V,
    radiation: V,
    foot: V,
}

/// Eight reed pipes. An unused lane is silent.
#[derive(Clone, Debug)]
pub struct ReedGroup {
    c: Coefficients,
    step: f32,
    mix: [V; BUSES],
    pub(super) valves: Valves,
    pub(super) peak: V,
    foot: V,
    low: V,
    cone: V,
    pressure: V,
    speed: V,
    tongue: V,
    ear: V,
    pos: usize,
    up: Box<[V]>,
}

impl ReedGroup {
    /// `rate` is the oversampled rate the coefficients were calibrated at, in Hz.
    pub fn new(rate: f32) -> Self {
        let zero = [0.0; LANES];
        Self {
            c: Coefficients::default(),
            step: 1.0 / rate,
            mix: [zero; BUSES],
            valves: Valves::default(),
            peak: zero,
            foot: zero,
            low: zero,
            cone: zero,
            pressure: zero,
            speed: zero,
            tongue: zero,
            ear: zero,
            pos: 0,
            up: vec![zero; RING].into(),
        }
    }

    /// `scale` (a power of two) makes the delay line longer, for high rates. Allocates.
    pub(super) fn set_rate(&mut self, rate: f32, scale: usize) {
        self.step = 1.0 / rate;
        self.up = vec![[0.0; LANES]; RING * scale].into();
        self.pos = 0;
    }

    /// The longest bore the line holds, in samples.
    pub fn longest(&self) -> f64 {
        (self.up.len() - 4) as f64
    }

    pub fn set(&mut self, l: usize, p: &ReedPipe, mix: Mix) {
        let longest = self.longest();
        let c = &mut self.c;
        c.bore.set(l, p.bore.clamp(1.0, longest));
        c.loss[l] = (1.0 - p.loop_pole) as f32;
        c.reflection[l] = p.reflection as f32;
        c.cone[l] = p.cone as f32;
        c.cone_inverse[l] = (1.0 / (1.0 + p.cone)) as f32;
        c.slit[l] = p.slit as f32;
        c.stiffness[l] = p.stiffness as f32;
        c.rest[l] = p.rest as f32;
        c.damping[l] = p.damping as f32;
        c.inverse_mass[l] = p.inverse_mass as f32;
        c.contact[l] = (p.contact * p.stiffness) as f32;
        c.contact_damping[l] = (1.8 * p.stiffness.sqrt()) as f32;
        c.smoothing[l] = (p.smoothing * p.smoothing) as f32;
        c.radiation[l] = p.radiation as f32;
        c.foot[l] = p.foot_coef as f32;
        for (bus, gain) in self.mix.iter_mut().zip(mix) {
            bus[l] = gain;
        }
    }

    /// Empties a lane, its tongue at rest.
    pub fn clear(&mut self, l: usize) {
        for slot in self.up.iter_mut() {
            slot[l] = 0.0;
        }
        for state in [
            &mut self.foot,
            &mut self.low,
            &mut self.cone,
            &mut self.pressure,
            &mut self.speed,
            &mut self.ear,
            &mut self.peak,
        ] {
            state[l] = 0.0;
        }
        self.tongue[l] = self.c.rest[l];
        self.mute(l);
    }

    /// Takes a lane off every bus. Its state stays, and decays unheard.
    pub(super) fn mute(&mut self, l: usize) {
        for bus in &mut self.mix {
            bus[l] = 0.0;
        }
        self.valves.clear(l);
    }

    pub(super) fn subnormals(&self) -> usize {
        let states = [
            &self.foot,
            &self.low,
            &self.cone,
            &self.pressure,
            &self.speed,
            &self.ear,
        ];
        let all = states.into_iter().chain(self.up.iter()).flatten();
        all.filter(|x| x.is_subnormal()).count()
    }

    pub fn valve(&mut self, l: usize, open: bool, samples: f32) {
        self.valves.move_to(l, open, samples);
    }

    /// Puts the tongue of a cleared lane at its rest, after [`Self::set`].
    pub fn settle(&mut self, l: usize) {
        self.tongue[l] = self.c.rest[l];
    }

    /// Adds `N` samples at the oversampled rate to `bus`.
    #[inline(always)]
    pub fn render<const N: usize>(&mut self, wind: &V, bus: &mut Bus<N>) {
        let c = &self.c;
        let h = self.step;
        let mut peak: V = [0.0; LANES];
        for i in 0..N {
            let pos = self.pos;
            self.valves.step();
            self.foot =
                map(|l| self.foot[l] + c.foot[l] * (wind[l] * self.valves.open[l] - self.foot[l]));
            let end = c.bore.read(&self.up, pos);
            self.low = map(|l| self.low[l] + c.loss[l] * (end[l] - self.low[l]));
            let down = map(|l| c.reflection[l] * self.low[l]);
            let delta = map(|l| {
                let x = self.tongue[l];
                let open = 0.5 * (x + (x * x + c.smoothing[l]).sqrt());
                let mouth = 2.0 * down[l] - self.cone[l] - c.cone[l] * self.pressure[l];
                let d = self.foot[l] - mouth * c.cone_inverse[l];
                let a = c.slit[l] * open * c.cone_inverse[l];
                let four = 4.0 * d.abs();
                let s = 0.5 * four / (a + (a * a + four).sqrt() + 1e-12);
                (s * s).copysign(d)
            });
            let pressure = map(|l| self.foot[l] - delta[l]);
            self.cone = map(|l| self.cone[l] + c.cone[l] * (pressure[l] + self.pressure[l]));
            self.pressure = pressure;
            self.up[pos] = map(|l| pressure[l] - down[l]);
            let force = map(|l| {
                let (x, v) = (self.tongue[l], self.speed[l]);
                let free = -delta[l] * c.inverse_mass[l]
                    - c.stiffness[l] * (x - c.rest[l])
                    - c.damping[l] * v;
                let stop = c.contact[l] * x + c.contact_damping[l] * v;
                free - if x < 0.0 { stop } else { 0.0 }
            });
            self.speed = map(|l| self.speed[l] + h * force[l]);
            self.tongue = map(|l| self.tongue[l] + h * self.speed[l]);
            let ear = map(|l| end[l] - down[l]);
            let out = map(|l| c.radiation[l] * (ear[l] - self.ear[l]));
            self.ear = ear;
            peak = map(|l| peak[l].max(out[l].abs()));
            for (bus, gain) in bus.iter_mut().zip(&self.mix) {
                let sum = &mut bus[i];
                *sum = map(|l| sum[l] + gain[l] * out[l]);
            }
            self.pos = (pos + 1) & (self.up.len() - 1);
        }
        self.peak = peak;
    }
}
