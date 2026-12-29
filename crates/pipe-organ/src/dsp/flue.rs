//! Flue pipes: a jet of air sweeping across the mouth of a tube, eight pipes at a time.
//!
//! The same arithmetic as `flue` in `training/src/organ/PipeOrgan.jl`; the golden vectors of the
//! model hold both together. In short: the wave in the bore (`up`) moves the air in the mouth,
//! that motion travels along the jet and grows, the labium cuts the jet (tanh), and the change
//! of the flow into the pipe drives the wave. The vortex loss at the mouth limits the amplitude.
//! It is solved exactly in each sample, and it can only take energy out.

use super::lanes::{BUSES, Bus, LANES, Mix, Reads, V, Valves, map, tanh, weights};
use crate::model_file::FluePipe;

/// Longest bore and jet delay, in samples. The longest bore is 735 (subbass C, 32.7 Hz).
/// Samples of a delay line at rates up to 66 kHz: the longest pipe (32.7 Hz) fits.
const RING: usize = 1024;
const AIR_DENSITY: f32 = crate::model_file::AIR_DENSITY as f32;

#[derive(Clone, Copy, Debug, Default)]
struct Coefficients {
    bore: Reads,
    reach: Reads,
    loss: V,
    reflection: V,
    travel: V,
    jet: V,
    edge: V,
    gain: V,
    half_inverse: V,
    offset: V,
    flow: V,
    drive: V,
    admittance: V,
    impedance: V,
    vortex: V,
    top: V,
    radiation: V,
    noise: V,
    foot: V,
}

/// Eight flue pipes. An unused lane is silent.
#[derive(Clone, Debug)]
pub struct FlueGroup {
    c: Coefficients,
    mix: [V; BUSES],
    pub(super) valves: Valves,
    /// Largest output of the last call, per lane, in Pa.
    pub(super) peak: V,
    foot: V,
    low: V,
    jet_low: [V; 2],
    flow: V,
    ear: V,
    hiss: V,
    seed: [u32; LANES],
    pos: usize,
    up: Box<[V]>,
    jet: Box<[V]>,
}

impl Default for FlueGroup {
    fn default() -> Self {
        let zero = [0.0; LANES];
        Self {
            c: Coefficients::default(),
            mix: [zero; BUSES],
            valves: Valves::default(),
            peak: zero,
            foot: zero,
            low: zero,
            jet_low: [zero; 2],
            flow: zero,
            ear: zero,
            hiss: zero,
            seed: [1; LANES],
            pos: 0,
            up: vec![zero; RING].into(),
            jet: vec![zero; RING].into(),
        }
    }
}

impl FlueGroup {
    /// Makes the delay lines `scale` (a power of two) times as long, for high rates. Allocates.
    pub(super) fn set_length(&mut self, scale: usize) {
        self.up = vec![[0.0; LANES]; RING * scale].into();
        self.jet = self.up.clone();
        self.pos = 0;
    }

    /// The longest bore the lines hold, in samples.
    pub fn longest(&self) -> f64 {
        (self.up.len() - 4) as f64
    }

    /// Sets a lane's coefficients, also while it sounds.
    pub fn set(&mut self, l: usize, p: &FluePipe, noise: f32, mix: Mix) {
        let longest = self.longest();
        let c = &mut self.c;
        c.bore.set(l, p.bore.clamp(1.0, longest));
        c.reach.set(l, p.top_reach.clamp(1.0, longest));
        c.loss[l] = (1.0 - p.loop_pole) as f32;
        c.reflection[l] = p.reflection as f32;
        c.travel[l] = p.jet_travel as f32;
        c.jet[l] = p.jet_coef as f32;
        c.edge[l] = p.edge_coef as f32;
        c.gain[l] = p.jet_gain as f32;
        c.half_inverse[l] = (1.0 / p.jet_half) as f32;
        c.offset[l] = p.offset as f32;
        c.flow[l] = p.jet_flow as f32;
        c.drive[l] = p.drive as f32;
        c.admittance[l] = p.admittance as f32;
        c.impedance[l] = (1.0 / p.admittance) as f32;
        c.vortex[l] = (4.0 * p.admittance * p.vortex) as f32;
        c.top[l] = p.top_gain as f32;
        c.radiation[l] = p.radiation as f32;
        c.noise[l] = p.noise as f32 * noise;
        c.foot[l] = p.foot_coef as f32;
        for (bus, gain) in self.mix.iter_mut().zip(mix) {
            bus[l] = gain;
        }
    }

