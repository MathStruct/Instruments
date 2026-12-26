//! The whole organ: events, and the chain from the generator to the microphones.

use crate::console::{Console, Percussion, Preset, Signals};
use crate::generator::{Generator, sine};
use crate::model::{COAST_FRICTION, COAST_S, Manual, START_ABOVE, START_S};
use crate::preamp::Preamp;
use crate::rotary::{RotarySpeaker, Speed};
use crate::scanner::{Scanner, Vibrato};
use crate::settings::Setting;
use crate::valve::Amplifiers;
use crate::{CHUNK, Rng, Smooth};
use instruments_dsp::DenormalGuard;

/// One wheel at drawbar 8, in units where the preamp starts to saturate at about 1.
const WHEEL_LEVEL: f32 = 0.1;
/// Output at *gain* 1: full organ with both amplifiers saturated peaks near 1.
const OUTPUT: f32 = 0.4;
/// Hum at full *noise*, −60 dB in the same units. M. Michalzik measured a B-3 at its preamplifier's
/// output, pedal down: 13 to 24 mV of noise, as he repaired it, against 2.5 V from one 8′ drawbar at
/// 262 Hz. *Noise* from 0.4 to 0.8 gives that; closing the pedal took only 8.5 dB off it.
const HUM: f32 = 0.001;

/// Samples between two steps of the shaft's speed while it changes.
const STEP: usize = 32;

/// The motors and the shaft that turns all wheels and the scanner.
struct Shaft {
    on: bool,
    /// Speed relative to the synchronous one.
    ratio: f64,
    /// The level the pickups give: from the speed before the last step to the present one in the
    /// course of a step.
    level: [f32; 2],
    moving: bool,
    /// Samples since the last step.
    tick: usize,
    /// Factor on the times.
    time: f64,
    /// Steps per second.
    rate: f64,
}

impl Shaft {
    fn switch(&mut self, on: bool) {
        self.moving |= on != self.on;
        self.on = on;
    }

    fn step(&mut self) {
        let part = |tau: f64| 1.0 - (-1.0 / (tau * self.time * self.rate)).exp();
        if self.on {
            // An exponential that reaches 1 after START_S.
            let tau = START_S / ((1.0 + START_ABOVE) / START_ABOVE).ln();
            self.ratio += (1.0 + START_ABOVE - self.ratio) * part(tau);
            if self.ratio >= 1.0 {
                self.settle();
            }
        } else {
            self.ratio -= (self.ratio + COAST_FRICTION) * part(COAST_S);
            if self.ratio <= 0.0 {
                self.settle();
            }
        }
        self.level[1] = self.ratio as f32;
    }

    fn settle(&mut self) {
        self.ratio = f64::from(u8::from(self.on));
        self.level[1] = self.ratio as f32;
        self.moving = false;
    }
}

/// Everything a player or a host can do. Values must be finite; outside their range they
/// are clamped. Unknown keys and drawbars are ignored.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// `key` 0 is the lowest C. `speed` (`0.0..=1.0`) moves the contacts apart, not the level.
    KeyDown {
        manual: Manual,
        key: u8,
        speed: f32,
    },
    KeyUp {
        manual: Manual,
        key: u8,
    },
    PedalDown {
        key: u8,
    },
    PedalUp {
        key: u8,
    },
    /// Lets go of every key, with its release click.
    AllUp,
    /// `position` `0.0..=8.0`.
    Drawbar {
        manual: Manual,
        index: u8,
        position: f32,
    },
    /// Presses a preset key, which takes the place of the drawbars.
    Preset {
        manual: Manual,
        preset: Preset,
    },
    PedalDrawbar {
        index: u8,
        position: f32,
    },
    Percussion {
        on: bool,
        soft: bool,
        fast: bool,
        third: bool,
    },
    Vibrato(Vibrato),
    VibratoOn {
        manual: Manual,
        on: bool,
    },
    /// `0.0` closed to `1.0` open.
    Expression(f32),
    /// `0.0` clean to `1.0`.
    Drive(f32),
    /// `0.0` none to `1.0` as sharp as the contacts are.
    Click(f32),
    /// `0.0` freshly serviced to `1.0` worn: leakage.
    Age(f32),
    /// Hum and hiss, `0.0` off to `1.0`.
    Noise(f32),
    /// Pitch of the whole organ (the shaft's speed) in cents, ±200.
    Tune(f32),
    /// The motor. A new organ runs. Off, all wheels run down together, and the voltage they induce
    /// falls with their speed.
    Motor(bool),
    RotarySpeed(Speed),
    RotaryOn(bool),
    /// `-1.0` drum only to `1.0` horn only.
    RotaryBalance(f32),
    /// Microphones to the rotor's axis in metres, `0.3..=1.5`.
    MicDistance(f32),
    /// `0.0` both in front to `1.0` on opposite sides.
    MicSpread(f32),
    /// Linear output gain.
    Gain(f32),
    /// A value to experiment with. Meant for trying out, not for playing: those that do not glide
    /// take effect at once and can click under a held chord.
    Set(Setting, f32),
}

