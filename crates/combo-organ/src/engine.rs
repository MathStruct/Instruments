//! The whole organ: events, and the chain from the generators to the output.

use crate::amp::{Amplifier, Controls};
use crate::contacts::Contact;
use crate::generator::Generator;
use crate::model::{self, BASS_KEYS, KEYS, Model, RANKS, Tab, TabSet};
use crate::network::{Circuit, Filter, Network, PORTS};
use crate::settings::Setting;
use crate::spring::Tank;
use crate::tabs::{self, BassFilter, Reverb};
use crate::{Rng, Smooth, drawbars};
use core::f64::consts::TAU;
use instruments_dsp::DenormalGuard;

/// Output at *gain* 1: a full chord on every drawbar or voice peaks near 1.
const OUTPUT: [f32; 2] = [1.8, 0.18];
/// How far the organ is turned up for the guitar amplifier (estimated).
const AMP_INPUT: [f32; 2] = [0.8, 0.06];
/// Voltage behind the tank for the one in front of it (estimated).
const TANK: [f32; 2] = [0.5, 0.003];

/// Samples between two steps of a control that is being turned: each step redraws a circuit.
const GLIDE: u32 = 16;

/// The controls whose movement redraws a circuit.
#[derive(Clone, Copy)]
enum Dial {
    Bass,
    Treble,
    ReverbDepth,
    AmpNormal,
    AmpBrilliant,
    AmpBass,
    AmpTreble,
    AmpCut,
}
const DIALS: usize = 8;

/// Everything a player or a host can do. Values must be finite; outside their range they are
/// clamped. Unknown keys and drawbars are ignored, and so is what the other [`Model`] has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// `key` 0 is the lowest C. `speed` (`0.0..=1.0`) moves the contacts apart, not the level.
    KeyDown {
        key: u8,
        speed: f32,
    },
    KeyUp {
        key: u8,
    },
    /// Tabs: a key of the bass section, 0 is C.
    BassDown {
        key: u8,
    },
    BassUp {
        key: u8,
    },
    /// Lets go of every key.
    AllUp,
    /// Drawbars: 16′, 8′, 4′, mixture, flute, reed; `step` 0 to 8.
    Drawbar {
        index: u8,
        step: u8,
    },
    /// Tabs: one tab down or up.
    Tab {
        tab: Tab,
        down: bool,
    },
    Vibrato(bool),
    /// Tabs: fast instead of slow.
    VibratoFast(bool),
    /// Tabs: heavy instead of light.
    VibratoHeavy(bool),
    /// Volume pedal, `0.0` closed to `1.0` open.
    Pedal(f32),
    /// Tabs: the booster's knee lever, `0.0` round to `1.0` sharp.
    Knee(f32),
    /// Tabs: tone controls, `0.0..=1.0`.
    Bass(f32),
    Treble(f32),
    /// Tabs: level of the bass section, `0.0..=1.0`.
    BassLevel(f32),
    /// The spring reverberation, `false` in a new organ.
    Reverb(bool),
    /// Tabs: *long* instead of *medium*.
    ReverbLong(bool),
    /// `0.0..=1.0`.
    ReverbDepth(f32),
    /// The guitar amplifier with its speakers instead of the organ's own output, `false` in a new
    /// organ.
    Amp(bool),
    /// Volume of the amplifier's normal and of its brilliant channel, `0.0..=1.0`. The organ plays
    /// through both.
    AmpNormal(f32),
    AmpBrilliant(f32),
    /// Tone controls of the brilliant channel, `0.0..=1.0`.
    AmpBass(f32),
    AmpTreble(f32),
    /// Takes treble away from both channels, `0.0..=1.0`.
    AmpCut(f32),
    /// Pitch of the whole organ in cents, ±200.
    Tune(f32),
    /// Linear output gain.
    Gain(f32),
    /// A value to experiment with; takes effect at once and can click under a held chord.
    Set(Setting, f32),
}

/// Contacts of one key; unwired ones are never thrown.
const RANKS_MAX: usize = RANKS.len();

pub struct ComboOrgan {
    model: Model,
    seed: u64,
    sample_rate: f64,
    generator: Generator,
    contacts: Box<[[Option<Contact>; RANKS_MAX]; KEYS]>,
    bass: [Contact; BASS_KEYS],
    rng: Rng,
    edge: f32,
    spread: f32,
    isolator: f32,

