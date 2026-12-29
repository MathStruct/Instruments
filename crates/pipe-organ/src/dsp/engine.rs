//! The organ engine: which pipes speak, on which wind, and the way to the listener.
//!
//! Everything advances in chunks of [`CHUNK`] samples at an internal rate of 44.1 or 48 kHz
//! (or near them); the output is upsampled to 88.2–192 kHz. Notes and parameters therefore act
//! at most 16 internal samples (0.36 ms) late, on a grid that does not depend on the host's
//! blocks.

use std::sync::Arc;

use instruments_dsp::resample::{self, Decimator, Upsampler};
use instruments_dsp::{DenormalGuard, Event, Processor};

use super::flue::FlueGroup;
use super::lanes::{BUSES, Bus, CHUNK, LANES, Mix, V};
use super::reed::ReedGroup;
use super::room::Room;
use super::swell::SwellBox;
use super::wind::{Chest, Tremulant};
use crate::keys::{Division, FIRST_MIDI, MANUAL_KEYS, decode};
use crate::model_file::{OrganModel, PipeKind};
use crate::params::{COUPLERS, STOPS};
use crate::tuning::KeyRatios;

const REED_CHUNK: usize = 2 * CHUNK;
/// Output level: 1 Pa at 1 m in full scale (0 dBFS = 12.5 Pa). Every stop on ten keys and two
/// pedals stays just below full scale at 0 dB gain.
const PASCAL: f64 = 0.08;
/// A pipe below this output (Pa) for `QUIET_CHUNKS` with its valve shut has ended: 12 dB SPL at
/// 1 m, 104 dB under full scale, for longer than the lowest pipe's period.
const SILENCE_PA: f32 = 8e-5;
/// Reeds above this share of the rate stay silent. The tongue and its contact, 11 times as stiff,
/// advance by a step that is stable while w dt < 2: at twice the rate and this share, 1.04.
const REED_LIMIT: f64 = 0.1;
const QUIET_CHUNKS: u8 = 110;
/// A retuning by up to this many semitones moves the key's own pipe: A4 from 415 to 466 Hz.
const OWN_PIPE: f64 = 1.3;
/// Farthest a pipe is stretched from its design, in semitones. Pipes up to 3 kHz stay within 12
/// cents and about 6 dB there (measured, O-011); beyond, the highest ones leave their filters' range.
const STRETCH: f64 = 5.0;
/// A sounding pipe is voiced again when its frequency moves by more than this share (0.01 cent).
const RETUNE: f64 = 6e-6;
const VALVE_S: f64 = 0.008;
const RELEASE_S: f64 = 0.012;
const CHOKE_S: f64 = 0.002;
const GAIN_S: f32 = 0.02;
/// Keys per keyboard whose full registration defines the wind's reference demand.
const REFERENCE_KEYS: f64 = 8.0;

/// What the player set, in plain units. The engine applies differences only.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub stops: [bool; STOPS.len()],
    /// Swell to Great, Great to Pedal, Swell to Pedal.
    pub couplers: [bool; COUPLERS],
    /// Swell shutters, 0 closed to 1 open.
    pub expression: f32,
    pub tremulant: bool,
    pub tremulant_hz: f32,
    pub tremulant_depth: f32,
    /// 0 is rigid wind.
    pub flexibility: f32,
    /// How much the key's speed changes the valve's.
    pub touch: f32,
    pub breath: f32,
    /// Largest random detuning of a pipe, in cents.
    pub spread: f32,
    pub a4: f64,
    /// Deviation of each pitch class from equal temperament in cents, C first, A at 0.
    pub temperament: [f64; 12],
    /// Keys with a tuning from outside, which replaces both of the above.
    pub notes: KeyRatios,
    pub room: bool,
    pub room_level: f32,
}

