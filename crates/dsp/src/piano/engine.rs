//! [`PianoEngine`]: events, pedal, dampers, activity and block processing.

use std::sync::Arc;

use instruments_model_format::piano::{FIRST_MIDI, KEYS, PianoModelV5};

use super::attack::AttackBank;
use super::coeffs::{CoeffSet, Settings};
use super::contact;
use super::edits::NoteEdits;
use super::exchange::{AudioExchange, SettingsRequests, Worker};
use super::key::KeyState;
use super::model::{ModelError, PianoModel};
use super::resonator::{self, Decay, MAX_BLOCK, ModeState, Span};
use super::tuning::KeyTargets;
use crate::ftz::DenormalGuard;
use crate::{Event, Processor};

/// A key stops being computed when an upper bound of its output, $\sum \lvert G\rvert\,
/// (\lvert z_r\rvert + \lvert z_i\rvert + \lvert u_r\rvert + \lvert u_i\rvert)$ over its
/// modes ($u$: the pending state of a key in hammer contact), falls below this (−110 dBFS; T-008
/// D5). Checked about once per [`MAX_BLOCK`] samples.
pub const ACTIVITY_THRESHOLD: f32 = 3.162_277_7e-6;
/// Gain smoothing time constant in seconds.
const GAIN_SMOOTH_S: f64 = 0.020;
/// Default rate until `prepare` is called.
const DEFAULT_RATE: f64 = 48_000.0;

/// Playback and damper state of one key, for display.
#[derive(Clone, Copy, Debug)]
pub struct PianoKeyState {
    pub held: bool,
    pub sounding: bool,
    pub undamped: bool,
}

/// The pedals as the engine last received them (T-010), for display.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pedals {
    /// Sustain travel, 0 (up) to 1 (down).
    pub sustain: f32,
    /// Sostenuto down.
    pub sostenuto: bool,
    /// Soft pedal, 0 (up) to 1 (down).
    pub soft: f32,
}

/// How the pedals act (T-010 D1, D4): the half-pedal zone of the sustain travel and the soft
/// pedal's depth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PedalSettings {
    /// Sustain travel below which the dampers rest fully on the strings.
    pub half_start: f32,
    /// Sustain travel above which the dampers are lifted.
    pub half_end: f32,
    /// Level drop of a strike with the soft pedal fully down, dB.
    pub soft_depth_db: f32,
}

impl PedalSettings {
    pub const HALF_START_DEFAULT: f32 = 0.35;
    pub const HALF_END_DEFAULT: f32 = 0.65;
    pub const SOFT_DEPTH_DEFAULT: f32 = 3.0;
    pub const SOFT_DEPTH_MAX: f32 = 12.0;

    /// What the sustain pedal at `travel` leaves of a released key's damping: 1 below the zone,
    /// 0 above it, linear in between. A zone given in reverse order counts from its lower end.
    pub fn rest(&self, travel: f32) -> f32 {
        let (lo, hi) = if self.half_start <= self.half_end {
            (self.half_start, self.half_end)
        } else {
            (self.half_end, self.half_start)
        };
        if travel <= lo {
            1.0
        } else if travel >= hi {
            0.0
        } else {
            (hi - travel) / (hi - lo)
        }
    }
}

impl Default for PedalSettings {
    fn default() -> Self {
        Self {
            half_start: Self::HALF_START_DEFAULT,
            half_end: Self::HALF_END_DEFAULT,
            soft_depth_db: Self::SOFT_DEPTH_DEFAULT,
        }
    }
}

/// The stage-1 piano engine: plays a format-v2 model (see the module docs of `piano`).
///
/// Built off the audio thread with [`PianoEngine::new`]; [`Processor::prepare`] computes the
/// coefficients for the host's rate (allocates); [`Processor::event`] and
/// [`Processor::render`] never allocate, lock or block. `render` sets flush-to-zero for its own
/// duration.
#[derive(Debug)]
pub struct PianoEngine {
    model: Arc<PianoModel>,
    set: Box<CoeffSet>,
    state: ModeState,
    exchange: Option<AudioExchange>,
    worker: Option<Worker>,
    keys: [KeyState; KEYS],
    pedals: Pedals,
    pedal_settings: PedalSettings,
    /// Scratch list of the active keys' spans, capacity [`KEYS`].
    spans: [Span; KEYS],
    arch: pulp::Arch,
    sample_rate: f64,
    gain: f32,
    gain_target: f32,
    gain_coef: f32,
    since_check: usize,
    /// The parametric attack's voices and noise bands (T-063), for models that have one.
    attack: Option<Box<AttackBank>>,
}

