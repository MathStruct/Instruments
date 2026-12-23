//! Keys, busbars, drawbars and percussion (Hammond organ 04–06, 11): from wheel wires to the
//! signals of the two manuals and the pedals.

use crate::contacts::{Contact, Edge, Stroke};
use crate::generator::{Generator, Wave};
use crate::model::*;
use crate::{CHUNK, Rng, Smooth, one_pole};

/// Upper manual, lower manual, then the two pedal busbars.
const BUSES: usize = 2 * DRAWBARS + 2;
const KEYS: usize = 2 * MANUAL_KEYS + PEDAL_KEYS;
const TOP: usize = DRAWBARS - 1;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Percussion {
    pub on: bool,
    pub soft: bool,
    pub fast: bool,
    pub third: bool,
}

#[derive(Clone, Copy, Default)]
struct Key {
    contacts: [Contact; DRAWBARS],
    down: bool,
    /// Some contact is closed or moving.
    live: bool,
}

pub struct Console {
    edge: Edge,
    rng: Rng,
    seed: u64,
    keys: Box<[Key; KEYS]>,
    /// Where each contact touches in the key's travel, `0.0..=1.0`: fixed for one instrument.
    travel: Box<[[f32; DRAWBARS]; KEYS]>,
    drawbars: [Smooth; BUSES],
    percussion: Percussion,
    charge: f32,
    decay: [f32; 2],
    recharge: f32,
    level: [Smooth; 2],
    duck: Smooth,
    click: f32,
    now: u64,
}

/// What the console sends on, before the vibrato.
pub struct Signals {
    pub upper: Wave,
    pub lower: Wave,
    pub pedals: Wave,
    /// Joins after the vibrato.
    pub percussion: Wave,
}

/// First key, number of contacts and first busbar of a key's keyboard.
fn keyboard(key: usize) -> (usize, usize, usize) {
    match key {
        k if k < MANUAL_KEYS => (0, DRAWBARS, 0),
        k if k < 2 * MANUAL_KEYS => (MANUAL_KEYS, DRAWBARS, DRAWBARS),
        _ => (2 * MANUAL_KEYS, 2, 2 * DRAWBARS),
    }
}

impl Console {
    pub fn new(sample_rate: f64, seed: u64) -> Self {
        let mut rng = Rng(seed ^ 0xc0_7ac7);
        // The busbars' adjustment, common to a manual, plus each spring's own bend.
        let bars: [f32; DRAWBARS] = core::array::from_fn(|_| rng.unit());
        let mut travel = Box::new([[0.0; DRAWBARS]; KEYS]);
        for key in travel.iter_mut() {
            for (t, bar) in key.iter_mut().zip(bars) {
                *t = 0.6 * bar + 0.4 * rng.unit();
            }
        }
        let decay = |tau: f64| (-1.0 / (tau * sample_rate)).exp() as f32;
        Self {
            edge: Edge::new(sample_rate),
            rng: Rng(seed),
            seed,
            keys: Box::new([Key::default(); KEYS]),
            travel,
            drawbars: [Smooth::new(0.0, 0.004, sample_rate); BUSES],
            percussion: Percussion {
                on: false,
                soft: false,
                fast: true,
                third: true,
            },
            charge: PERCUSSION_FAST_LEVEL,
            decay: [decay(PERCUSSION_TAU_SLOW), decay(PERCUSSION_TAU_FAST)],
            recharge: one_pole(PERCUSSION_RECHARGE, sample_rate),
            level: [Smooth::new(0.0, 0.004, sample_rate); 2],
            duck: Smooth::new(1.0, 0.004, sample_rate),
            click: 1.0,
            now: 0,
        }
    }

    pub fn reset(&mut self) {
        self.keys.fill(Key::default());
        self.rng = Rng(self.seed);
        self.charge = if self.percussion.fast {
            PERCUSSION_FAST_LEVEL
        } else {
            1.0
        };
        self.now = 0;
        self.drawbars.iter_mut().for_each(Smooth::snap);
        self.level.iter_mut().for_each(Smooth::snap);
        self.duck.snap();
    }

    pub fn manual_key(manual: Manual, key: u8) -> Option<usize> {
        let base = if manual == Manual::Upper {
            0
        } else {
            MANUAL_KEYS
        };
        (usize::from(key) < MANUAL_KEYS).then(|| base + usize::from(key))
    }

    pub fn pedal_key(key: u8) -> Option<usize> {
        (usize::from(key) < PEDAL_KEYS).then(|| 2 * MANUAL_KEYS + usize::from(key))
    }