#[derive(Clone, Copy, Debug)]
struct Pipe {
    kind: PipeKind,
    /// The rank's first row in the model.
    first: usize,
    stop: usize,
    division: Division,
    /// 0-based on its keyboard.
    key: usize,
    /// The key of the rank whose pipe is built here: another one under a distant tuning.
    built: usize,
    /// Its frequency over equal temperament's for `key`, as last voiced.
    ratio: f64,
    /// −1 to 1, times the detuning spread.
    chance: f64,
    mix: Mix,
    pressure: f32,
    flow: f32,
    lane: Option<(usize, usize)>,
    speaking: bool,
}

/// Which pipe sounds on each lane of a bank's groups.
#[derive(Debug)]
struct Roster {
    pipes: Vec<[Option<u16>; LANES]>,
    quiet: Vec<[u8; LANES]>,
}

impl Roster {
    fn new(groups: usize) -> Self {
        Self {
            pipes: vec![[None; LANES]; groups],
            quiet: vec![[0; LANES]; groups],
        }
    }

    /// The first free lane, so that sounding pipes stay packed in few groups.
    fn claim(&mut self, pipe: u16) -> Option<(usize, usize)> {
        for (g, lanes) in self.pipes.iter_mut().enumerate() {
            if let Some(l) = lanes.iter().position(Option::is_none) {
                lanes[l] = Some(pipe);
                self.quiet[g][l] = 0;
                return Some((g, l));
            }
        }
        None
    }

    fn is_used(&self, group: usize) -> bool {
        self.pipes[group].iter().any(Option::is_some)
    }
}

pub struct PipeOrganEngine {
    model: Arc<OrganModel>,
    arch: pulp::Arch,
    settings: Settings,
    pipes: Vec<Pipe>,
    flues: Vec<FlueGroup>,
    reeds: Vec<ReedGroup>,
    flue_roster: Roster,
    reed_roster: Roster,
    sounding: usize,
    held: [[bool; MANUAL_KEYS]; 3],
    /// Opening time of the valves of each key, in s, from its last strike.
    touch: [[f32; MANUAL_KEYS]; 3],
    chests: [Chest; 3],
    tremulant: Tremulant,
    swell: SwellBox,
    room: Option<Room>,
    decimators: [Decimator; 2],
    reeds_ringing: usize,
    upsampler: Upsampler,
    /// Internal rate in Hz, its calibrated set, and the host's rate as its multiple.
    rate: f64,
    rate_index: usize,
    calibrated: f64,
    factor: usize,
    gain: f32,
    gain_target: f32,
    gain_step: f32,
    ready: [[f32; CHUNK * 4]; 2],
    ready_len: usize,
    ready_at: usize,
    quiet_output: bool,
}

/// A fixed pseudo-random number in −1..1 for each pipe.
fn chance(pipe: usize) -> f64 {
    let mut z = (pipe as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 52) as f64 - 1.0
}

struct Render<'a> {
    flues: &'a mut [FlueGroup],
    reeds: &'a mut [ReedGroup],
    flue_roster: &'a Roster,
    reed_roster: &'a Roster,
    pipes: &'a [Pipe],
    wind: [f32; 3],
    flue_bus: &'a mut Bus<CHUNK>,
    reed_bus: &'a mut Bus<REED_CHUNK>,
}

impl Render<'_> {
    #[inline(always)]
    fn wind_of(&self, lanes: &[Option<u16>; LANES]) -> V {
        lanes.map(|pipe| {
            pipe.map_or(0.0, |p| {
                let pipe = &self.pipes[usize::from(p)];
                pipe.pressure * self.wind[pipe.division as usize]
            })
        })
    }
}

impl pulp::NullaryFnOnce for Render<'_> {
    type Output = ();

    #[inline(always)]
    fn call(self) {
        for g in 0..self.flues.len() {
            if self.flue_roster.is_used(g) {
                let wind = self.wind_of(&self.flue_roster.pipes[g]);
                self.flues[g].render(&wind, self.flue_bus);
            }
        }
        for g in 0..self.reeds.len() {
            if self.reed_roster.is_used(g) {
                let wind = self.wind_of(&self.reed_roster.pipes[g]);
                self.reeds[g].render(&wind, self.reed_bus);
            }
        }
    }
}

