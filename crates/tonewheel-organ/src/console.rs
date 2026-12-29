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

/// What the preset keys of a manual connect to its busbars.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Preset {
    /// The adjust key: the drawbars.
    Drawbars,
    /// Nothing: the manual is silent.
    Cancel,
    /// One of the nine fixed ones, see [`PRESETS`].
    Fixed(u8),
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
    keys: Vec<Key>,
    /// Where each contact touches in the key's travel, `0.0..=1.0`: fixed for one instrument.
    travel: Box<[[f32; DRAWBARS]; KEYS]>,
    /// Conductance of each manual contact, in units of the busbars' load.
    wires: Box<[[f32; DRAWBARS]; MANUAL_KEYS]>,
    drawbars: [Smooth; BUSES],
    /// The tablets.
    percussion: Percussion,
    /// Where the drawbars of the manuals stand, and the preset key that is down instead.
    positions: [f32; 2 * DRAWBARS],
    presets: [Preset; 2],
    charge: f32,
    decay: [f32; 2],
    recharge: f32,
    level: [Smooth; 2],
    duck: Smooth,
    click: f32,
    /// Factors on the spread of the contacts, their bounce and the chance of a rebound.
    spread: f32,
    bounce: f32,
    rebound: f32,
    /// How many contacts are bad, and which: a contact is when its draw is below.
    bad: f32,
    draws: Box<[[f32; DRAWBARS]; KEYS]>,
    /// For what bad contacts do, so that good ones never change.
    bad_rng: Rng,
    bus_load: f32,
    percussion_level: f32,
    percussion_duck: f32,
    now: u64,
    sample_rate: f64,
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

/// What a busbar passes on, relative to one closed contact, at the conductance `load` (that of the
/// bar alone is `rest`). The contacts' band-limited edges swing below zero, a conductance cannot.
fn divider(rest: f32, load: f32) -> f32 {
    (rest + 1.0) / load.max(rest)
}

impl Console {
    pub fn new(sample_rate: f64, seed: u64) -> Self {
        let mut rng = Rng(seed ^ 0xc0_7ac7);
        let mut travel = Box::new([[0.0; DRAWBARS]; KEYS]);
        for (key, travel) in travel.iter_mut().enumerate() {
            let mut order = CONTACT_ORDER;
            if (MANUAL_KEYS..2 * MANUAL_KEYS).contains(&key) {
                order.swap(LOWER_FIRST, DRAWBARS - 1);
            }
            for (t, at) in travel.iter_mut().zip(order) {
                // The first and the last contact are the same on every key.
                *t = if key >= 2 * MANUAL_KEYS {
                    rng.unit() // The pedals were not measured.
                } else if at > 0.0 && at < 1.0 {
                    (at + CONTACT_SCATTER * rng.signed()).clamp(0.01, 0.99)
                } else {
                    at
                };
            }
        }
        let mut bad_rng = Rng(seed ^ 0xbad);
        let mut draws = Box::new([[0.0; DRAWBARS]; KEYS]);
        for draw in draws.iter_mut().flatten() {
            *draw = bad_rng.unit();
        }
        let mut s = Self {
            edge: Edge::new(sample_rate),
            rng: Rng(seed),
            seed,
            keys: vec![Key::default(); KEYS],
            travel,
            wires: Box::new([[1.0; DRAWBARS]; MANUAL_KEYS]),
            drawbars: [Smooth::new(0.0, 0.004, sample_rate); BUSES],
            percussion: Percussion {
                on: false,
                soft: false,
                fast: true,
                third: true,
            },
            positions: [0.0; 2 * DRAWBARS],
            presets: [Preset::Drawbars; 2],
            charge: PERCUSSION_FAST_LEVEL,
            decay: [1.0; 2],
            recharge: one_pole(PERCUSSION_RECHARGE, sample_rate),
            level: [Smooth::new(0.0, 0.004, sample_rate); 2],
            duck: Smooth::new(1.0, 0.004, sample_rate),
            click: 1.0,
            spread: 1.0,
            bounce: 1.0,
            rebound: 1.0,
            bad: 0.0,
            draws,
            bad_rng,
            bus_load: BUS_LOAD,
            percussion_level: 1.0,
            percussion_duck: PERCUSSION_DUCK,
            now: 0,
            sample_rate,
        };
        s.set_percussion_length(1.0);
        s.set_taper(1.0);
        s
    }