pub struct TonewheelOrgan {
    seed: u64,
    generator: Generator,
    console: Console,
    signals: Signals,
    scanner: Scanner,
    vibrato: [Smooth; 2],
    preamp: Preamp,
    amplifiers: Amplifiers,
    rotary: RotarySpeaker,
    noise: Smooth,
    noise_rng: Rng,
    hum: u32,
    hum_step: u32,
    gain: Smooth,
    shaft: Shaft,
    /// Speed of the tuning alone.
    tune: f64,
    sample_rate: f64,
    /// Samples since the last sound went into the chain.
    quiet: u64,
}

impl TonewheelOrgan {
    /// `sample_rate` in hertz, at least 22 050. `seed` picks one instrument: its wheels, leaks and
    /// contacts. The same seed gives the same render.
    pub fn new(sample_rate: f64, seed: u64) -> Self {
        assert!(sample_rate >= 22_050.0, "sample rate too low");
        let mut s = Self {
            seed,
            generator: Generator::new(sample_rate, seed),
            console: Console::new(sample_rate, seed),
            signals: Signals {
                upper: [0.0; CHUNK],
                lower: [0.0; CHUNK],
                pedals: [0.0; CHUNK],
                percussion: [0.0; CHUNK],
            },
            scanner: Scanner::new(sample_rate),
            vibrato: [Smooth::new(0.0, 0.005, sample_rate); 2],
            preamp: Preamp::new(sample_rate),
            amplifiers: Amplifiers::new(sample_rate),
            rotary: RotarySpeaker::new(sample_rate),
            noise: Smooth::new(0.3, 0.02, sample_rate),
            noise_rng: Rng(!seed),
            hum: 0,
            hum_step: 0,
            gain: Smooth::new(1.0, 0.02, sample_rate),
            shaft: Shaft {
                on: true,
                ratio: 1.0,
                level: [1.0; 2],
                moving: false,
                tick: 0,
                time: 1.0,
                rate: sample_rate / STEP as f64,
            },
            tune: 1.0,
            sample_rate,
            quiet: u64::MAX,
        };
        for (index, position) in [8.0, 8.0, 8.0].into_iter().enumerate() {
            s.console.set_drawbar(Manual::Upper, index, position);
        }
        for (index, position) in [8.0, 0.0, 8.0].into_iter().enumerate() {
            s.console.set_drawbar(Manual::Lower, index, position);
        }
        s.console.set_pedal_drawbar(0, 6.0);
        s.console.set_pedal_drawbar(1, 4.0);
        s.generator.set_leakage(0.3);
        s.set_tune(0.0);
        s.reset();
        s
    }

    fn set_tune(&mut self, cents: f32) {
        let ratio = 2f64.powf(f64::from(cents.clamp(-200.0, 200.0)) / 1200.0);
        self.tune = ratio;
        self.turn();
        self.hum_step = (60.0 * ratio / self.sample_rate * 4_294_967_296.0) as u32;
    }