impl PipeOrganEngine {
    /// Allocates every pipe. Call off the audio thread.
    pub fn new(model: &Arc<OrganModel>, settings: Settings) -> Self {
        let mut pipes = Vec::new();
        let (mut flues, mut reeds) = (0usize, 0usize);
        for rank in &model.manifest.ranks {
            let stop = STOPS
                .iter()
                .position(|s| s.rank == rank.stop)
                .unwrap_or(STOPS.len());
            let division = rank.division().expect("checked when read");
            for key in 0..rank.pipes {
                let row = rank.first_pipe + key;
                let (pan, pressure, flow) = match rank.kind {
                    PipeKind::Flue => {
                        flues += 1;
                        let p = &model.flue(0)[row];
                        (p.pan, p.pressure, p.wind_flow)
                    }
                    PipeKind::Reed => {
                        reeds += 1;
                        let p = &model.reed(0)[row];
                        (p.pan, p.pressure, p.wind_flow)
                    }
                };
                let (right, left) = ((1.0 + pan) * std::f64::consts::FRAC_PI_4).sin_cos();
                let sides = [left, right].map(|g| (g * std::f64::consts::SQRT_2 * PASCAL) as f32);
                let mut mix = [0.0; BUSES];
                let first = if division == Division::Swell { 2 } else { 0 };
                mix[first..first + 2].copy_from_slice(&sides);
                pipes.push(Pipe {
                    kind: rank.kind,
                    first: rank.first_pipe,
                    stop,
                    division,
                    key,
                    built: key,
                    ratio: 1.0,
                    chance: chance(pipes.len()),
                    mix,
                    pressure: pressure as f32,
                    flow: flow as f32,
                    lane: None,
                    speaking: false,
                });
            }
        }
        let chests = Division::ALL.map(|division| {
            let flow: f64 = pipes
                .iter()
                .filter(|p| p.division == division)
                .map(|p| f64::from(p.flow))
                .sum();
            Chest::new((flow / division.keys() as f64 * REFERENCE_KEYS).max(1e-9))
        });
        let (flues, reeds) = (flues.div_ceil(LANES), reeds.div_ceil(LANES));
        Self {
            model: Arc::clone(model),
            arch: pulp::Arch::new(),
            settings,
            pipes,
            flues: vec![FlueGroup::default(); flues],
            reeds: vec![ReedGroup::new(96_000.0); reeds],
            flue_roster: Roster::new(flues),
            reed_roster: Roster::new(reeds),
            sounding: 0,
            held: [[false; MANUAL_KEYS]; 3],
            touch: [[VALVE_S as f32; MANUAL_KEYS]; 3],
            chests,
            tremulant: Tremulant::default(),
            swell: SwellBox::new(48_000.0, settings.expression),
            room: None,
            decimators: Default::default(),
            reeds_ringing: 0,
            upsampler: Upsampler::default(),
            rate: 48_000.0,
            rate_index: 1,
            calibrated: 48_000.0,
            factor: 1,
            gain: 1.0,
            gain_target: 1.0,
            gain_step: 0.0,
            ready: [[0.0; CHUNK * 4]; 2],
            ready_len: 0,
            ready_at: 0,
            quiet_output: true,
        }
    }