    steps: [u8; drawbars::DRAWBARS],
    tabs: TabSet,
    footages: [bool; 3],
    circuit: Circuit,
    filters: Network,
    /// The filters' drawing is older than the drawbars or tabs.
    stale: bool,
    coil: f32,
    trumpet: f32,

    amplifier: Network,
    tone: [f32; 2],
    /// The controls of [`Dial`] on their way, whether one moves, and the sample since the last step.
    dials: [Smooth; DIALS],
    gliding: bool,
    tick: u32,
    stale_tone: bool,
    bass_filter: BassFilter,
    bass_level: Smooth,
    reverb: Reverb,
    send: Filter<2, 1>,
    tank: Tank,
    spring: [f32; 2],
    /// Voltage behind the tank in the last sample.
    wet: f32,
    /// Drawbars: share of the tank in the output.
    wet_level: Smooth,
    amp: Amplifier,
    amp_share: Smooth,
    amp_input: f32,
    pedal: Smooth,
    knee: Smooth,

    vibrato: Smooth,
    fast: bool,
    heavy: bool,
    on: bool,
    vibrato_rate: f32,
    vibrato_depth: f32,
    /// Sine and cosine of the vibrato, and its turn per sample.
    lfo: [f64; 2],
    turn: [f64; 2],
    tune: f32,
    scatter: f32,
    gain: Smooth,
    /// Samples since the last contact opened.
    quiet: u64,
    /// The filters are empty.
    hushed: bool,
}

impl ComboOrgan {
    /// Allocates and computes the waves; not for the audio thread. The `seed` chooses the tuning of
    /// the oscillators and the unevenness of the contacts.
    pub fn new(model: Model, sample_rate: f64, seed: u64) -> Self {
        let wire = |key: usize, rank: usize| match model {
            Model::Drawbars => {
                let pitch = model::drawbar_pitch(key, rank)?;
                Some(Contact::new(pitch, RANKS[rank].1, rank))
            }
            Model::Tabs => (rank < 3).then(|| {
                let octave = (key / 12).min(3);
                Contact::new(key + 12 * rank, octave + rank, rank)
            }),
        };
        let mut contacts = Box::new([[None; RANKS_MAX]; KEYS]);
        for (key, row) in contacts.iter_mut().enumerate() {
            for (rank, contact) in row.iter_mut().enumerate() {
                *contact = wire(key, rank);
            }
        }
        // As a player would start: all footages and both colours; flutes and strings.
        let steps = [8, 8, 8, 8, 8, 8];
        let tabs = [Tab::Flute8, Tab::Strings8]
            .into_iter()
            .fold(TabSet::default(), |s, t| s.with(t, true));
        let mut circuit = Circuit::default();
        let reverb = Reverb {
            on: false,
            long: false,
            depth: 0.5,
        };
        tabs::draw_send(&mut circuit);
        let mut scratch = Network::new(&circuit, sample_rate);
        let send = Filter::new(&circuit, &mut scratch);
        tabs::draw_amplifier(&mut circuit, 0.5, 0.5, reverb);
        let amplifier = Network::new(&circuit, sample_rate);
        // As the makers draw them: two springs, and three.
        let springs = match model {
            Model::Drawbars => 2,
            Model::Tabs => 3,
        };
        let mut amp = Amplifier::new(sample_rate);
        let controls = *amp.controls();
        let smooth = |x, tau| Smooth::new(x, tau, sample_rate);
        let mut new = Self {
            model,
            seed,
            sample_rate,
            generator: Generator::new(model, sample_rate, seed),
            contacts,
            bass: core::array::from_fn(|k| Contact::new(k, 0, 0)),
            rng: Rng(!seed),
            edge: (1.0 / (model::CONTACT_EDGE_S * sample_rate)) as f32,
            spread: 1.0,
            isolator: 1.0,
            steps,
            tabs,
            footages: tabs.footages(),
            filters: Network::new(&circuit, sample_rate),
            circuit,
            stale: true,
            coil: 1.0,
            trumpet: (tabs::TRUMPET_OHM / 1e3) as f32,
            amplifier,
            tone: [0.5; 2],
            dials: [
                0.5,
                0.5,
                0.5,
                controls.normal,
                controls.brilliant,
                controls.bass,
                controls.treble,
                controls.cut,
            ]
            .map(|x| Smooth::new(x, 0.02, sample_rate / f64::from(GLIDE))),
            gliding: false,
            tick: 0,
            stale_tone: false,
            bass_filter: BassFilter::new(sample_rate),
            bass_level: smooth(0.7, 0.01),
            reverb,
            send,
            tank: Tank::new(springs, sample_rate),
            spring: [1.0; 2],
            wet: 0.0,
            wet_level: smooth(0.0, 0.01),
            amp,
            amp_share: smooth(0.0, 0.01),
            amp_input: 1.0,
            pedal: smooth(1.0, 0.02),
            knee: smooth(0.0, 0.03),
            vibrato: smooth(0.0, 0.05),
            fast: false,
            heavy: true,
            on: false,
            vibrato_rate: 1.0,
            vibrato_depth: 1.0,
            lfo: [0.0, 1.0],
            turn: [0.0, 1.0],
            tune: 0.0,
            scatter: 1.0,
            gain: smooth(1.0, 0.01),
            quiet: u64::MAX,
            hushed: true,
        };
        new.set_vibrato();
        new.vibrato.snap();
        new.redraw();
        new
    }