impl Clone for PianoEngine {
    /// Copies playback state and coefficients into an independent engine.
    fn clone(&self) -> Self {
        Self {
            model: Arc::clone(&self.model),
            set: self.set.clone(),
            state: self.state.clone(),
            exchange: None,
            worker: None,
            keys: self.keys,
            pedals: self.pedals,
            pedal_settings: self.pedal_settings,
            spans: self.spans,
            arch: self.arch,
            sample_rate: self.sample_rate,
            gain: self.gain,
            gain_target: self.gain_target,
            gain_coef: self.gain_coef,
            since_check: self.since_check,
            attack: self.attack.clone(),
        }
    }
}

impl Drop for PianoEngine {
    fn drop(&mut self) {
        self.stop_worker();
    }
}

impl PianoEngine {
    /// Copies the model into the engine's layout and prepares it for 48 kHz. Allocates.
    pub fn new(model: &PianoModelV5) -> Result<Self, ModelError> {
        Ok(Self::from_model(PianoModel::new(model)?))
    }

    /// An engine for a model already in the engine's layout (for instance one whose `attack`
    /// was set to `None`), prepared for 48 kHz. Allocates.
    pub fn from_model(model: PianoModel) -> Self {
        let mut e = Self {
            model: Arc::new(model),
            set: Box::default(),
            state: ModeState::default(),
            exchange: None,
            worker: None,
            keys: [KeyState::default(); KEYS],
            pedals: Pedals::default(),
            pedal_settings: PedalSettings::default(),
            spans: [Span::default(); KEYS],
            arch: pulp::Arch::new(),
            sample_rate: DEFAULT_RATE,
            gain: 1.0,
            gain_target: 1.0,
            gain_coef: 0.0,
            since_check: 0,
            attack: None,
        };
        e.prepare(DEFAULT_RATE, MAX_BLOCK);
        e
    }

    /// Prepares the engine at the requested settings and starts its worker. Call off the audio
    /// thread. Dropping the engine or preparing it again joins the worker.
    pub fn activate(
        &mut self,
        sample_rate: f64,
        requests: Arc<SettingsRequests>,
    ) -> std::io::Result<()> {
        self.stop_worker();
        let generation = requests.generation();
        let settings = requests.settings();
        let targets = requests.targets(&settings);
        let edits = requests.note_edits();
        self.prepare_settings(sample_rate, settings, targets.as_ref(), Some(&edits));
        let (worker, exchange) = Worker::start(
            Arc::clone(&self.model),
            sample_rate,
            requests,
            generation,
            settings,
            targets,
            edits,
        )?;
        self.worker = Some(worker);
        self.exchange = Some(exchange);
        Ok(())
    }

    fn stop_worker(&mut self) {
        if let Some(worker) = self.worker.take() {
            let exchange = self.exchange.take().expect("active worker has an exchange");
            worker.stop(exchange, std::mem::take(&mut self.set));
        }
    }

    /// Applies a waiting coefficient set at the start of a block. Hosts that split a block
    /// at event offsets call this once, then use [Self::render_segment] for its audio.
    pub fn begin_block(&mut self) {
        if let Some(exchange) = &mut self.exchange
            && exchange.swap(&mut self.set)
        {
            for (i, &muted) in self.set.muted.iter().enumerate() {
                if muted {
                    self.state.zr[i] = 0.0;
                    self.state.zi[i] = 0.0;
                    self.state.ur[i] = 0.0;
                    self.state.ui[i] = 0.0;
                }
            }
        }
    }

    /// Renders a segment using the block's coefficients.
    pub fn render_segment(&mut self, left: &mut [f32], right: &mut [f32]) {
        debug_assert_eq!(left.len(), right.len());
        let _ftz = DenormalGuard::new();
        left.fill(0.0);
        right.fill(0.0);
        for (l, r) in left.chunks_mut(MAX_BLOCK).zip(right.chunks_mut(MAX_BLOCK)) {
            self.render_chunk(l, r);
        }
    }

    fn prepare_settings(
        &mut self,
        sample_rate: f64,
        settings: Settings,
        targets: Option<&KeyTargets>,
        edits: Option<&NoteEdits>,
    ) {
        self.sample_rate = sample_rate;
        *self.set = CoeffSet::build(&self.model, sample_rate, &settings, targets, edits);
        self.state = ModeState::zeros(self.set.bank.len());
        self.gain_coef = (1.0 - (-1.0 / (GAIN_SMOOTH_S * sample_rate)).exp()) as f32;
        self.attack = self
            .model
            .attack
            .as_ref()
            .map(|a| Box::new(AttackBank::new(a, sample_rate)));
        self.reset();
    }