    /// Prepares for a host rate. Allocates the room; call off the audio thread. At rates far below
    /// 44.1 kHz, which no one plays at but hosts may probe, the pipes too high for them are silent.
    pub fn activate(&mut self, host_rate: f64) -> Result<(), String> {
        if !host_rate.is_finite() || !(1_000.0..=2_000_000.0).contains(&host_rate) {
            return Err(format!("Cannot run at {host_rate} Hz"));
        }
        // 88.2 kHz and above run at a half, a third or a quarter.
        self.factor = ((host_rate / 46_000.0).round() as usize).clamp(1, 4);
        self.rate = host_rate / self.factor as f64;
        (self.rate_index, self.calibrated) = self.model.nearest_rate(self.rate);
        resample::init();
        let rate = self.rate as f32;
        // room for the longest pipes tuned down by a fourth
        let scale = ((self.rate / 50_000.0).ceil() as usize).next_power_of_two();
        for flue in &mut self.flues {
            flue.set_length(scale);
        }
        for reed in &mut self.reeds {
            reed.set_rate(2.0 * self.calibrated as f32, scale);
        }
        self.swell = SwellBox::new(rate, self.settings.expression);
        self.gain_step = 1.0 - (-1.0 / (rate * GAIN_S)).exp();
        self.room = Some(Room::new(
            self.rate,
            self.settings.room,
            self.settings.room_level,
        )?);
        self.silence();
        Ok(())
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Pipes sounding, their dying-away included.
    pub fn sounding_pipes(&self) -> usize {
        self.sounding
    }

    /// The keys held on one keyboard as bits, the lowest key first.
    pub fn held_keys(&self, division: Division) -> u64 {
        self.held[division as usize]
            .iter()
            .rev()
            .fold(0, |bits, &held| bits << 1 | u64::from(held))
    }

    /// The chest's pressure as a share of the nominal one.
    #[doc(hidden)]
    pub fn chest(&mut self, division: Division) -> f64 {
        self.chests[division as usize].step(0.0, 0.0, 0.0)
    }

    /// How many of the pipes' states are too small for a normal `f32`.
    #[doc(hidden)]
    pub fn subnormals(&self) -> usize {
        let flues = self.flues.iter().map(FlueGroup::subnormals);
        flues
            .chain(self.reeds.iter().map(ReedGroup::subnormals))
            .sum()
    }

    /// Applies what changed. Drawing a stop under held keys lets its pipes speak.
    pub fn set(&mut self, settings: &Settings) {
        let old = self.settings;
        if old == *settings {
            return;
        }
        self.settings = *settings;
        if old.a4 != settings.a4
            || old.temperament != settings.temperament
            || old.notes != settings.notes
            || old.spread != settings.spread
            || old.breath != settings.breath
        {
            for i in 0..self.pipes.len() {
                let pipe = &self.pipes[i];
                let moved = (self.ratio(pipe) / pipe.ratio - 1.0).abs() > RETUNE;
                if pipe.lane.is_some() && (moved || old.breath != settings.breath) && !self.voice(i)
                {
                    self.hush(i, RELEASE_S);
                }
                // A held key whose pipe could not speak in the old tuning may do so now.
                self.decide(i);
            }
        }
        if old.stops != settings.stops || old.couplers != settings.couplers {
            for i in 0..self.pipes.len() {
                self.decide(i);
            }
        }
    }

    pub fn set_gain(&mut self, gain: f32) {
        self.gain = gain;
        self.gain_target = gain;
    }

    /// Whether a key's action is pulled, by the player or through a coupler.
    fn is_pulled(&self, division: Division, key: usize) -> bool {
        Division::ALL
            .into_iter()
            .any(|by| self.held[by as usize][key] && self.pulls(by, division))
    }

    /// Whether the keys of `by` act on the pipes of `division`: their own, or through a coupler.
    fn pulls(&self, by: Division, division: Division) -> bool {
        let [swell_great, great_pedal, swell_pedal] = self.settings.couplers;
        match (by, division) {
            (Division::Great, Division::Swell) => swell_great,
            (Division::Pedal, Division::Great) => great_pedal,
            (Division::Pedal, Division::Swell) => swell_pedal,
            _ => by == division,
        }
    }

    /// Opens or closes a pipe's valve if the keys, stops and couplers say so.
    fn decide(&mut self, i: usize) {
        let pipe = &self.pipes[i];
        let wanted = self.settings.stops.get(pipe.stop) == Some(&true)
            && self.is_pulled(pipe.division, pipe.key);
        if wanted == pipe.speaking {
            return;
        }
        if wanted {
            // The key that pulls: its own keyboard's first, else a coupled one's.
            let key = pipe.key;
            let seconds = [
                pipe.division,
                Division::Great,
                Division::Pedal,
                Division::Swell,
            ]
            .into_iter()
            .find(|&d| self.held[d as usize][key])
            .map_or(VALVE_S, |d| f64::from(self.touch[d as usize][key]));
            self.speak(i, seconds);
        } else {
            self.hush(i, RELEASE_S);
        }
    }

    /// Opens a pipe's valve, on a new lane or on the one where it still rings. Silent if the tuning
    /// asks for a pipe that cannot be computed.
    fn speak(&mut self, i: usize, seconds: f64) {
        if self.pipes[i].lane.is_some() {
            // The tuning may have moved since the last strike: the pipe is chosen anew.
            let dying = self.pipes[i];
            if !self.build(i) || !self.voice(i) {
                // No pipe to change to: its lane still holds the old one.
                self.pipes[i] = dying;
                return;
            }
        } else {
            let kind = self.pipes[i].kind;
            let roster = match kind {
                PipeKind::Flue => &mut self.flue_roster,
                PipeKind::Reed => &mut self.reed_roster,
            };
            // There are as many lanes as pipes, so one is always free.
            let Some((g, l)) = roster.claim(i as u16) else {
                return;
            };
            // What another pipe has left there would be heard in the attack.
            match kind {
                PipeKind::Flue => self.flues[g].clear(l, i as u32 + 1),
                PipeKind::Reed => self.reeds[g].clear(l),
            }
            self.pipes[i].lane = Some((g, l));
            self.sounding += 1;
            if !self.build(i) || !self.voice(i) {
                self.free(i);
                return;
            }
            if kind == PipeKind::Reed {
                self.reeds[g].settle(l);
            }
        }
        self.pipes[i].speaking = true;
        self.valve(i, true, seconds);
    }

    fn hush(&mut self, i: usize, seconds: f64) {
        if self.pipes[i].speaking {
            self.pipes[i].speaking = false;
            self.valve(i, false, seconds);
        }
    }

    fn valve(&mut self, i: usize, open: bool, seconds: f64) {
        let Some((g, l)) = self.pipes[i].lane else {
            return;
        };
        let samples = (seconds * self.rate) as f32;
        match self.pipes[i].kind {
            PipeKind::Flue => self.flues[g].valve(l, open, samples),
            PipeKind::Reed => self.reeds[g].valve(l, open, 2.0 * samples),
        }
    }

    /// The wanted frequency of a pipe over its rank's in equal temperament at A4 = 440 Hz.
    fn ratio(&self, pipe: &Pipe) -> f64 {
        let s = &self.settings;
        let detuned = pipe.chance * f64::from(s.spread);
        match s.notes[pipe.key] {
            0.0 => {
                let class = (usize::from(FIRST_MIDI) + pipe.key) % 12;
                s.a4 / 440.0 * ((s.temperament[class] + detuned) / 1200.0).exp2()
            }
            ratio => ratio * (detuned / 1200.0).exp2(),
        }
    }

    /// Chooses the pipe of the rank that sounds for a key: its own, or under a distant tuning
    /// the one nearest in pitch, so that no pipe is stretched far while the rank has a better one.
    /// False if the rank has none near enough.
    fn build(&mut self, i: usize) -> bool {
        let pipe = &self.pipes[i];
        let semitones = 12.0 * self.ratio(pipe).log2();
        let built = if semitones.abs() <= OWN_PIPE {
            pipe.key
        } else {
            let last = pipe.division.keys() - 1;
            (pipe.key as f64 + semitones)
                .round()
                .clamp(0.0, last as f64) as usize
        };
        let row = pipe.first + built;
        let (pressure, flow) = match pipe.kind {
            PipeKind::Flue => {
                let p = &self.model.flue(0)[row];
                (p.pressure, p.wind_flow)
            }
            PipeKind::Reed => {
                let p = &self.model.reed(0)[row];
                (p.pressure, p.wind_flow)
            }
        };
        let pipe = &mut self.pipes[i];
        pipe.built = built;
        pipe.pressure = pressure as f32;
        pipe.flow = flow as f32;
        (pipe.key as f64 + semitones - built as f64).abs() <= STRETCH
    }

    /// Tunes and voices a pipe's lane. False if the pipe is too short or too long.
    fn voice(&mut self, i: usize) -> bool {
        let wanted = self.ratio(&self.pipes[i]);
        self.pipes[i].ratio = wanted;
        let pipe = self.pipes[i];
        let Some((g, l)) = pipe.lane else {
            return false;
        };
        let row = pipe.first + pipe.built;
        let semitones = pipe.key as f64 - pipe.built as f64 + 12.0 * wanted.log2();
        // a pipe held while its tuning moves far away stops at the limit until its next strike
        let ratio = (semitones.clamp(-STRETCH, STRETCH) / 12.0).exp2();
        match pipe.kind {
            PipeKind::Flue => {
                let p = self.model.flue(self.rate_index)[row];
                let other = 1 - self.rate_index;
                let excess = p.excess(
                    self.calibrated,
                    &self.model.flue(other)[row],
                    self.model.rate(other),
                );
                let p = p.tuned(ratio).at_rate(self.calibrated, self.rate, excess);
                if !(4.0..=self.flues[g].longest()).contains(&p.bore) {
                    return false;
                }
                self.flues[g].set(l, &p, self.settings.breath, pipe.mix);
            }
            PipeKind::Reed => {
                let p = self.model.reed(self.rate_index)[row]
                    .tuned(ratio)
                    .at_rate(self.calibrated, self.rate);
                if !(4.0..=self.reeds[g].longest()).contains(&p.bore)
                    || p.frequency > REED_LIMIT * self.rate
                {
                    return false;
                }
                self.reeds[g].set(l, &p, pipe.mix);
            }
        }
        true
    }

    fn free(&mut self, i: usize) {
        if let Some((g, l)) = self.pipes[i].lane.take() {
            match self.pipes[i].kind {
                PipeKind::Flue => {
                    self.flues[g].mute(l);
                    self.flue_roster.pipes[g][l] = None;
                }
                PipeKind::Reed => {
                    self.reeds[g].mute(l);
                    self.reed_roster.pipes[g][l] = None;
                }
            }
            self.pipes[i].speaking = false;
            self.sounding -= 1;
        }
    }

    fn press(&mut self, code: u8, velocity: f32) {
        let Some((division, key)) = decode(code) else {
            return;
        };
        if std::mem::replace(&mut self.held[division as usize][key], true) {
            return; // a held key has no second strike
        }
        // 2^(touch · (2 − 3 v)) around 8 ms: 4 ms for the fastest key, 32 ms for the slowest.
        let slower = f64::from(self.settings.touch * (2.0 - 3.0 * velocity.clamp(0.0, 1.0)));
        self.touch[division as usize][key] = (VALVE_S * slower.exp2()) as f32;
        self.key_changed(key);
    }

    fn release(&mut self, code: u8) {
        if let Some((division, key)) = decode(code)
            && std::mem::replace(&mut self.held[division as usize][key], false)
        {
            self.key_changed(key);
        }
    }

    /// Couplers join equal keys, so only the pipes of `key` can change.
    fn key_changed(&mut self, key: usize) {
        for i in 0..self.pipes.len() {
            if self.pipes[i].key == key {
                self.decide(i);
            }
        }
    }

    pub fn choke(&mut self, code: u8) {
        self.release(code);
        if let Some((division, key)) = decode(code) {
            for i in 0..self.pipes.len() {
                let pipe = &self.pipes[i];
                if pipe.key == key && self.pulls(division, pipe.division) && !pipe.speaking {
                    self.valve(i, false, CHOKE_S);
                }
            }
        }
    }

    /// Cuts every sound at once and lets go of every key.
    fn silence(&mut self) {
        self.held = [[false; MANUAL_KEYS]; 3];
        for i in 0..self.pipes.len() {
            self.free(i);
        }
        for chest in &mut self.chests {
            chest.reset();
        }
        self.tremulant = Tremulant::default();
        self.swell.reset();
        self.decimators = Default::default();
        self.reeds_ringing = 0;
        self.upsampler = Upsampler::default();
        if let Some(room) = &mut self.room {
            room.reset();
        }
        self.ready = [[0.0; CHUNK * 4]; 2];
        self.ready_len = 0;
        self.ready_at = 0;
        self.quiet_output = true;
        self.gain = self.gain_target;
    }

    fn demand(&self) -> [f64; 3] {
        let mut demand = [0.0; 3];
        let mut add = |roster: &Roster, open: &dyn Fn(usize, usize) -> f32| {
            for (g, lanes) in roster.pipes.iter().enumerate() {
                for (l, pipe) in lanes.iter().enumerate() {
                    if let Some(p) = pipe {
                        let pipe = &self.pipes[usize::from(*p)];
                        demand[pipe.division as usize] += f64::from(pipe.flow * open(g, l));
                    }
                }
            }
        };
        add(&self.flue_roster, &|g, l| self.flues[g].valves.open[l]);
        add(&self.reed_roster, &|g, l| self.reeds[g].valves.open[l]);
        demand
    }

    /// Frees the lanes whose pipes have died away.
    fn retire(&mut self) {
        for kind in [PipeKind::Flue, PipeKind::Reed] {
            let groups = match kind {
                PipeKind::Flue => self.flues.len(),
                PipeKind::Reed => self.reeds.len(),
            };
            for g in 0..groups {
                for l in 0..LANES {
                    let (roster, shut, peak) = match kind {
                        PipeKind::Flue => {
                            let group = &self.flues[g];
                            (
                                &mut self.flue_roster,
                                group.valves.is_shut(l),
                                group.peak[l],
                            )
                        }
                        PipeKind::Reed => {
                            let group = &self.reeds[g];
                            (
                                &mut self.reed_roster,
                                group.valves.is_shut(l),
                                group.peak[l],
                            )
                        }
                    };
                    let Some(pipe) = roster.pipes[g][l] else {
                        continue;
                    };
                    let quiet = &mut roster.quiet[g][l];
                    *quiet = if shut && peak < SILENCE_PA {
                        *quiet + 1
                    } else {
                        0
                    };
                    if *quiet >= QUIET_CHUNKS {
                        self.free(usize::from(pipe));
                    }
                }
            }
        }
    }

    /// Renders the next chunk into `ready`.
    fn advance(&mut self) {
        let dt = CHUNK as f64 / self.rate;
        let s = self.settings;
        let demand = self.demand();
        let mut wind = [0.0; 3];
        for ((wind, chest), demand) in wind.iter_mut().zip(&mut self.chests).zip(demand) {
            *wind = chest.step(demand, f64::from(s.flexibility), dt) as f32;
        }
        wind[Division::Swell as usize] *= self.tremulant.step(
            s.tremulant,
            f64::from(s.tremulant_hz),
            f64::from(s.tremulant_depth),
            dt,
        ) as f32;

        let mut open = [[0.0; CHUNK]; 2];
        let mut boxed = [[0.0; CHUNK]; 2];
        if self.sounding > 0 {
            let mut flue_bus = [[[0.0; LANES]; CHUNK]; BUSES];
            let mut reed_bus = [[[0.0; LANES]; REED_CHUNK]; BUSES];
            self.arch.dispatch(Render {
                flues: &mut self.flues,
                reeds: &mut self.reeds,
                flue_roster: &self.flue_roster,
                reed_roster: &self.reed_roster,
                pipes: &self.pipes,
                wind,
                flue_bus: &mut flue_bus,
                reed_bus: &mut reed_bus,
            });
            let sum = |lanes: &V| lanes.iter().sum::<f32>();
            for i in 0..CHUNK {
                for side in 0..2 {
                    open[side][i] = sum(&flue_bus[side][i]);
                    boxed[side][i] = sum(&flue_bus[2 + side][i]);
                }
            }
            if self.reed_roster.pipes.iter().flatten().any(Option::is_some) {
                self.reeds_ringing = 6; // chunks until the decimator has run empty
            }
            if self.reeds_ringing > 0 {
                self.reduce(&reed_bus, &mut open, &mut boxed);
            }
            self.retire();
        } else if self.reeds_ringing > 0 {
            let silent = [[[0.0; LANES]; REED_CHUNK]; BUSES];
            self.reduce(&silent, &mut open, &mut boxed);
        }
        self.swell.process(s.expression, &mut boxed);
        for (open, boxed) in open.iter_mut().zip(&boxed) {
            for (x, y) in open.iter_mut().zip(boxed) {
                *x += y;
            }
        }
        if let Some(room) = &mut self.room {
            room.process(s.room, s.room_level, &mut open);
        }
        self.finish(&open);
    }

    fn reduce(
        &mut self,
        bus: &Bus<REED_CHUNK>,
        open: &mut [[f32; CHUNK]; 2],
        boxed: &mut [[f32; CHUNK]; 2],
    ) {
        self.reeds_ringing -= 1;
        for (d, out) in [open, boxed].into_iter().enumerate() {
            for i in 0..CHUNK {
                let frame =
                    |j: usize| [0, 1].map(|side| bus[2 * d + side][2 * i + j].iter().sum::<f32>());
                let [l, r] = self.decimators[d].output([frame(0), frame(1)]);
                out[0][i] += l;
                out[1][i] += r;
            }
        }
    }

    fn finish(&mut self, sound: &[[f32; CHUNK]; 2]) {
        let mut any = false;
        let mut n = 0;
        for i in 0..CHUNK {
            self.gain += self.gain_step * (self.gain_target - self.gain);
            let frame = [sound[0][i] * self.gain, sound[1][i] * self.gain];
            any |= frame != [0.0; 2];
            if self.factor == 1 {
                (self.ready[0][n], self.ready[1][n]) = (frame[0], frame[1]);
                n += 1;
            } else {
                for phase in 0..self.factor {
                    let [l, r] = self
                        .upsampler
                        .output(self.factor, (phase == 0).then_some(frame));
                    any |= l != 0.0 || r != 0.0;
                    (self.ready[0][n], self.ready[1][n]) = (l, r);
                    n += 1;
                }
            }
        }
        self.quiet_output = !any;
        self.ready_len = n;
        self.ready_at = 0;
    }
}

impl Processor for PipeOrganEngine {
    fn prepare(&mut self, sample_rate: f64, _max_block: usize) {
        // The trait has no error; an impossible rate leaves the engine as it was.
        let _ = self.activate(sample_rate);
    }