    /// Moves a key. `speed` in `0.0..=1.0` is the key's speed: it sets only how far apart the
    /// contacts touch, never the level.
    pub fn throw(&mut self, key: usize, down: bool, speed: f32) {
        if self.keys[key].down == down {
            return;
        }
        let (_, count, _) = keyboard(key);
        // 1.5 ms for a fast key to 9 ms for a slow one (estimate).
        let slow = 1.0 - speed.clamp(0.0, 1.0);
        let spread = 0.0015 + 0.0075 * slow * slow;
        let k = &mut self.keys[key];
        k.down = down;
        k.live = true;
        for (c, at) in k.contacts[..count].iter_mut().zip(self.travel[key]) {
            let at = if down { at } else { 1.0 - at };
            let bounces = if self.click > 0.0 {
                // A release bounces less.
                (self.rng.bits() % if down { 4 } else { 2 }) as u8
            } else {
                0
            };
            let stroke = Stroke {
                delay: spread * (0.85 * at + 0.15 * self.rng.unit()),
                click: self.click,
                bounces,
            };
            c.throw(self.now, down, stroke, &self.edge, &mut self.rng);
        }
    }

    pub fn all_up(&mut self) {
        for key in 0..KEYS {
            self.throw(key, false, 1.0);
        }
    }

    pub fn set_drawbar(&mut self, manual: Manual, index: usize, position: f32) {
        if index < DRAWBARS {
            let base = if manual == Manual::Upper { 0 } else { DRAWBARS };
            self.drawbars[base + index].target = drawbar_gain(position);
        }
    }

    pub fn set_pedal_drawbar(&mut self, index: usize, position: f32) {
        if index < 2 {
            self.drawbars[2 * DRAWBARS + index].target = drawbar_gain(position);
        }
    }

    pub fn set_click(&mut self, amount: f32) {
        self.click = amount.clamp(0.0, 1.0);
    }

    pub fn set_percussion(&mut self, p: Percussion) {
        self.percussion = p;
        let level = match (p.on, p.soft) {
            (false, _) => 0.0,
            (true, false) => PERCUSSION_NORMAL,
            (true, true) => PERCUSSION_SOFT,
        };
        self.level[0].target = if p.third { 0.0 } else { level };
        self.level[1].target = if p.third { level } else { 0.0 };
        self.duck.target = if p.on && !p.soft {
            PERCUSSION_DUCK
        } else {
            1.0
        };
    }

    pub fn is_active(&self) -> bool {
        self.keys.iter().any(|k| k.live)
    }

    /// Renders `n` samples and moves on.
    pub fn render(&mut self, generator: &mut Generator, n: usize, out: &mut Signals) {
        let mut current = [[0.0f32; CHUNK]; BUSES];
        let mut load = [[BUS_LOAD; CHUNK]; BUSES];
        let mut used = [false; BUSES];
        let mut wire = [0.0; CHUNK];
        let mut g = [0.0; CHUNK];
        for (index, key) in self.keys.iter_mut().enumerate() {
            if !key.live {
                continue;
            }
            let (first, count, bus0) = keyboard(index);
            let note = index - first;
            key.live = false;
            for (c, contact) in key.contacts[..count].iter_mut().enumerate() {
                match contact.settled() {
                    Some(false) => continue,
                    Some(true) => g[..n].fill(1.0),
                    None => contact.render(self.now, &self.edge, &mut g[..n]),
                }
                key.live = true;
                let bus = bus0 + c;
                used[bus] = true;
                for (l, g) in load[bus][..n].iter_mut().zip(&g) {
                    *l += g;
                }
                let mut add = |wheel: u8, weight: f32| {
                    generator.wire(wheel, n, &mut wire);
                    for ((i, g), e) in current[bus][..n].iter_mut().zip(&g).zip(&wire) {
                        *i += weight * g * e;
                    }
                };
                if bus0 == 2 * DRAWBARS {
                    for (wheel, weight) in pedal_wheels(note).into_iter().zip(PEDAL_MIX[c]) {
                        if let Some(wheel) = wheel {
                            add(wheel, weight);
                        }
                    }
                } else {
                    add(wheel_for(note, c), 1.0);
                }
            }
        }

        // Millman's theorem per busbar, scaled so that a single contact passes its wheel at 1.
        for bus in 0..BUSES {
            if used[bus] {
                for (i, l) in current[bus][..n].iter_mut().zip(&load[bus]) {
                    *i *= (BUS_LOAD + 1.0) / l;
                }
            }
        }

        let decay = self.decay[usize::from(self.percussion.fast)];
        let full = if self.percussion.fast {
            PERCUSSION_FAST_LEVEL
        } else {
            1.0
        };
        for k in 0..n {
            let mut sums = [0.0f32; 3];
            for (bus, gain) in self.drawbars.iter_mut().enumerate() {
                let mut gain = gain.next();
                if bus == TOP && self.percussion.on {
                    gain = 0.0; // its busbar keys the percussion
                }
                sums[bus / DRAWBARS] += gain * current[bus][k];
            }
            // The 1′ contacts of the upper manual discharge the envelope; it recharges only when
            // all of them are open.
            if load[TOP][k] > BUS_LOAD + 0.5 {
                self.charge *= decay;
            } else {
                self.charge += (full - self.charge) * self.recharge;
            }
            let second = self.level[0].next() * current[Footage::F4 as usize][k];
            let third = self.level[1].next() * current[Footage::F2_2_3 as usize][k];
            out.upper[k] = self.duck.next() * sums[0];
            out.percussion[k] = self.charge * (second + third);
            out.lower[k] = sums[1];
            out.pedals[k] = sums[2];
        }
        self.now += n as u64;
    }
}