    /// Everything as after [`ComboOrgan::new`] with the present settings. Does not allocate.
    pub fn reset(&mut self) {
        self.generator.reset();
        self.contacts
            .iter_mut()
            .flatten()
            .flatten()
            .chain(&mut self.bass)
            .for_each(Contact::reset);
        self.rng = Rng(!self.seed);
        self.dials.iter_mut().for_each(Smooth::snap);
        self.gliding = false;
        self.tick = 0;
        self.place();
        self.redraw();
        self.hush();
        for x in [
            &mut self.bass_level,
            &mut self.pedal,
            &mut self.knee,
            &mut self.vibrato,
            &mut self.gain,
            &mut self.wet_level,
            &mut self.amp_share,
        ] {
            x.snap();
        }
        self.lfo = [0.0, 1.0];
        self.quiet = u64::MAX;
        self.hushed = true;
    }

    fn hush(&mut self) {
        self.filters.reset();
        self.amplifier.reset();
        self.bass_filter.reset();
        self.hush_reverb();
        self.amp.reset();
    }

    fn hush_reverb(&mut self) {
        self.send.reset();
        self.tank.reset();
        self.wet = 0.0;
    }

    /// Applies an event at the current position. Does not allocate.
    pub fn event(&mut self, event: Event) {
        match event {
            Event::KeyDown { key, speed } => self.throw(key, true, speed),
            Event::KeyUp { key } => self.throw(key, false, 0.7),
            Event::BassDown { key } => self.throw_bass(key, true),
            Event::BassUp { key } => self.throw_bass(key, false),
            Event::AllUp => {
                for key in 0..KEYS as u8 {
                    self.throw(key, false, 0.7);
                    self.throw_bass(key, false);
                }
            }
            Event::Drawbar { index, step } => {
                if let Some(x) = self.steps.get_mut(usize::from(index)) {
                    *x = step.min(8);
                    self.stale = true;
                }
            }
            Event::Tab { tab, down } => {
                self.tabs = self.tabs.with(tab, down);
                self.stale = true;
            }
            Event::Vibrato(on) => {
                self.on = on;
                self.set_vibrato();
            }
            Event::VibratoFast(fast) => {
                self.fast = fast;
                self.set_vibrato();
            }
            Event::VibratoHeavy(heavy) => {
                self.heavy = heavy;
                self.set_vibrato();
            }
            Event::Pedal(x) => self.pedal.target = x.clamp(0.0, 1.0),
            Event::Knee(x) => self.knee.target = x.clamp(0.0, 1.0),
            Event::Bass(x) => self.turn(Dial::Bass, x),
            Event::Treble(x) => self.turn(Dial::Treble, x),
            Event::BassLevel(x) => self.bass_level.target = x.clamp(0.0, 1.0),
            Event::Reverb(on) => {
                if on && !self.reverb.on {
                    self.hush_reverb();
                }
                let tail = self.tail();
                self.reverb.on = on;
                self.keep_fading(tail);
                self.set_reverb();
            }
            Event::ReverbLong(long) => {
                self.reverb.long = long;
                self.set_reverb();
            }
            Event::ReverbDepth(x) => {
                self.turn(Dial::ReverbDepth, x);
                self.set_reverb();
            }
            Event::Amp(on) => {
                if on && self.amp_share.now == 0.0 {
                    self.amp.reset();
                }
                self.amp_share.target = if on { 1.0 } else { 0.0 };
            }
            Event::AmpNormal(x) => self.turn(Dial::AmpNormal, x),
            Event::AmpBrilliant(x) => self.turn(Dial::AmpBrilliant, x),
            Event::AmpBass(x) => self.turn(Dial::AmpBass, x),
            Event::AmpTreble(x) => self.turn(Dial::AmpTreble, x),
            Event::AmpCut(x) => self.turn(Dial::AmpCut, x),
            Event::Tune(cents) => {
                self.tune = cents.clamp(-200.0, 200.0);
                self.set_tune();
            }
            Event::Gain(x) => self.gain.target = x.clamp(0.0, 16.0),
            Event::Set(setting, x) => self.set(setting, setting.clamp(x)),
        }
    }