    fn reset(&mut self) {
        self.silence();
    }

    /// The sustain, sostenuto and soft pedals have no counterpart on an organ.
    fn event(&mut self, event: Event) {
        match event {
            Event::NoteOn { key, velocity } => self.press(key, velocity),
            Event::NoteOff { key } => self.release(key),
            Event::AllNotesOff => self.silence(),
            Event::Gain(gain) => self.gain_target = gain,
            Event::Sustain(_) | Event::Sostenuto(_) | Event::Soft(_) => {}
        }
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let _guard = DenormalGuard::new();
        let n = left.len().min(right.len());
        let mut done = 0;
        while done < n {
            if self.ready_at == self.ready_len {
                if self.is_active() {
                    self.advance();
                } else {
                    left[done..].fill(0.0);
                    right[done..].fill(0.0);
                    self.ready_len = 0;
                    self.ready_at = 0;
                    return;
                }
            }
            let take = (n - done).min(self.ready_len - self.ready_at);
            let from = self.ready_at..self.ready_at + take;
            left[done..done + take].copy_from_slice(&self.ready[0][from.clone()]);
            right[done..done + take].copy_from_slice(&self.ready[1][from]);
            self.ready_at += take;
            done += take;
        }
    }

    fn is_active(&self) -> bool {
        self.sounding > 0
            || self.reeds_ringing > 0
            || !self.quiet_output
            || self.room.as_ref().is_some_and(Room::is_active)
            || !self.chests.iter().all(Chest::is_settled)
    }
}