    /// The rate the coefficients were computed for.
    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    /// Number of keys being computed.
    pub fn active_keys(&self) -> usize {
        self.keys.iter().filter(|k| k.active).count()
    }

    /// Current key states in ascending pitch order (A0 through C8).
    pub fn key_states(&self) -> impl ExactSizeIterator<Item = PianoKeyState> + '_ {
        self.keys
            .iter()
            .zip(&self.model.keys)
            .map(|(key, model)| PianoKeyState {
                held: key.held,
                sounding: key.active,
                undamped: key.damping(model.has_damper, self.rest()) == 0.0,
            })
    }

    /// The pedals as last received.
    pub fn pedals(&self) -> Pedals {
        self.pedals
    }

    /// Sets the half-pedal zone and the soft pedal's depth. Real-time safe; the zone applies
    /// from the next chunk, the depth from the next strike.
    pub fn set_pedal_settings(&mut self, settings: PedalSettings) {
        self.pedal_settings = settings;
    }

    /// What the sustain pedal leaves of a released key's damping, 0…1.
    fn rest(&self) -> f32 {
        self.pedal_settings.rest(self.pedals.sustain)
    }

    /// The MIDI velocity at which key `k` sounds when struck at `vel` with the current soft
    /// pedal (T-010 D4): the velocity whose strike level is `soft · depth` dB below that of
    /// `vel`, from the set's level table; `vel` itself while the pedal is up.
    pub fn soft_velocity(&self, k: usize, vel: f64) -> f64 {
        let drop = f64::from(self.pedals.soft * self.pedal_settings.soft_depth_db);
        if drop.is_nan() || drop <= 0.0 {
            return vel;
        }
        self.set.softer(k, vel, drop)
    }

    /// Modes computed per sample while every key is active (padding included).
    pub fn modes(&self) -> usize {
        self.set.bank.len()
    }

    fn silence(&mut self) {
        self.state.zr.fill(0.0);
        self.state.zi.fill(0.0);
        self.state.ur.fill(0.0);
        self.state.ui.fill(0.0);
        self.keys = [KeyState::default(); KEYS];
        self.pedals = Pedals::default();
        self.since_check = 0;
        if let Some(a) = &mut self.attack {
            a.silence();
        }
    }

    /// Immediately silences one key without changing the damper pedal.
    pub fn choke(&mut self, key: u8) {
        if let Some(k) = Self::key_index(key) {
            let span = self.set.spans[k];
            self.state.clear(span);
            self.keys[k] = KeyState {
                caught: self.keys[k].caught,
                ..KeyState::default()
            };
            if let Some(a) = &mut self.attack {
                a.stop(k);
            }
        }
    }

    fn key_index(key: u8) -> Option<usize> {
        PianoModelV5::key_index(key)
    }

    fn note_on(&mut self, k: usize, midi_velocity: f64) {
        let midi_velocity = self.soft_velocity(k, midi_velocity);
        let (j, w, below) = self.model.velocity_weights(midi_velocity);
        let set = &self.set;
        let start = set.spans[k].start;
        for b in start..start + set.modes[k] {
            if set.muted[b] {
                continue;
            }
            let e = set.excite(j, w, below, b);
            // the strike goes to the pending state; a re-strike adds to what is still pending
            // (it follows the new contact) and the mode keeps what it holds
            self.state.ur[b] += 10f64.powf(e / 20.0) as f32;
        }
        // T-047: the instrument's and the note's factor on the contact time
        let factor = set.contact.get(k).copied().unwrap_or(1.0);
        let len = self.model.contact_s(k, midi_velocity) * factor * self.sample_rate;
        // T-063: the attack's voice (re)starts, at the same velocity and with the note's level
        // edit, rising with the same contact as the modes (T-065)
        if let (Some(bank), Some(model)) = (&mut self.attack, &self.model.attack) {
            model.power(
                f64::from(FIRST_MIDI) + k as f64,
                (j, w, below),
                self.model.below_first_db_per_velocity,
                f64::from(set.level.get(k).copied().unwrap_or(0.0)),
                bank.powers_mut(k),
            );
            bank.start(k, len);
        }
        let ks = &mut self.keys[k];
        ks.len = len;
        ks.steps = contact::steps(len);
        ks.step = 0;
        ks.held = true;
        ks.active = true;
    }

    /// Marks keys whose output bound fell below [`ACTIVITY_THRESHOLD`] inactive and zeroes them.
    fn check_activity(&mut self) {
        let b = &mut self.state;
        for (k, ks) in self.keys.iter_mut().enumerate() {
            if !ks.active {
                continue;
            }
            let sp = self.set.spans[k];
            let r = sp.start..sp.start + sp.len;
            let bound: f32 = (b.zr[r.clone()].iter().zip(&b.zi[r.clone()]))
                .zip(b.ur[r.clone()].iter().zip(&b.ui[r.clone()]))
                .zip(&self.set.gain_abs[r])
                .map(|(((zr, zi), (ur, ui)), g)| g * (zr.abs() + zi.abs() + ur.abs() + ui.abs()))
                .sum();
            if bound < ACTIVITY_THRESHOLD {
                b.clear(sp);
                *ks = KeyState {
                    held: ks.held,
                    caught: ks.caught,
                    ..KeyState::default()
                };
            }
        }
    }

    fn render_chunk(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len();
        let mut count = 0;
        let rest = self.rest();
        for (k, ks) in self.keys.iter_mut().enumerate() {
            if !ks.active {
                continue;
            }
            let mut span = self.set.spans[k];
            // T-010 D5: free, damped, or a blend for this chunk
            let w = ks.damping(self.model.keys[k].has_damper, rest);
            span.decay = if w <= 0.0 {
                Decay::Free
            } else if w >= 1.0 {
                Decay::Damped
            } else {
                self.state.blend(&self.set.bank, span, w);
                Decay::Blended
            };
            if ks.in_contact() {
                // T-042: the attack kernel, with the pending state and this key's shares
                let mut shares = [0.0; MAX_BLOCK];
                contact::shares(ks.step, ks.len, &mut shares[..n]);
                resonator::process_attack(
                    self.arch,
                    &self.set.bank,
                    &mut self.state,
                    span,
                    &shares[..n],
                    left,
                    right,
                );
                ks.step = ks.step.saturating_add(n as u32);
                if !ks.in_contact() {
                    // contact over: nothing is pending (the last share took it all)
                    self.state.clear_pending(span);
                }
            } else {
                self.spans[count] = span;
                count += 1;
            }
        }
        resonator::process(
            self.arch,
            &self.set.bank,
            &mut self.state,
            &self.spans[..count],
            left,
            right,
        );
        if let Some(a) = &mut self.attack {
            a.process(left, right);
        }
        if self.gain != 1.0 || self.gain_target != 1.0 {
            for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                self.gain += (self.gain_target - self.gain) * self.gain_coef;
                *l *= self.gain;
                *r *= self.gain;
            }
        }
        self.since_check += left.len();
        if self.since_check >= MAX_BLOCK {
            self.since_check = 0;
            self.check_activity();
        }
    }
}