    fn set(&mut self, setting: Setting, x: f32) {
        match setting {
            Setting::Tuning => {
                self.scatter = x;
                self.set_tune();
            }
            Setting::VibratoRate => {
                self.vibrato_rate = x;
                self.set_vibrato();
            }
            Setting::VibratoDepth => {
                self.vibrato_depth = x;
                self.set_vibrato();
            }
            Setting::ContactSpread => self.spread = x,
            Setting::Isolator => self.isolator = x,
            Setting::CoilLoss => {
                self.coil = x;
                self.stale = true;
            }
            Setting::TrumpetResistor => {
                self.trumpet = x;
                self.stale = true;
            }
            Setting::SpringRing => self.set_springs([x, self.spring[1]]),
            Setting::SpringSpeed => self.set_springs([self.spring[0], x]),
            Setting::AmpInput => self.amp_input = x,
            Setting::AmpSag => self.amp.sag = x,
            Setting::Speaker => self.amp.speaker.target = x,
        }
    }

    fn set_springs(&mut self, [ring, speed]: [f32; 2]) {
        let tail = self.tail();
        self.spring = [ring, speed];
        self.tank.set(speed.into(), ring.into());
        self.keep_fading(tail);
    }

    /// The tail was `before` samples long until now. What has faded so far stays faded, and the
    /// rest takes the same part of the new tail.
    fn keep_fading(&mut self, before: u64) {
        let tail = self.tail();
        if !self.hushed && tail != before {
            self.quiet = (self.quiet as f64 * tail as f64 / before as f64).round() as u64;
        }
    }

    fn set_reverb(&mut self) {
        self.stale_tone = true;
        self.wet_level.target = if self.reverb.on {
            self.dials[Dial::ReverbDepth as usize].target
        } else {
            0.0
        };
    }

    fn turn(&mut self, dial: Dial, x: f32) {
        self.dials[dial as usize].target = x.clamp(0.0, 1.0);
        self.gliding = true;
    }

    /// Hands the present positions of the controls to their circuits.
    fn place(&mut self) {
        let [
            bass,
            treble,
            depth,
            normal,
            brilliant,
            amp_bass,
            amp_treble,
            cut,
        ] = self.dials.map(|dial| dial.now);
        let depth = f64::from(depth);
        if self.tone != [bass, treble] || self.reverb.depth != depth {
            self.tone = [bass, treble];
            self.reverb.depth = depth;
            self.stale_tone = true;
        }
        self.amp.set_controls(Controls {
            normal,
            brilliant,
            bass: amp_bass,
            treble: amp_treble,
            cut,
        });
    }

    /// One step of the controls that are being turned.
    fn glide(&mut self) {
        self.gliding = false;
        for dial in &mut self.dials {
            self.gliding |= dial.next() != dial.target;
        }
        self.place();
        self.redraw();
    }

    fn set_tune(&mut self) {
        self.generator.tune(self.tune.into(), self.scatter.into());
    }