    /// Empties a lane, silent until [`Self::set`]. `seed` starts its breath noise.
    pub fn clear(&mut self, l: usize, seed: u32) {
        for slot in self.up.iter_mut().chain(self.jet.iter_mut()) {
            slot[l] = 0.0;
        }
        let [first, second] = &mut self.jet_low;
        for state in [
            &mut self.foot,
            &mut self.low,
            first,
            second,
            &mut self.flow,
            &mut self.ear,
            &mut self.hiss,
            &mut self.peak,
        ] {
            state[l] = 0.0;
        }
        self.valves.clear(l);
        self.seed[l] = seed;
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
            &self.jet_low[0],
            &self.jet_low[1],
            &self.flow,
            &self.ear,
        ];
        let all = states.into_iter().chain(self.up.iter()).flatten();
        all.filter(|x| x.is_subnormal()).count()
    }

    pub fn valve(&mut self, l: usize, open: bool, samples: f32) {
        self.valves.move_to(l, open, samples);
    }

    /// Adds `N` samples to `bus`. `wind` is each pipe's chest pressure in Pa.
    #[inline(always)]
    pub fn render<const N: usize>(&mut self, wind: &V, bus: &mut Bus<N>) {
        let c = &self.c;
        let length = self.jet.len();
        let mask = length - 1;
        let longest = (length - 4) as f32;
        let mut peak: V = [0.0; LANES];
        for i in 0..N {
            let pos = self.pos;
            self.valves.step();
            self.foot =
                map(|l| self.foot[l] + c.foot[l] * (wind[l] * self.valves.open[l] - self.foot[l]));
            let speed = map(|l| (2.0 / AIR_DENSITY * self.foot[l].max(0.0)).sqrt());
            let bore = c.bore.read(&self.up, pos);
            self.low = map(|l| self.low[l] + c.loss[l] * (bore[l] - self.low[l]));
            let down = map(|l| c.reflection[l] * self.low[l]);

            // the jet: its delay follows its speed
            let delay = map(|l| (c.travel[l] / (speed[l] + 1e-3)).clamp(1.0, longest));
            self.jet[pos] = [0.0; LANES]; // read at a delay below 2, as in the reference
            let mut taps = [[0.0; LANES]; 4];
            let mut fraction = [0.0; LANES];
            for l in 0..LANES {
                let whole = delay[l] as usize;
                fraction[l] = delay[l] - whole as f32;
                let at = pos + length + 1 - whole;
                for (j, tap) in taps.iter_mut().enumerate() {
                    tap[l] = self.jet[(at - j) & mask][l];
                }
            }
            let arriving = map(|l| {
                let w = weights(fraction[l]);
                taps[0][l] * w[0] + taps[1][l] * w[1] + taps[2][l] * w[2] + taps[3][l] * w[3]
            });
            for seed in &mut self.seed {
                *seed = seed.wrapping_mul(0x0019_660d).wrapping_add(0x3c6e_f35f);
            }
            let white = map(|l| self.seed[l] as i32 as f32 * (1.0 / 2_147_483_648.0));
            self.hiss = map(|l| self.hiss[l] + 0.3 * (white[l] - self.hiss[l]));
            let follow = map(|l| (c.jet[l] * speed[l]).min(0.98));
            let blur = map(|l| (c.edge[l] * speed[l]).min(0.98));
            self.jet_low[0] = map(|l| {
                let input = c.gain[l] * arriving[l] + c.noise[l] * self.hiss[l];
                self.jet_low[0][l] + follow[l] * (input - self.jet_low[0][l])
            });
            self.jet_low[1] =
                map(|l| self.jet_low[1][l] + follow[l] * (self.jet_low[0][l] - self.jet_low[1][l]));
            // The drive is the flow's change. Taken from the filter's increment, not from two
            // nearly equal flows, which f32 would round to
            // 5e-3 of the peak within 1500 samples in the bass.
            let change = map(|l| {
                let cut = tanh(self.jet_low[1][l] * c.half_inverse[l] - c.offset[l]);
                blur[l] * (c.flow[l] * speed[l] * (1.0 + cut) - self.flow[l])
            });
            self.flow = map(|l| self.flow[l] + change[l]);
            let drive = map(|l| c.drive[l] * change[l]);

            // the mouth: pressure, inertia-free admittance and the vortex loss, solved exactly
            let velocity = map(|l| {
                let x = c.admittance[l] * (drive[l] - 2.0 * down[l]);
                2.0 * x / (1.0 + (1.0 + c.vortex[l] * x.abs()).sqrt())
            });
            self.up[pos] = map(|l| velocity[l] * c.impedance[l] + down[l]);
            self.jet[pos] = velocity;
            let top = c.reach.read(&self.up, pos);
            let ear = map(|l| c.top[l] * top[l] - velocity[l]);
            let out = map(|l| c.radiation[l] * (ear[l] - self.ear[l]));
            self.ear = ear;
            peak = map(|l| peak[l].max(out[l].abs()));
            for (bus, gain) in bus.iter_mut().zip(&self.mix) {
                let sum = &mut bus[i];
                *sum = map(|l| sum[l] + gain[l] * out[l]);
            }
            self.pos = (pos + 1) & mask;
        }
        self.peak = peak;
    }
}