/// A pedal value clamped to 0…1, NaN as 0.
fn unit(x: f32) -> f32 {
    if x.is_nan() { 0.0 } else { x.clamp(0.0, 1.0) }
}

impl Processor for PianoEngine {
    fn prepare(&mut self, sample_rate: f64, _max_block: usize) {
        self.stop_worker();
        self.prepare_settings(sample_rate, Settings::default(), None, None);
    }

    fn reset(&mut self) {
        self.silence();
        self.gain = self.gain_target;
    }
    fn event(&mut self, event: Event) {
        match event {
            Event::NoteOn { key, velocity } => {
                let Some(k) = Self::key_index(key) else {
                    return;
                };
                // a note-on without velocity is a note-off, as in MIDI
                if velocity <= 0.0 {
                    self.keys[k].held = false;
                } else {
                    self.note_on(k, f64::from(velocity) * 127.0);
                }
            }
            Event::NoteOff { key } => {
                if let Some(k) = Self::key_index(key) {
                    self.keys[k].held = false;
                }
            }
            Event::Sustain(travel) => self.pedals.sustain = unit(travel),
            Event::Sostenuto(down) => {
                // T-010 D3: going down, it catches the dampers that keys hold up now
                if down && !self.pedals.sostenuto {
                    for ks in &mut self.keys {
                        ks.caught = ks.held;
                    }
                } else if !down {
                    for ks in &mut self.keys {
                        ks.caught = false;
                    }
                }
                self.pedals.sostenuto = down;
            }
            Event::Soft(amount) => self.pedals.soft = unit(amount),
            Event::AllNotesOff => self.silence(),
            Event::Gain(g) => self.gain_target = g.max(0.0),
        }
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.begin_block();
        self.render_segment(left, right);
    }

    fn is_active(&self) -> bool {
        self.keys.iter().any(|k| k.active) || self.attack.as_ref().is_some_and(|a| a.is_active())
    }
}

#[cfg(test)]
mod tests;