    fn turn(&mut self) {
        let speed = self.tune * self.shaft.ratio;
        self.generator.set_speed(speed);
        self.scanner.set_speed(speed);
    }

    fn set(&mut self, setting: Setting, x: f32) {
        match setting {
            Setting::Tone => self.amplifiers.set_tone(x),
            Setting::PreampSource => self.preamp.set_source(1e3 * f64::from(x)),
            Setting::WheelScatter => self.generator.set_scatter(x),
            Setting::OldCapacitors => self.generator.set_old_capacitors(x),
            Setting::Taper => self.console.set_taper(x),
            Setting::SecondHarmonic => self.generator.set_second(x),
            Setting::ThirdHarmonic => self.generator.set_third(x),
            Setting::PedalHarmonic => self.generator.set_pedal_third(x),
            Setting::Wobble => self.generator.set_wobble(x),
            Setting::BusLoad => self.console.set_bus_load(x),
            Setting::ContactSpread => self.console.set_spread(x),
            Setting::Bounce => self.console.set_bounce(x),
            Setting::Rebound => self.console.set_rebound(x),
            Setting::PercussionLevel => self.console.set_percussion_level(x),
            Setting::PercussionLength => self.console.set_percussion_length(x),
            Setting::PercussionDuck => self.console.set_percussion_duck(x),
            Setting::ValveBias => self.amplifiers.set_bias(x),
            Setting::Sag => self.amplifiers.set_sag(x),
            Setting::Directivity => self.rotary.set_directivity(x),
            Setting::RotorRadius => self.rotary.set_radius(x),
            Setting::RotorInertia => self.rotary.set_inertia(x),
            Setting::Walls => self.rotary.set_walls(x),
            Setting::MotorTime => self.shaft.time = x.into(),
            Setting::ContactWear => self.console.set_wear(x),
        }
    }

    /// Everything as after [`TonewheelOrgan::new`] with the present settings. Does not allocate.
    pub fn reset(&mut self) {
        self.shaft.settle();
        self.shaft.level = [self.shaft.level[1]; 2];
        self.shaft.tick = 0;
        self.turn();
        self.generator.reset();
        self.console.reset();
        self.scanner.reset();
        self.vibrato.iter_mut().for_each(Smooth::snap);
        self.preamp.reset();
        self.amplifiers.reset();
        self.rotary.reset();
        self.noise.snap();
        self.noise_rng = Rng(!self.seed);
        self.hum = 0;
        self.gain.snap();
        self.quiet = u64::MAX;
    }

    /// Applies an event at the current position. Does not allocate.
    pub fn event(&mut self, event: Event) {
        match event {
            Event::KeyDown { manual, key, speed } => {
                if let Some(k) = Console::manual_key(manual, key) {
                    self.console.throw(k, true, speed);
                }
            }
            Event::KeyUp { manual, key } => {
                if let Some(k) = Console::manual_key(manual, key) {
                    self.console.throw(k, false, 0.7);
                }
            }
            Event::PedalDown { key } => {
                if let Some(k) = Console::pedal_key(key) {
                    self.console.throw(k, true, 0.3);
                }
            }
            Event::PedalUp { key } => {
                if let Some(k) = Console::pedal_key(key) {
                    self.console.throw(k, false, 0.3);
                }
            }
            Event::AllUp => self.console.all_up(),
            Event::Drawbar {
                manual,
                index,
                position,
            } => {
                self.console.set_drawbar(manual, index.into(), position);
            }
            Event::PedalDrawbar { index, position } => {
                self.console.set_pedal_drawbar(index.into(), position);
            }
            Event::Preset { manual, preset } => self.console.set_preset(manual, preset),
            Event::Percussion {
                on,
                soft,
                fast,
                third,
            } => {
                self.console.set_percussion(Percussion {
                    on,
                    soft,
                    fast,
                    third,
                });
            }
            Event::Vibrato(kind) => self.scanner.set_kind(kind),
            Event::VibratoOn { manual, on } => {
                self.vibrato[manual as usize].target = f32::from(u8::from(on));
            }
            Event::Expression(x) => self.amplifiers.set_expression(x),
            Event::Drive(x) => self.amplifiers.set_drive(x),
            Event::Click(x) => self.console.set_click(x),
            Event::Age(x) => self.generator.set_leakage(x),
            Event::Noise(x) => self.noise.target = x.clamp(0.0, 1.0),
            Event::Tune(cents) => self.set_tune(cents),
            Event::Motor(on) => self.shaft.switch(on),
            Event::RotarySpeed(speed) => self.rotary.set_speed(speed),
            Event::RotaryOn(on) => self.rotary.set_on(on),
            Event::RotaryBalance(x) => self.rotary.set_balance(x),
            Event::MicDistance(x) => self.rotary.set_distance(x),
            Event::MicSpread(x) => self.rotary.set_spread(x),
            Event::Gain(x) => self.gain.target = x.clamp(0.0, 16.0),
            Event::Set(setting, x) => self.set(setting, setting.clamp(x)),
        }
    }