    fn set_vibrato(&mut self) {
        let hz = model::vibrato_hz(self.model, self.fast) * f64::from(self.vibrato_rate);
        let (sin, cos) = (TAU * hz / self.sample_rate).sin_cos();
        self.turn = [sin, cos];
        let cents = model::vibrato_cents(self.model, self.heavy) as f32 * self.vibrato_depth;
        // As a part of the frequency.
        let depth = cents * (core::f32::consts::LN_2 / 1200.0);
        self.vibrato.target = if self.on { 100.0 * depth } else { 0.0 };
    }

    fn throw(&mut self, key: u8, close: bool, speed: f32) {
        let Some(row) = self.contacts.get_mut(usize::from(key)) else {
            return;
        };
        let [slow, fast] = model::CONTACT_SPREAD_S;
        let spread = slow * (fast / slow).powf(speed.clamp(0.0, 1.0));
        let samples = spread * self.spread * self.sample_rate as f32;
        for contact in row.iter_mut().flatten() {
            // In no fixed order: contacts are bent by hand.
            contact.throw(close, samples * self.rng.unit());
        }
    }

    fn throw_bass(&mut self, key: u8, close: bool) {
        if self.model == Model::Tabs
            && let Some(contact) = self.bass.get_mut(usize::from(key))
        {
            contact.throw(close, self.rng.unit());
        }
    }

    fn redraw(&mut self) {
        if self.stale {
            self.stale = false;
            self.footages = self.tabs.footages();
            let coil = f64::from(self.coil) * tabs::COIL_OHM;
            let trumpet = f64::from(self.trumpet) * 1e3;
            match self.model {
                Model::Drawbars => drawbars::draw(&mut self.circuit, self.steps),
                Model::Tabs => tabs::draw(&mut self.circuit, self.tabs, coil, trumpet),
            }
            self.filters.redraw(&self.circuit);
        }
        if self.stale_tone {
            self.stale_tone = false;
            let [bass, treble] = self.tone.map(f64::from);
            tabs::draw_amplifier(&mut self.circuit, bass, treble, self.reverb);
            self.amplifier.redraw(&self.circuit);
        }
        self.amp.redraw();
    }

    fn holds(&self) -> bool {
        let contacts = self.contacts.iter().flatten().flatten();
        contacts.chain(&self.bass).any(|c| !c.is_open())
    }

    /// Samples in which the filters and the springs ring out.
    fn tail(&self) -> u64 {
        let springs = if self.reverb.on {
            Tank::ring_s(self.spring[0].into())
        } else {
            0.0
        };
        ((0.3 + springs) * self.sample_rate) as u64
    }

    /// Whether there is sound now, or the filters still ring.
    pub fn is_active(&self) -> bool {
        !self.hushed || self.holds()
    }

    /// Whether filters, springs and amplifier have been emptied since the last sound.
    #[doc(hidden)]
    pub fn hushed(&self) -> bool {
        self.hushed
    }