    pub fn reset(&mut self) {
        self.keys.fill(Key::default());
        self.rng = Rng(self.seed);
        self.bad_rng = Rng(self.seed ^ 0xbad);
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

    /// Moves a key. `speed` in `0.0..=1.0` is the key's speed: it sets how far apart the
    /// contacts touch and how they bounce, never the level.
    pub fn throw(&mut self, key: usize, down: bool, speed: f32) {
        if self.keys[key].down == down {
            return;
        }
        let (_, count, _) = keyboard(key);
        let v = key_speed(speed);
        let spread = self.spread * CONTACT_RANGE_M / v;
        // The keybed throws the white keys of the manuals back.
        let white = key < 2 * MANUAL_KEYS && !matches!(key % MANUAL_KEYS % 12, 1 | 3 | 6 | 8 | 10);
        let chance = if down && white {
            late_chance(v)
        } else {
            [0.0; 2]
        };
        let bed = CONTACT_TO_BED_M / v;
        let k = &mut self.keys[key];
        k.down = down;
        k.live = true;
        for (i, (c, at)) in k.contacts[..count]
            .iter_mut()
            .zip(self.travel[key])
            .enumerate()
        {
            let at = if down { at } else { 1.0 - at };
            let scatter = 1.0 + BOUNCE_SCATTER * self.rng.signed();
            let inner = (2..DRAWBARS - 2).contains(&i);
            let stroke = Stroke {
                delay: spread * at,
                click: self.click,
                // A release was not measured; that it bounces a quarter as long is an estimate.
                bounce: self.bounce * bounce_s(v) * scatter * if down { 1.0 } else { 0.25 },
                late: (self.rng.unit() < self.rebound * chance[usize::from(inner)])
                    .then(|| bed + 0.004 * self.rng.unit()),
            };
            let stroke = if down && self.draws[key][i] < self.bad {
                if self.bad_rng.unit() < BAD_MISSES {
                    continue;
                }
                Stroke {
                    delay: stroke.delay + BAD_LATE_S * self.bad_rng.unit(),
                    bounce: BAD_BOUNCE * stroke.bounce,
                    ..stroke
                }
            } else {
                stroke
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
            self.positions[base + index] = position;
            self.set_buses();
        }
    }

    /// Presses a preset key. The percussion belongs to the drawbars of the upper manual.
    pub fn set_preset(&mut self, manual: Manual, preset: Preset) {
        self.presets[usize::from(manual != Manual::Upper)] = preset;
        self.set_percussion(self.percussion);
    }

    fn set_buses(&mut self) {
        let percussive = self.percussive();
        for (bus, (drawbar, position)) in self.drawbars.iter_mut().zip(self.positions).enumerate() {
            let (manual, index) = (bus / DRAWBARS, bus % DRAWBARS);
            if bus == TOP && percussive {
                drawbar.target = 0.0; // its busbar keys the percussion
                continue;
            }
            drawbar.target = drawbar_gain(match self.presets[manual] {
                Preset::Drawbars => position,
                Preset::Cancel => 0.0,
                Preset::Fixed(key) => PRESETS[manual]
                    .get(usize::from(key))
                    .map_or(0.0, |(bars, _)| bars[index].into()),
            });
        }
    }

    /// Whether the percussion plays, and with it takes the contacts of the highest drawbar.
    fn percussive(&self) -> bool {
        self.percussion.on && self.presets[0] == Preset::Drawbars
    }

    pub fn set_pedal_drawbar(&mut self, index: usize, position: f32) {
        if index < 2 {
            self.drawbars[2 * DRAWBARS + index].target = drawbar_gain(position);
        }
    }

    /// `0.0` no bad contacts, `1.0` many.
    pub fn set_wear(&mut self, wear: f32) {
        self.bad = BAD_CONTACTS * wear;
    }

    pub fn set_click(&mut self, amount: f32) {
        self.click = amount.clamp(0.0, 1.0);
    }

    /// Factor on the time between the contacts of a key.
    pub fn set_spread(&mut self, factor: f32) {
        self.spread = factor;
    }

    /// Exponent on the differences between the contacts' wires.
    pub fn set_taper(&mut self, factor: f32) {
        for (key, wires) in self.wires.iter_mut().enumerate() {
            for (drawbar, wire) in wires.iter_mut().enumerate() {
                *wire = contact_conductance(key, drawbar).powf(factor);
            }
        }
    }

    pub fn set_bounce(&mut self, factor: f32) {
        self.bounce = factor;
    }

    pub fn set_rebound(&mut self, factor: f32) {
        self.rebound = factor;
    }

    /// In units of one contact's conductance.
    pub fn set_bus_load(&mut self, load: f32) {
        self.bus_load = load;
    }

    pub fn set_percussion_length(&mut self, factor: f32) {
        self.decay = [PERCUSSION_TAU_SLOW, PERCUSSION_TAU_FAST]
            .map(|tau| (-1.0 / (f64::from(factor) * tau * self.sample_rate)).exp() as f32);
    }

    pub fn set_percussion_level(&mut self, factor: f32) {
        self.percussion_level = factor;
        self.set_percussion(self.percussion);
    }

    /// Gain of the drawbars while the percussion is on at normal volume.
    pub fn set_percussion_duck(&mut self, gain: f32) {
        self.percussion_duck = gain;
        self.set_percussion(self.percussion);
    }

    pub fn set_percussion(&mut self, p: Percussion) {
        self.percussion = p;
        self.set_buses();
        let on = self.percussive();
        let level = match (on, p.soft) {
            (false, _) => 0.0,
            (true, false) => PERCUSSION_NORMAL,
            (true, true) => PERCUSSION_SOFT,
        } * self.percussion_level;
        self.level[0].target = if p.third { 0.0 } else { level };
        self.level[1].target = if p.third { level } else { 0.0 };
        self.duck.target = if on && !p.soft {
            self.percussion_duck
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
        let mut load = [[self.bus_load; CHUNK]; BUSES];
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
                if first < 2 * MANUAL_KEYS {
                    let wire = self.wires[note][c];
                    g[..n].iter_mut().for_each(|g| *g *= wire);
                }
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

        // Millman's theorem per busbar, scaled so that a single contact of 24 ohms passes its
        // wheel at 1.
        for bus in 0..BUSES {
            if used[bus] {
                for (i, l) in current[bus][..n].iter_mut().zip(&load[bus]) {
                    *i *= divider(self.bus_load, *l);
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
                sums[bus / DRAWBARS] += gain.next() * current[bus][k];
            }
            // The 1′ contacts of the upper manual discharge the envelope; it recharges only when
            // all of them are open.
            // One closed contact has a conductance of 0.28 or more.
            if load[TOP][k] > self.bus_load + 0.2 {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edges_of_many_contacts_never_turn_a_busbar_over() {
        // -3.2 was measured with a wide spread of the contacts.
        for load in [-3.2, -0.1, 0.0, 1e-9, 1.0] {
            assert_eq!(divider(2.0, load), 1.5, "{load}");
        }
        assert_eq!(divider(2.0, 3.0), 1.0);
    }
}