    /// Speeds of horn and drum in hertz, for a display.
    pub fn rotary_speeds(&self) -> [f64; 2] {
        self.rotary.speeds()
    }

    /// Whether there is sound now, or within the 0.5 s in which the chain rings out.
    pub fn is_active(&self) -> bool {
        self.noise.now > 0.0
            || self.noise.target > 0.0
            || self.console.is_active()
            || self.quiet < (0.5 * self.sample_rate) as u64
    }

    /// Renders the next samples, overwriting both buffers (equal lengths). Does not allocate.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        assert_eq!(left.len(), right.len());
        let _guard = DenormalGuard::new();
        let mut from = 0;
        while from < left.len() {
            // While the shaft changes its speed, a chunk ends where the next step is due.
            let mut n = CHUNK.min(left.len() - from);
            if self.shaft.tick == 0 {
                self.shaft.level[0] = self.shaft.level[1];
                if self.shaft.moving {
                    self.shaft.step();
                    self.turn();
                }
            }
            if self.shaft.moving || self.shaft.level[0] != self.shaft.level[1] {
                n = n.min(STEP - self.shaft.tick);
            }
            self.chunk(&mut left[from..from + n], &mut right[from..from + n]);
            self.shaft.tick = (self.shaft.tick + n) % STEP;
            from += n;
        }
    }

    fn chunk(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len();
        if self.console.is_active() {
            self.quiet = 0;
        } else {
            self.quiet = self.quiet.saturating_add(n as u64);
        }
        self.console
            .render(&mut self.generator, n, &mut self.signals);
        self.generator.advance(n);
        let s = &self.signals;
        // What a pickup induces is proportional to the speed of its wheel.
        let [level, to] = self.shaft.level;
        let slope = (to - level) / STEP as f32;
        for k in 0..n {
            let (u, l) = (self.vibrato[0].next(), self.vibrato[1].next());
            // The pedals share the lower manual's matching transformer and its vibrato switch.
            let lower = s.lower[k] + s.pedals[k];
            let line = self.preamp.line_input(u * s.upper[k] + l * lower);
            let shaken = self.scanner.process(line);
            let still = (1.0 - u) * s.upper[k] + (1.0 - l) * lower;
            // Hum at the mains frequency and twice it, and hiss (their shares are estimates).
            let noise = self.noise.next();
            let hum = sine(self.hum) + 0.6 * sine(self.hum.wrapping_mul(2));
            self.hum = self.hum.wrapping_add(self.hum_step);
            let dirt = noise * HUM * (hum + 0.7 * self.noise_rng.signed());
            let level = WHEEL_LEVEL * (level + slope * (self.shaft.tick + k + 1) as f32);
            let x = level * self.preamp.mix(still, shaken, s.percussion[k]);
            let [line, amplified] = self.amplifiers.process(x);
            // Added after the expression pedal, which does not turn it down.
            let y = self.rotary.process(line + dirt, amplified + dirt);
            let gain = OUTPUT * self.gain.next();
            left[k] = gain * y[0];
            right[k] = gain * y[1];
        }
    }
}