    /// Renders the next samples, overwriting both buffers (equal lengths) with the same signal: the
    /// organ has one output. Does not allocate.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        assert_eq!(left.len(), right.len());
        let _guard = DenormalGuard::new();
        self.redraw();
        // Contacts that take part. Only events throw them, and those come between two calls.
        let mut used = [(0u8, 0u8); KEYS * RANKS_MAX];
        let mut len = 0;
        for (key, row) in self.contacts.iter().enumerate() {
            for (rank, contact) in row.iter().enumerate() {
                if contact.is_some_and(|c| !c.is_open()) {
                    used[len] = (key as u8, rank as u8);
                    len += 1;
                }
            }
        }
        let bass = self.bass.iter().any(|c| !c.is_open());
        let tail = self.tail();
        for out in left.iter_mut() {
            if self.tick == 0 && self.gliding {
                self.glide();
            }
            self.tick = (self.tick + 1) % GLIDE;
            self.step_generator();
            let mut open = true;
            let mut currents = [0.0f32; PORTS];
            let mut loads = [0.0f32; PORTS];
            for &(key, rank) in &used[..len] {
                if let Some(c) = &mut self.contacts[usize::from(key)][usize::from(rank)] {
                    let g = c.next(self.edge);
                    open &= c.is_open();
                    let wired =
                        self.model == Model::Drawbars || self.footages[usize::from(c.footage)];
                    if wired && g > 0.0 {
                        let port = usize::from(c.port);
                        currents[port] += g * self.generator.at(usize::from(c.pitch));
                        loads[port] += g;
                    }
                }
            }
            let mut low = 0.0;
            if bass {
                for c in &mut self.bass {
                    if !c.is_open() {
                        low += c.next(self.edge) * self.generator.at(usize::from(c.pitch));
                        open &= c.is_open();
                    }
                }
            }
            self.quiet = if open {
                self.quiet.saturating_add(1)
            } else {
                0
            };
            let gain = self.gain.next();
            let pedal = self.pedal.next();
            let knee = self.knee.next();
            let level = self.bass_level.next();
            *out = if self.quiet < tail {
                self.hushed = false;
                gain * self.sound(currents, loads, low, pedal, knee, level)
            } else {
                if !self.hushed {
                    self.hushed = true;
                    // A longer tail does not wake it: there is nothing left to ring.
                    self.quiet = u64::MAX;
                    self.hush();
                }
                0.0
            };
        }
        right.copy_from_slice(left);
    }

    #[inline]
    fn step_generator(&mut self) {
        let ([s, c], [sin, cos]) = (self.lfo, self.turn);
        let (s, c) = (s * cos + c * sin, c * cos - s * sin);
        // Keeps the length at 1 against rounding.
        let fix = 1.5 - 0.5 * (s * s + c * c);
        self.lfo = [s * fix, c * fix];
        let depth = f64::from(self.vibrato.next()) * 0.01;
        self.generator.advance(1.0 + depth * s);
    }

    /// From the busbars to the output. Currents and loads in units of one contact.
    #[inline]
    fn sound(
        &mut self,
        mut currents: [f32; PORTS],
        mut loads: [f32; PORTS],
        low: f32,
        pedal: f32,
        knee: f32,
        level: f32,
    ) -> f32 {
        let ohm = match self.model {
            Model::Drawbars => model::DRAWBAR_ISOLATOR,
            Model::Tabs => model::TAB_ISOLATOR,
        };
        let siemens = 1.0 / (ohm as f32 * self.isolator);
        currents.iter_mut().for_each(|x| *x *= siemens);
        loads.iter_mut().for_each(|x| *x *= siemens);
        match self.model {
            Model::Drawbars => {
                let y = self.filters.process(&currents, &loads);
                let dry = pedal * pedal * y;
                // The larger models have the reverberation at their output.
                let share = self.wet_level.next();
                // The springs swing on while the depth is at 0.
                if share > 0.0 || self.reverb.on {
                    self.wet = TANK[0] * self.tank.process(dry);
                }
                self.finish(dry + share * self.wet)
            }
            Model::Tabs => {
                // Light-dependent resistors, opposite to each other (estimated).
                loads[tabs::ROUND_LDR] = 1e-6 * 45f32.powf(knee);
                loads[tabs::SHARP_LDR] = 1e-3 * 1e-3f32.powf(knee);
                let y = self.filters.process(&currents, &loads);
                let mut into = [0.0; PORTS];
                into[tabs::TREBLE] = y / tabs::TREBLE_OHM as f32;
                into[tabs::BASS] = level * self.bass_filter.process(low) / tabs::BASS_OHM as f32;
                // The pedal's resistor, from 100 Ω closed to 1 MΩ open (estimated).
                let mut shunt = [0.0; PORTS];
                shunt[tabs::PEDAL] = 1e-2 * 1e-4f32.powf(pedal);
                into[tabs::RETURN] = self.wet / tabs::RETURN_OHM as f32;
                let y = self.amplifier.process(&into, &shunt);
                if self.reverb.on {
                    let current = self.amplifier.tap() / tabs::SEND_OHM as f32;
                    let [sent, _] = self.send.process([current]);
                    self.wet = TANK[1] * self.tank.process(sent);
                }
                self.finish(y)
            }
        }
    }

    /// From the organ's output jack, in volts, to the output.
    #[inline]
    fn finish(&mut self, volts: f32) -> f32 {
        let own = OUTPUT[self.model as usize] * volts;
        let share = self.amp_share.next();
        if share == 0.0 {
            return own;
        }
        let into = AMP_INPUT[self.model as usize] * self.amp_input * volts;
        own + share * (self.amp.process(into) - own)
    }
}
