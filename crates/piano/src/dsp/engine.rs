//! [`PianoEngine`]: events, pedal, dampers, activity and block processing.

use std::ops::Range;
use std::sync::{Arc, Once};

use crate::model_file::{FIRST_MIDI, KEYS, ModelData, PianoModelV8};

use super::attack::{AttackBank, NoisesModel};
use super::coeffs::{CoeffSet, Settings};
use super::contact;
use super::edits::{NoteEdits, StringEdits};
#[cfg(test)]
use super::exchange::DropProbe;
use super::exchange::{AudioExchange, SettingsRequests, Worker};
use super::key::KeyState;
use super::measured_tasks::{MeasuredTasks, Unit};
use super::model::{KeyModel, ModelError, PianoModel};
use super::parallel::{DEFAULT_MIN_WORK_PER_TASK, Executor, ExternalPoolHandle, RealTimePool};
use super::physical::{BoardResponse, PhysicalCoeffSet, PhysicalEngine, PhysicalModelData};
use super::quality::QualityProfile;
use super::resample::{self, Decimator, QuarterRateUpsampler, Upsampler};
use super::resonator::PAD;
use super::resonator::{self, Decay, MAX_BLOCK, ModeState, Span};
use super::room::Room;
use super::sympathetic::{self, Bridge};
use super::tuning::KeyTargets;
use super::variant::{AttackChoice, Board, EngineVariant, VariantError};
use super::variation::{StrikeDraw, StrikeVariation};
use instruments_dsp::{
    DenormalGuard, Event, Processor, adaptive::AdaptiveController, fade_strikes::FadeStrikes,
    room::RoomTail,
};

/// A key stops being computed when an upper bound of its output, $\sum \lvert G\rvert\,
/// (\lvert z_r\rvert + \lvert z_i\rvert + \lvert u_r\rvert + \lvert u_i\rvert)$ over its
/// modes ($u$: the pending state of a key in hammer contact), falls below this (−110 dBFS; T-008
/// D5). Checked about once per [`MAX_BLOCK`] samples.
pub const ACTIVITY_THRESHOLD: f32 = 3.162_277_7e-6;
const REFERENCE_ACTIVITY_THRESHOLD: f32 = 1e-9;
/// Gain smoothing time constant in seconds.
pub(super) const GAIN_SMOOTH_S: f64 = 0.020;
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

/// The direction of the layout swap's crossfade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fade {
    Idle,
    /// Towards silence; the new layout installs at its end.
    Out,
    /// Back to full level after a reverted swap (review M2).
    In,
}

/// A sample count at a new rate: `samples · scale`, rounded; `u64::MAX` (never) stays never.
pub(crate) fn rescale_samples(samples: u64, scale: f64) -> u64 {
    if samples == u64::MAX || scale == 1.0 || !scale.is_finite() {
        samples
    } else {
        (samples as f64 * scale).round() as u64
    }
}

/// Sustain travel and independent retrigger clocks for down and up edges.
#[derive(Clone, Copy, Debug)]
struct PedalNoiseTracker {
    engaged: bool,
    last_travel: f32,
    samples_since_move: u64,
    samples_since_down: u64,
    samples_since_up: u64,
}

impl Default for PedalNoiseTracker {
    fn default() -> Self {
        Self {
            engaged: false,
            last_travel: 0.0,
            samples_since_move: 0,
            samples_since_down: u64::MAX,
            samples_since_up: u64::MAX,
        }
    }
}

impl PedalNoiseTracker {
    fn advance(&mut self, samples: u64) {
        self.samples_since_move = self.samples_since_move.saturating_add(samples);
        self.samples_since_down = self.samples_since_down.saturating_add(samples);
        self.samples_since_up = self.samples_since_up.saturating_add(samples);
    }
}

/// The measured piano engine: plays a format-v6 model (see the module docs of `piano`).
///
/// Built off the audio thread with [`PianoEngine::new`]; [`Processor::prepare`] computes the
/// coefficients for the host's rate (allocates); [`Processor::event`] and
/// [`Processor::render`] never allocate, lock or block. `render` sets flush-to-zero for its own
/// duration.
///
/// The same type also plays format-v8 `physical` models (T-067): `new` dispatches on the model
/// kind, and every method routes to the [`PhysicalEngine`] core when there is one. The
/// measured-modal path is unchanged in either core's presence.
#[derive(Debug)]
pub struct PianoEngine {
    variant: EngineVariant,
    pool: Option<Arc<RealTimePool>>,
    parallel_min_work: usize,
    measured_tasks: MeasuredTasks,
    model: Arc<PianoModel>,
    set: Arc<CoeffSet>,
    state: ModeState,
    exchange: Option<AudioExchange<CoeffSet>>,
    worker: Option<Worker<CoeffSet>>,
    /// The physical core (T-067); the measured fields above stay at their defaults while it
    /// is `Some`.
    physical: Option<Box<PhysicalEngine>>,
    keys: [KeyState; KEYS],
    pedals: Pedals,
    pedal_settings: PedalSettings,
    sympathetic_amount: f32,
    release_noise_amount: f32,
    pedal_noise_amount: f32,
    /// The longitudinal (phantom) mode amount (T-060); only the physical core uses it.
    phantom_amount: f32,
    /// Small differences between equal strikes (T-130), for either core.
    variation: StrikeVariation,
    pedal_tracker: PedalNoiseTracker,
    /// Uncoupled, non-contact spans. A struck key can contribute both its prefix and rest span.
    spans: [Span; 2 * KEYS],
    coupled_runs: [Range<usize>; KEYS],
    coupled_contacts: [usize; KEYS],
    shares: [[f32; MAX_BLOCK]; KEYS],
    arch: pulp::Arch,
    sample_rate: f64,
    host_rate: f64,
    adaptive: AdaptiveController,
    /// Rendering time and frames of the current host block, observed once at its end (review
    /// M5).
    block_elapsed_s: f64,
    block_frames: usize,
    upsampler: Upsampler,
    decimator: Decimator,
    /// The layout swap's crossfade (T-016 D6): its direction, length and position (the gain
    /// is `fade_pos / fade_len`).
    fade: Fade,
    fade_len: usize,
    fade_pos: usize,
    /// The strikes of a fade-out, replayed on the new set once it is installed (review H2).
    fade_strikes: FadeStrikes,
    /// The ¼-rate sympathetic prefix back to the engine rate (review M7).
    symp_up: QuarterRateUpsampler,
    sample_step: f32,
    gain: f32,
    gain_target: f32,
    gain_coef: f32,
    room: Option<Box<Room>>,
    room_tail: RoomTail,
    since_check: usize,
    /// Shared filterbank for the modeled attack and mechanical noises.
    noise_bank: Option<Box<AttackBank>>,
}

impl Clone for PianoEngine {
    /// Copies playback state and coefficients into an independent engine.
    fn clone(&self) -> Self {
        Self {
            pool: None,
            parallel_min_work: self.parallel_min_work,
            measured_tasks: MeasuredTasks::new(self.model.keys.iter().map(|k| k.modes.len())),
            model: Arc::clone(&self.model),
            set: Arc::new((*self.set).clone()),
            state: {
                let mut state = self.state.clone();
                self.measured_tasks.copy_rest_to(&mut state);
                state
            },
            exchange: None,
            worker: None,
            keys: self.keys,
            pedals: self.pedals,
            pedal_settings: self.pedal_settings,
            sympathetic_amount: self.sympathetic_amount,
            release_noise_amount: self.release_noise_amount,
            pedal_noise_amount: self.pedal_noise_amount,
            variant: self.variant.clone(),
            phantom_amount: self.phantom_amount,
            variation: self.variation,
            pedal_tracker: self.pedal_tracker,
            spans: self.spans,
            coupled_runs: self.coupled_runs.clone(),
            coupled_contacts: self.coupled_contacts,
            shares: self.shares,
            arch: self.arch,
            sample_rate: self.sample_rate,
            host_rate: self.host_rate,
            adaptive: self.adaptive,
            block_elapsed_s: self.block_elapsed_s,
            block_frames: self.block_frames,
            upsampler: self.upsampler.clone(),
            decimator: self.decimator.clone(),
            fade: self.fade,
            fade_len: self.fade_len,
            fade_pos: self.fade_pos,
            fade_strikes: self.fade_strikes.clone(),
            symp_up: self.symp_up.clone(),
            sample_step: self.sample_step,
            gain: self.gain,
            gain_target: self.gain_target,
            gain_coef: self.gain_coef,
            room: self.room.clone(),
            room_tail: self.room_tail,
            since_check: self.since_check,
            noise_bank: self.noise_bank.clone(),
            physical: self.physical.clone(),
        }
    }
}

impl Drop for PianoEngine {
    fn drop(&mut self) {
        self.stop_worker();
    }
}

impl PianoEngine {
    pub const SYMPATHETIC_MIN: f32 = 0.0;
    pub const SYMPATHETIC_MAX: f32 = 2.0;
    pub const SYMPATHETIC_DEFAULT: f32 = 1.0;
    pub const RELEASE_NOISE_MIN: f32 = 0.0;
    pub const RELEASE_NOISE_MAX: f32 = 2.0;
    pub const RELEASE_NOISE_DEFAULT: f32 = 1.0;
    pub const PEDAL_NOISE_MIN: f32 = 0.0;
    pub const PEDAL_NOISE_MAX: f32 = 2.0;
    pub const PEDAL_NOISE_DEFAULT: f32 = 1.0;
    pub const PHANTOM_MIN: f32 = 0.0;
    pub const PHANTOM_MAX: f32 = 2.0;
    pub const PHANTOM_DEFAULT: f32 = 1.0;
    pub const STRIKE_VARIATION_MIN: f32 = 0.0;
    pub const STRIKE_VARIATION_MAX: f32 = 2.0;

    /// Copies the model into the engine's layout and prepares it for 48 kHz. Allocates.
    pub fn new(model: &PianoModelV8) -> Result<Self, ModelError> {
        match Self::with_variant(model, &EngineVariant::default()) {
            Ok(engine) => Ok(engine),
            Err(VariantError::Model(error)) => Err(error),
            Err(VariantError::MissingBoardResponse) => Err(ModelError::MissingBoardResponse),
            Err(error) => unreachable!("the fitted variant is always compatible: {error}"),
        }
    }

    /// Builds the selected variant at 48 kHz. Call off the audio thread.
    pub fn with_variant(
        model: &PianoModelV8,
        variant: &EngineVariant,
    ) -> Result<Self, VariantError> {
        if matches!(model.data(), ModelData::Measured(_)) {
            if *variant != EngineVariant::default() {
                return Err(VariantError::MeasuredModal);
            }
            return Ok(Self::from_model(PianoModel::new(model)?));
        }
        use crate::model_file::FittedBoard;

        let fitted = model.manifest().attack.as_ref().map(|a| a.fitted_for_board);
        let board = match (variant.board, fitted) {
            (Board::Fitted, Some(FittedBoard::Convolution)) => Board::Convolution,
            (Board::Fitted, _) => Board::Modal,
            (board, _) => board,
        };
        let convolution = board == Board::Convolution;
        let response = if convolution {
            Some(BoardResponse::from_model(model).ok_or(VariantError::MissingBoardResponse)?)
        } else {
            None
        };
        if variant.attack == AttackChoice::Fitted
            && fitted.is_some_and(|board| (board == FittedBoard::Convolution) != convolution)
        {
            return Err(VariantError::AttackBoardMismatch);
        }
        let mut data = PhysicalModelData::new(model)?;
        match &variant.attack {
            AttackChoice::Fitted => {}
            AttackChoice::Off => data.attack = None,
            AttackChoice::T063 => return Err(VariantError::UnresolvedAttack),
            AttackChoice::Table(table) => {
                let channels = model.manifest().channels;
                if table.channels != channels {
                    return Err(VariantError::AttackChannels {
                        model: channels,
                        table: table.channels,
                    });
                }
                if !table.is_valid() {
                    return Err(VariantError::InvalidAttackTable);
                }
                if data.attack_layers.is_empty() {
                    return Err(VariantError::MissingAttackGrid);
                }
                if !data.attack_layers.starts_with(&table.velocity_knots) {
                    return Err(VariantError::AttackVelocityKnots);
                }
                // A shorter table holds its last row above the last matching velocity knot.
                data.attack_layers.truncate(table.layers);
                data.attack = Some((**table).clone());
            }
        }
        Ok(Self::from_physical_variant(
            data,
            variant.clone(),
            board,
            response,
        ))
    }

    /// The variant chosen when constructing the engine.
    pub fn variant(&self) -> &EngineVariant {
        &self.variant
    }

    /// An engine for a model already in the engine's layout (for instance one whose `attack`
    /// was set to `None`), prepared for 48 kHz. Allocates.
    pub fn from_model(model: PianoModel) -> Self {
        let mut e = Self {
            pool: None,
            parallel_min_work: DEFAULT_MIN_WORK_PER_TASK,
            measured_tasks: MeasuredTasks::new(model.keys.iter().map(|k| k.modes.len())),
            model: Arc::new(model),
            set: Arc::default(),
            state: ModeState::default(),
            exchange: None,
            worker: None,
            physical: None,
            keys: [KeyState::default(); KEYS],
            pedals: Pedals::default(),
            pedal_settings: PedalSettings::default(),
            sympathetic_amount: Self::SYMPATHETIC_DEFAULT,
            release_noise_amount: Self::RELEASE_NOISE_DEFAULT,
            pedal_noise_amount: Self::PEDAL_NOISE_DEFAULT,
            variant: EngineVariant::default(),
            phantom_amount: Self::PHANTOM_DEFAULT,
            variation: StrikeVariation::default(),
            pedal_tracker: PedalNoiseTracker::default(),
            spans: [Span::default(); 2 * KEYS],
            coupled_runs: std::array::from_fn(|_| 0..0),
            coupled_contacts: [0; KEYS],
            shares: [[0.0; MAX_BLOCK]; KEYS],
            arch: pulp::Arch::new(),
            sample_rate: DEFAULT_RATE,
            host_rate: Default::default(),
            adaptive: Default::default(),
            block_elapsed_s: 0.0,
            block_frames: 0,
            upsampler: Default::default(),
            decimator: Default::default(),
            fade: Fade::Idle,
            fade_len: 1,
            fade_pos: 0,
            fade_strikes: FadeStrikes::default(),
            symp_up: Default::default(),
            sample_step: (1.0 / DEFAULT_RATE) as f32,
            gain: 1.0,
            gain_target: 1.0,
            gain_coef: 0.0,
            room: None,
            room_tail: RoomTail::Full,
            since_check: 0,
            noise_bank: None,
        };
        e.prepare(DEFAULT_RATE, MAX_BLOCK);
        e
    }

    /// An engine for a physical model already in the engine's layout (for instance one whose
    /// `attack` was set to `None`), prepared for 48 kHz. Allocates.
    pub fn from_physical(model: PhysicalModelData) -> Self {
        Self::from_physical_variant(model, EngineVariant::default(), Board::Modal, None)
    }

    fn from_physical_variant(
        model: PhysicalModelData,
        variant: EngineVariant,
        board: Board,
        response: Option<BoardResponse>,
    ) -> Self {
        let mut e = Self::from_model(empty_measured_model());
        let mut core = Box::new(PhysicalEngine::new(Arc::new(model), board));
        core.board_response = response.map(Arc::new);
        e.physical = Some(core);
        e.variant = variant;
        e.set_phantom_amount(Self::PHANTOM_DEFAULT);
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
        let settings = requests.build_settings();
        let targets = requests.targets(&settings);
        let edits = requests.note_edits();
        let string_edits = requests.string_edits();
        self.prepare_settings(
            sample_rate,
            settings,
            targets.as_ref(),
            Some(&edits),
            Some(&string_edits),
        );
        self.room = match Room::selected(sample_rate, self.room_tail) {
            Ok(room) => Some(Box::new(room)),
            Err(error) => {
                static WARN: Once = Once::new();
                WARN.call_once(|| {
                    eprintln!("Instruments Piano: room unavailable at {sample_rate} Hz: {error}");
                });
                None
            }
        };
        if let Some(core) = &mut self.physical {
            let model = Arc::clone(&core.model);
            let board = core.board;
            let mut board_worker = core.board_worker();
            let rate = sample_rate;
            let (worker, exchange) = Worker::start(
                requests,
                generation,
                settings,
                targets,
                edits,
                string_edits,
                true,
                move |req| {
                    let mut next = PhysicalCoeffSet::build_for_board(
                        &model,
                        board,
                        rate,
                        req.settings,
                        req.targets,
                        Some(req.edits),
                        Some(req.string_edits),
                    );
                    if let Some(worker) = &mut board_worker {
                        worker.prepare(next.engine_rate, next.rate_factor, next.oversample);
                    }
                    next.offline = req.offline;
                    Arc::new(next)
                },
            )?;
            core.worker = Some(worker);
            core.exchange = Some(exchange);
        } else {
            let model = Arc::clone(&self.model);
            let rate = sample_rate;
            let (worker, exchange) = Worker::start(
                requests,
                generation,
                settings,
                targets,
                edits,
                string_edits,
                false,
                move |req| {
                    let mut next =
                        CoeffSet::build(&model, rate, req.settings, req.targets, Some(req.edits));
                    next.offline = req.offline;
                    #[cfg(test)]
                    {
                        next.drop_probe = Some(DropProbe::build(req.stats));
                    }
                    Arc::new(next)
                },
            )?;
            self.worker = Some(worker);
            self.exchange = Some(exchange);
        }
        Ok(())
    }

    fn stop_worker(&mut self) {
        if let Some(worker) = self.worker.take() {
            let exchange = self.exchange.take().expect("active worker has an exchange");
            worker.stop(exchange, std::mem::take(&mut self.set));
        }
        if let Some(core) = &mut self.physical
            && let Some(worker) = core.worker.take()
        {
            let exchange = core.exchange.take().expect("active worker has an exchange");
            worker.stop(exchange, std::mem::take(&mut core.coeff));
        }
    }

    /// Applies a waiting coefficient set at the start of a block. Hosts that split a block
    /// at event offsets call this once, then use [Self::render_segment] for its audio.
    ///
    /// A set with a new layout waits for a 20 ms fade-out while anything sounds (T-016 D6); one
    /// built for offline rendering is installed at once (D7, review H2). A set that returns to
    /// the current layout during the fade-out cancels it, and the level rises back over the
    /// same ramp (review M2). Also closes the previous host block's load measurement if the
    /// host did not call [`Self::end_block`].
    pub fn begin_block(&mut self) {
        self.end_block();
        let next = match &mut self.physical {
            Some(c) => c
                .exchange
                .as_mut()
                .and_then(|x| x.pending())
                .map(|next| (next.layout_hash != c.coeff.layout_hash, next.offline)),
            None => self
                .exchange
                .as_mut()
                .and_then(|x| x.pending())
                .map(|next| (next.layout_hash != self.set.layout_hash, next.offline)),
        };
        let Some((layout, off)) = next else { return };
        if layout && !off && self.is_active() {
            match self.fade {
                Fade::Out => {}
                Fade::In => self.fade = Fade::Out,
                Fade::Idle => {
                    self.fade = Fade::Out;
                    self.fade_len = self.fade_total();
                    self.fade_pos = self.fade_len;
                }
            }
            return;
        }
        if layout {
            self.fade = Fade::Idle;
        } else if self.fade == Fade::Out {
            // The old layout stays: the strikes of the fade already sound on it.
            self.fade = Fade::In;
            self.fade_strikes.clear();
        }
        self.install(layout);
    }

    /// Ends a host block: observes its rendering load once for the adaptive quality (review
    /// M5). [`Processor::render`] calls it; hosts that split a block call it after the block's
    /// last [`Self::render_segment`] (or leave it to the next [`Self::begin_block`]).
    pub fn end_block(&mut self) {
        let frames = std::mem::take(&mut self.block_frames);
        let elapsed = std::mem::take(&mut self.block_elapsed_s);
        if frames == 0 || !self.adaptive.enabled || self.adaptive.externally_timed {
            return;
        }
        let budget = frames as f64 / self.host_rate;
        self.adaptive
            .observe((elapsed / budget) as f32, budget as f32);
    }

    fn fade_total(&self) -> usize {
        ((0.020 * self.host_rate).round() as usize).max(1)
    }

    fn install(&mut self, layout: bool) {
        self.measured_tasks.collect_rest(&mut self.state);
        let old_rate = self.engine_sample_rate();
        let swapped = match self.physical.as_mut() {
            Some(core) => {
                let swapped = core.exchange.as_mut().is_some_and(|exchange| {
                    exchange.swap(&mut core.coeff, |old, next| {
                        if layout {
                            std::mem::swap(&mut next.replacement_noise, &mut core.noise_bank);
                            std::mem::swap(&mut next.replacement_noise, &mut old.replacement_noise);
                        }
                    })
                });
                if swapped {
                    if layout {
                        core.install_layout();
                    } else {
                        core.apply_swap();
                    }
                }
                swapped
            }
            None => {
                let swapped = self.exchange.as_mut().is_some_and(|exchange| {
                    exchange.swap(&mut self.set, |old, next| {
                        if layout {
                            std::mem::swap(&mut next.replacement_noise, &mut self.noise_bank);
                            std::mem::swap(&mut next.replacement_noise, &mut old.replacement_noise);
                        }
                    })
                });
                if swapped {
                    for (i, &muted) in self.set.muted.iter().enumerate() {
                        if muted {
                            self.state.zr[i] = 0.0;
                            self.state.zi[i] = 0.0;
                            self.state.ur[i] = 0.0;
                            self.state.ui[i] = 0.0;
                        }
                    }
                }
                swapped
            }
        };
        if layout && swapped {
            self.set_clock();
            let scale = self.engine_sample_rate() / old_rate;
            self.clear_for_layout_swap(scale);
            self.replay_fade_strikes();
        }
        self.update_adaptive();
    }

    /// Silences what sounds for a new layout (review H1): every mode, the board, the noise
    /// voices and the resamplers' histories. The pedals, the keys that are down and the dampers
    /// the sostenuto holds stay as they are; held keys' ages are rescaled by `scale` (new engine
    /// rate over the old), as are the pedal noise clocks. Never allocates.
    fn clear_for_layout_swap(&mut self, scale: f64) {
        self.upsampler = Default::default();
        self.decimator = Default::default();
        self.symp_up = Default::default();
        match self.physical.as_mut() {
            Some(core) => core.clear_for_layout_swap(scale),
            None => {
                self.state.zr.fill(0.0);
                self.state.zi.fill(0.0);
                self.state.ur.fill(0.0);
                self.state.ui.fill(0.0);
                for ks in &mut self.keys {
                    *ks = KeyState {
                        held: ks.held,
                        caught: ks.caught,
                        strike_vel: ks.strike_vel,
                        hold_samples: rescale_samples(ks.hold_samples, scale),
                        ..KeyState::default()
                    };
                }
                if let Some(a) = &mut self.noise_bank {
                    a.silence();
                }
            }
        }
        let t = &mut self.pedal_tracker;
        t.samples_since_move = rescale_samples(t.samples_since_move, scale);
        t.samples_since_down = rescale_samples(t.samples_since_down, scale);
        t.samples_since_up = rescale_samples(t.samples_since_up, scale);
        self.since_check = 0;
    }

    /// Strikes again, on the set just installed, the keys struck during its fade-out (review
    /// H2), and releases those that ring on without their key (T-118) without re-firing
    /// key-release noise (review M2). Never allocates.
    fn replay_fade_strikes(&mut self) {
        let mut strikes = std::mem::take(&mut self.fade_strikes);
        let Pedals {
            soft, sostenuto, ..
        } = self.pedals;
        // The swap kept the sostenuto pedal and the dampers it holds, so the order in which
        // the strikes come does not matter here.
        strikes.replay(
            soft,
            sostenuto,
            |_| false,
            |event| match event {
                Event::NoteOff { key } => self.release_silent(key),
                other => self.event(other),
            },
        );
    }

    /// Whether the sustain pedal's noise-trigger hysteresis tracker is currently engaged.
    pub fn sustain_engaged(&self) -> bool {
        self.pedal_tracker.engaged
    }

    /// Sets the sustain pedal position silently, preserving `engaged` inside the `(up, down)`
    /// hysteresis band so a fresh engine installed mid-pedal neither thumps nor misses the
    /// later pedal-up edge (T-118, review M2).
    pub fn set_sustain(&mut self, travel: f32, engaged: bool) {
        let travel = unit(travel);
        let lo = self
            .pedal_settings
            .half_start
            .min(self.pedal_settings.half_end);
        let up = (lo - 0.05).clamp(0.02, 0.90);
        let down = (lo + 0.05).clamp(up + 0.04, 0.98);
        self.pedals.sustain = travel;
        self.pedal_tracker.last_travel = travel;
        self.pedal_tracker.engaged = if travel >= down {
            true
        } else if travel <= up {
            false
        } else {
            engaged
        };
    }

    /// Lifts `key` without emitting key-release noise, for replaying notes already released
    /// during a fade-out (T-118, review M2).
    pub fn release_silent(&mut self, key: u8) {
        let Some(k) = Self::key_index(key) else {
            return;
        };
        match self.physical.as_mut() {
            Some(core) => core.note_off(k, 0.0),
            None => self.keys[k].held = false,
        }
    }

    /// Whether the sostenuto pedal holds up the damper of MIDI key `key`.
    pub fn caught(&self, key: u8) -> bool {
        Self::key_index(key).is_some_and(|k| match self.physical.as_ref() {
            Some(core) => core.caught(k),
            None => self.keys[k].caught,
        })
    }

    /// Whether the string of MIDI key `key` can ring without its key held down: it has no
    /// damper, the sostenuto holds it, or the sustain pedal lifts it at least partly.
    pub fn rings_released(&self, key: u8) -> bool {
        let Some(k) = Self::key_index(key) else {
            return false;
        };
        let has_damper = match self.physical.as_ref() {
            Some(core) => core.coeff.has_damper[k],
            None => self.model.keys[k].has_damper,
        };
        !has_damper || self.rest() < 1.0 || self.caught(key)
    }

    /// Jumps to a gain without smoothing, for an engine that has not sounded yet.
    pub fn set_gain(&mut self, gain: f32) {
        self.event(Event::Gain(gain));
        self.gain = self.gain_target;
    }

    fn set_clock(&mut self) {
        self.sample_rate = self.engine_sample_rate();
        self.sample_step = (1. / self.sample_rate) as f32;
        self.gain_coef = (1. - (-1. / (GAIN_SMOOTH_S * self.sample_rate)).exp()) as f32;
    }
    fn update_adaptive(&mut self) {
        let enabled = self.effective_quality().adaptive_quality;
        if enabled != self.adaptive.enabled {
            self.adaptive = Default::default();
            self.adaptive.enabled = enabled;
        }
    }
    pub fn prepare_with_settings(&mut self, rate: f64, settings: Settings) {
        self.stop_worker();
        self.prepare_settings(rate, settings, None, None, None);
    }
    pub fn host_sample_rate(&self) -> f64 {
        self.host_rate
    }
    pub fn engine_sample_rate(&self) -> f64 {
        self.physical
            .as_ref()
            .map_or(self.set.engine_rate, |c| c.coeff.engine_rate)
    }
    pub fn rate_factor(&self) -> usize {
        self.physical
            .as_ref()
            .map_or(self.set.rate_factor, |c| c.coeff.rate_factor)
    }
    /// Physical engine ticks per host sample when oversampling is enabled.
    pub fn oversample_factor(&self) -> usize {
        self.physical.as_ref().map_or(1, |c| c.coeff.oversample)
    }
    /// Output latency in host samples introduced by Reference-tier oversampling (`0` on live tiers).
    pub fn latency_samples(&self) -> usize {
        if self.oversample_factor() > 1 {
            Decimator::LATENCY_HOST_SAMPLES
        } else {
            0
        }
    }

    pub fn total_bank_modes(&self) -> usize {
        self.physical
            .as_ref()
            .map_or(self.set.real_mode_count, |c| c.coeff.real_mode_count)
    }
    pub fn effective_quality(&self) -> QualityProfile {
        self.physical
            .as_ref()
            .map_or(self.set.quality, |c| c.coeff.quality)
    }
    pub fn effective_cull_db(&self) -> f32 {
        (self.effective_quality().cull_db + self.adaptive.boost_db).min(-40.)
    }
    pub fn adaptive_boost_db(&self) -> f32 {
        self.adaptive.boost_db
    }
    /// Supplies a host-measured load instead of timing subsequent segments locally.
    /// This also permits deterministic playback against a recorded series of load reports.
    pub fn observe_block_load(&mut self, load: f32, seconds: f32) {
        if self.adaptive.enabled && load.is_finite() && seconds.is_finite() && seconds > 0. {
            self.adaptive.externally_timed = true;
        }
        self.adaptive.observe(load, seconds)
    }
    pub fn active_resonators(&self) -> usize {
        if let Some(c) = &self.physical {
            return c.active_resonators();
        }
        self.keys
            .iter()
            .enumerate()
            .map(|(k, ks)| {
                (if ks.active || ks.symp_active {
                    self.set.symp_ranges[k].len()
                } else {
                    0
                }) + if ks.active {
                    ks.active_rest_len.min(self.set.rest_modes[k])
                } else {
                    0
                }
            })
            .sum()
    }

    /// Reconfigures dedicated workers off the audio thread.
    pub fn set_threads(&mut self, threads: usize) -> std::io::Result<()> {
        if threads.clamp(1, super::MAX_THREADS) != self.threads() {
            self.pool = if threads <= 1 {
                None
            } else {
                Some(Arc::new(RealTimePool::new(threads)?))
            };
        }
        Ok(())
    }

    pub fn threads(&self) -> usize {
        self.pool.as_deref().map_or(1, RealTimePool::threads)
    }

    pub fn set_parallel_min_work(&mut self, min_work: usize) {
        self.parallel_min_work = min_work.max(1);
    }

    pub fn event(&mut self, event: Event) {
        <Self as Processor>::event(self, event);
    }

    pub fn render_segment_with_external(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        handle: &ExternalPoolHandle,
        mut dispatch: impl FnMut(usize) -> bool,
    ) {
        // Preserve ownership of engine state even if a Rust host unwinds through its
        // dispatch closure. Finish the segment before returning the panic to the host.
        let mut failure = None;
        self.render_using(
            left,
            right,
            &mut Executor::External(handle, &mut |n| {
                if failure.is_some() {
                    return false;
                }
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| dispatch(n))) {
                    Ok(answer) => answer,
                    Err(payload) => {
                        failure = Some(payload);
                        false
                    }
                }
            }),
        );
        if let Some(payload) = failure {
            std::panic::resume_unwind(payload);
        }
    }

    /// Renders a segment using the block's coefficients.
    pub fn render_segment(&mut self, left: &mut [f32], right: &mut [f32]) {
        let pool = self.pool.clone();
        self.render_using(
            left,
            right,
            &mut pool
                .as_deref()
                .map_or(Executor::Inline, Executor::Dedicated),
        );
    }

    fn render_using(&mut self, left: &mut [f32], right: &mut [f32], executor: &mut Executor) {
        debug_assert_eq!(left.len(), right.len());
        let _ftz = DenormalGuard::new();
        left.fill(0.0);
        right.fill(0.0);
        let start = (self.adaptive.enabled && !self.adaptive.externally_timed)
            .then(std::time::Instant::now);
        let mut offset = 0;
        while offset < left.len() {
            let factor = self.rate_factor();
            let oversample = self.oversample_factor();
            let remaining = if self.fade == Fade::Out {
                self.fade_pos
            } else {
                usize::MAX
            };
            let n = (left.len() - offset)
                .min(MAX_BLOCK / oversample)
                .min(remaining);
            let (l, r) = (
                &mut left[offset..offset + n],
                &mut right[offset..offset + n],
            );
            if oversample > 1 {
                debug_assert_eq!((factor, oversample), (1, 2));
                let ticks = n * oversample;
                let (mut il, mut ir) = ([0.; MAX_BLOCK], [0.; MAX_BLOCK]);
                self.render_chunk(&mut il[..ticks], &mut ir[..ticks], executor);
                for (i, (l, r)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
                    let j = 2 * i;
                    [*l, *r] = self
                        .decimator
                        .output([[il[j], ir[j]], [il[j + 1], ir[j + 1]]]);
                }
            } else if factor == 1 {
                self.render_chunk(l, r, executor);
            } else {
                let phase = self.upsampler.phase();
                let ticks = (n + phase).div_ceil(factor) - usize::from(phase > 0);
                let (mut il, mut ir) = ([0.; MAX_BLOCK], [0.; MAX_BLOCK]);
                self.render_chunk(&mut il[..ticks], &mut ir[..ticks], executor);
                let mut i = 0;
                for (l, r) in l.iter_mut().zip(r.iter_mut()) {
                    let sample = (self.upsampler.phase() == 0).then(|| {
                        let frame = [il[i], ir[i]];
                        i += 1;
                        frame
                    });
                    [*l, *r] = self.upsampler.output(factor, sample);
                }
            }
            match self.fade {
                Fade::Idle => {}
                Fade::Out => {
                    let total = self.fade_len as f32;
                    for (l, r) in l.iter_mut().zip(r) {
                        let gain = self.fade_pos as f32 / total;
                        *l *= gain;
                        *r *= gain;
                        self.fade_pos -= 1;
                    }
                    if self.fade_pos == 0 {
                        self.fade = Fade::Idle;
                        let old_rate = self.engine_sample_rate();
                        self.install(true);
                        if self.physical.as_ref().is_some_and(|core| {
                            core.keeps_board_tail(self.engine_sample_rate() / old_rate)
                        }) {
                            self.fade = Fade::In;
                        }
                    }
                }
                Fade::In => {
                    let total = self.fade_len as f32;
                    for (l, r) in l.iter_mut().zip(r) {
                        if self.fade_pos >= self.fade_len {
                            break;
                        }
                        let gain = self.fade_pos as f32 / total;
                        *l *= gain;
                        *r *= gain;
                        self.fade_pos += 1;
                    }
                    if self.fade_pos >= self.fade_len {
                        self.fade = Fade::Idle;
                    }
                }
            }
            offset += n;
        }
        if let Some(room) = &mut self.room {
            room.process(left, right);
        }
        if let Some(start) = start {
            self.block_elapsed_s += start.elapsed().as_secs_f64();
        }
        self.block_frames += left.len();
    }

    fn prepare_settings(
        &mut self,
        sample_rate: f64,
        settings: Settings,
        targets: Option<&KeyTargets>,
        edits: Option<&NoteEdits>,
        string_edits: Option<&StringEdits>,
    ) {
        self.measured_tasks.collect_rest(&mut self.state);
        self.room = None;
        self.host_rate = sample_rate;
        resample::init();
        self.fade = Fade::Idle;
        self.fade_strikes.clear();
        self.block_elapsed_s = 0.0;
        self.block_frames = 0;
        if let Some(core) = &mut self.physical {
            core.prepare(sample_rate, &settings, targets, edits, string_edits);
        } else {
            self.set = Arc::new(CoeffSet::build(
                &self.model,
                sample_rate,
                &settings,
                targets,
                edits,
            ));
            let modes: usize = self.model.keys.iter().map(|key| key.modes.len()).sum();
            self.state = ModeState::with_sympathetic_prefix(
                modes + (KEYS + 1) * PAD,
                modes.div_ceil(PAD) * PAD,
            );
            self.noise_bank = Arc::get_mut(&mut self.set)
                .unwrap()
                .replacement_noise
                .take();
        }
        self.set_clock();
        self.adaptive = Default::default();
        self.update_adaptive();
        self.reset();
    }

    pub fn sample_rate(&self) -> f64 {
        self.host_sample_rate()
    }

    /// Number of struck keys whose modes are still ringing.
    pub fn active_keys(&self) -> usize {
        match self.physical.as_ref() {
            Some(core) => core.active_keys(),
            None => self.keys.iter().filter(|k| k.struck).count(),
        }
    }

    /// Current key states in ascending pitch order (A0 through C8).
    pub fn key_states(&self) -> impl ExactSizeIterator<Item = PianoKeyState> + '_ {
        let states = match self.physical.as_ref() {
            Some(core) => core.key_states(self.rest()),
            None => std::array::from_fn(|k| {
                let key = &self.keys[k];
                PianoKeyState {
                    held: key.held,
                    sounding: key.struck,
                    undamped: key.damping(self.model.keys[k].has_damper, self.rest()) == 0.0,
                }
            }),
        };
        states.into_iter()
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

    /// Sets the room switch and level in dB. Applies on the next rendered segment.
    pub fn set_room(&mut self, enabled: bool, level_db: f32) {
        if let Some(room) = &mut self.room {
            room.set(enabled, level_db);
        }
    }

    /// Selects the SSM room (`true`) or the convolution. Applies on the next rendered segment.
    pub fn set_room_engine(&mut self, ssm: bool) {
        if let Some(room) = &mut self.room {
            room.set_engine(ssm);
        }
    }

    /// Select the room tail for the next activation. `Ssm` starts on the SSM room.
    pub fn set_room_tail(&mut self, tail: RoomTail) {
        self.room_tail = tail;
    }

    /// Identify the selected room engine, if the room was built.
    pub fn room_is_ssm(&self) -> Option<bool> {
        self.room.as_deref().map(Room::is_ssm)
    }

    /// Return the current room switch and wet tail length, if the room was built.
    #[doc(hidden)]
    pub fn room_configuration(&self) -> Option<(bool, usize)> {
        self.room.as_deref().map(Room::configuration)
    }

    /// Starts at the room settings loaded before activation, without a switch ramp.
    pub(crate) fn initialize_room(&mut self, enabled: bool, level_db: f32) {
        if let Some(room) = &mut self.room {
            room.initialize(enabled, level_db);
        }
    }

    /// Sets the dimensionless bridge amount for the next chunk. Real-time safe.
    pub fn set_sympathetic_amount(&mut self, amount: f32) {
        self.sympathetic_amount = if amount.is_nan() {
            Self::SYMPATHETIC_MIN
        } else {
            amount.clamp(Self::SYMPATHETIC_MIN, Self::SYMPATHETIC_MAX)
        };
    }

    pub fn sympathetic_amount(&self) -> f32 {
        self.sympathetic_amount
    }

    /// Sets the release noise amplitude multiplier. Applies from the next segment.
    pub fn set_release_noise_amount(&mut self, amount: f32) {
        self.release_noise_amount = if amount.is_nan() {
            Self::RELEASE_NOISE_MIN
        } else {
            amount.clamp(Self::RELEASE_NOISE_MIN, Self::RELEASE_NOISE_MAX)
        };
    }

    pub fn release_noise_amount(&self) -> f32 {
        self.release_noise_amount
    }

    /// Sets the pedal noise amplitude multiplier. Applies from the next segment.
    pub fn set_pedal_noise_amount(&mut self, amount: f32) {
        self.pedal_noise_amount = if amount.is_nan() {
            Self::PEDAL_NOISE_MIN
        } else {
            amount.clamp(Self::PEDAL_NOISE_MIN, Self::PEDAL_NOISE_MAX)
        };
    }

    pub fn pedal_noise_amount(&self) -> f32 {
        self.pedal_noise_amount
    }

    /// How much equal strikes differ (T-130): 0 not at all, 1 as measured. Applies from the next
    /// strike.
    pub fn set_strike_variation(&mut self, amount: f32) {
        self.variation.set_amount(if amount.is_nan() {
            0.0
        } else {
            f64::from(amount.clamp(Self::STRIKE_VARIATION_MIN, Self::STRIKE_VARIATION_MAX))
        });
    }

    pub fn strike_variation(&self) -> f32 {
        self.variation.amount() as f32
    }

    /// Sets the longitudinal (phantom) mode amount of the physical core (T-060): 0 silences
    /// the phantom path (its resonator states zero from the next chunk), 1 the model as
    /// fitted, 2 double its residual. `NaN` as 0, clamped to `0..=2`. Real-time safe; applies
    /// from the next chunk. The no-phantom variant fixes the amount at zero.
    pub fn set_phantom_amount(&mut self, amount: f32) {
        self.phantom_amount = if !self.variant.phantom || amount.is_nan() {
            Self::PHANTOM_MIN
        } else {
            amount.clamp(Self::PHANTOM_MIN, Self::PHANTOM_MAX)
        };
    }

    /// The longitudinal (phantom) mode amount (T-060).
    pub fn phantom_amount(&self) -> f32 {
        self.phantom_amount
    }

    /// What the sustain pedal leaves of a released key's damping, 0…1.
    fn rest(&self) -> f32 {
        self.pedal_settings.rest(self.pedals.sustain)
    }

    /// The MIDI velocity at which key `k` sounds when struck at `vel` with the current soft
    /// pedal (T-010 D4): the velocity whose strike level is `soft · depth` dB below that of
    /// `vel`, from the set's level table; `vel` itself while the pedal is up.
    pub fn soft_velocity(&self, k: usize, vel: f64) -> f64 {
        if self.physical.is_some() {
            // The physical una corda is part of the strike (T-067 D4 b), not a velocity shift.
            return vel;
        }
        let drop = f64::from(self.pedals.soft * self.pedal_settings.soft_depth_db);
        if drop.is_nan() || drop <= 0.0 {
            return vel;
        }
        self.set.softer(k, vel, drop)
    }

    /// Modes computed per sample while every key is active (padding included).
    pub fn modes(&self) -> usize {
        match self.physical.as_ref() {
            Some(core) => core.coeff.total,
            None => self.set.bank.len(),
        }
    }

    fn silence(&mut self) {
        if let Some(room) = &mut self.room {
            room.reset();
        }
        self.measured_tasks.collect_rest(&mut self.state);
        self.upsampler = Default::default();
        self.decimator = Default::default();
        self.symp_up = Default::default();
        self.fade_strikes.clear();
        self.variation.reset();
        match self.physical.as_mut() {
            Some(core) => core.silence(),
            None => {
                self.state.zr.fill(0.0);
                self.state.zi.fill(0.0);
                self.state.ur.fill(0.0);
                self.state.ui.fill(0.0);
                self.keys = [KeyState::default(); KEYS];
                if let Some(a) = &mut self.noise_bank {
                    a.silence();
                }
            }
        }
        self.pedals = Pedals::default();
        self.pedal_tracker = PedalNoiseTracker::default();
        self.since_check = 0;
    }

    /// Immediately silences one key without changing the damper pedal.
    pub fn choke(&mut self, key: u8) {
        self.measured_tasks.collect_rest(&mut self.state);
        let Some(k) = Self::key_index(key) else {
            return;
        };
        self.fade_strikes.forget(key);
        match self.physical.as_mut() {
            Some(core) => core.choke(k),
            None => {
                self.state.clear(self.set.symp_ranges[k].clone().into());
                self.state.clear(self.set.rest_spans[k]);
                self.keys[k] = KeyState {
                    caught: self.keys[k].caught,
                    ..KeyState::default()
                };
                if let Some(a) = &mut self.noise_bank {
                    a.stop_key(k);
                }
            }
        }
    }

    fn key_index(key: u8) -> Option<usize> {
        PianoModelV8::key_index(key)
    }

    fn note_on(&mut self, k: usize, midi_velocity: f64, draw: StrikeDraw) {
        self.measured_tasks.collect_rest(&mut self.state);
        let midi_velocity = self.soft_velocity(k, midi_velocity);
        let (j, w, below) = self.model.velocity_weights(midi_velocity);
        let set = &self.set;
        for b in set.key_modes(k) {
            if set.muted[b] {
                continue;
            }
            let e = set.excite(j, w, below, b) + draw.partial_db(set.partial[b]);
            // the strike goes to the pending state; a re-strike adds to what is still pending
            // (it follows the new contact) and the mode keeps what it holds
            self.state.ur[b] += 10f64.powf(e / 20.0) as f32;
        }
        // T-047: the instrument's and the note's factor on the contact time
        let factor = set.contact.get(k).copied().unwrap_or(1.0);
        let len = self.model.contact_s(k, midi_velocity) * factor * self.sample_rate;
        // T-063: the attack's voice (re)starts, at the same velocity and with the note's level
        // edit, rising with the same contact as the modes (T-065)
        if let (Some(bank), Some(_)) = (&mut self.noise_bank, &self.model.attack) {
            bank.start_attack(
                k,
                f64::from(FIRST_MIDI) + k as f64,
                (j, w, below),
                self.model.below_first_db_per_velocity,
                f64::from(set.level.get(k).copied().unwrap_or(0.0)),
                len,
            );
        }
        let ks = &mut self.keys[k];
        ks.active_rest_len = self.set.rest_spans[k].len;
        ks.peak_bound = 0.;
        ks.symp_step = 0;
        ks.len = len;
        ks.steps = contact::steps(len);
        ks.step = 0;
        ks.held = true;
        ks.active = true;
        ks.struck = true;
        ks.strike_vel = midi_velocity;
        ks.hold_samples = 0;
    }

    /// A strike of key `k` at `velocity` (0 to 1, finite and positive) on either core, with
    /// the soft pedal as it is now.
    fn strike(&mut self, k: usize, velocity: f32) {
        let draw = self.variation.next(k);
        match self.physical.as_mut() {
            Some(core) => {
                let soft = self.pedals.soft;
                let velocity = draw.velocity((velocity.clamp(0.0, 1.0) * 127.0) as f64);
                core.note_on(k, velocity, soft, draw.position());
            }
            None => self.note_on(k, draw.velocity(f64::from(velocity) * 127.0), draw),
        }
    }

    fn note_off(&mut self, k: usize) {
        let ks = &mut self.keys[k];
        if !ks.held {
            return;
        }
        ks.held = false;
        if self.release_noise_amount > 0.0
            && let (Some(noises), Some(bank)) = (&self.model.noises, &mut self.noise_bank)
        {
            bank.start_release(
                noises,
                k,
                ks.strike_vel,
                ks.hold_samples as f64 / self.sample_rate,
                f64::from(self.set.level.get(k).copied().unwrap_or(0.0)),
            );
        }
    }

    /// The model's noise tables and the engine's noise bank, for the pedal and release voices.
    fn noise_voices(&mut self) -> Option<(&NoisesModel, &mut AttackBank)> {
        let (model, bank) = match self.physical.as_mut() {
            Some(core) => (&core.model.noises, &mut core.noise_bank),
            None => (&self.model.noises, &mut self.noise_bank),
        };
        match (model.as_ref(), bank) {
            (Some(noises), Some(bank)) => Some((noises, bank.as_mut())),
            _ => None,
        }
    }

    /// Whether the model carries mechanical noises at all (the bank without them still stops
    /// its pedal voices, a no-op).
    fn has_noises(&self) -> bool {
        match self.physical.as_ref() {
            Some(core) => core.model.noises.is_some(),
            None => self.model.noises.is_some(),
        }
    }

    fn sustain(&mut self, travel: f32) {
        let travel = unit(travel);
        let lo = self
            .pedal_settings
            .half_start
            .min(self.pedal_settings.half_end);
        let up = (lo - 0.05).clamp(0.02, 0.90);
        let down = (lo + 0.05).clamp(up + 0.04, 0.98);
        let min_retrigger = (0.040 * self.sample_rate).round() as u64;
        let (down_edge, up_edge, speed_gain) = {
            let tracker = &mut self.pedal_tracker;
            let delta = (travel - tracker.last_travel).abs();
            let speed_gain = if delta >= 0.5 {
                1.0
            } else {
                let dt_s = (tracker.samples_since_move as f64 / self.sample_rate).max(0.001);
                (f64::from(delta) / dt_s / 5.0).sqrt().clamp(0.35, 1.15)
            };
            self.pedals.sustain = travel;
            if delta > 0.0 {
                tracker.last_travel = travel;
                tracker.samples_since_move = 0;
            }
            // T-010 D3: going down, it catches the dampers that keys hold up now
            let down_edge = !tracker.engaged && travel >= down;
            let up_edge = tracker.engaged && travel <= up;
            if down_edge {
                tracker.engaged = true;
            } else if up_edge {
                tracker.engaged = false;
            }
            (down_edge, up_edge, speed_gain)
        };
        if down_edge {
            if self.pedal_tracker.samples_since_down >= min_retrigger {
                self.pedal_tracker.samples_since_down = 0;
                let measured = self.physical.is_none();
                if self.pedal_noise_amount > 0.0
                    && let Some((noises, bank)) = self.noise_voices()
                {
                    bank.start_pedal_down(speed_gain);
                    if measured {
                        let len = noises.pedal_breath_rise_s * self.sample_rate;
                        self.pedal_breath(
                            len,
                            (f64::from(self.pedal_noise_amount) * speed_gain) as f32,
                        );
                    }
                }
            }
        } else if up_edge {
            if let Some((_, bank)) = self.noise_voices() {
                bank.stop_pedal_down();
            }
            if self.pedal_tracker.samples_since_up >= min_retrigger {
                self.pedal_tracker.samples_since_up = 0;
                if self.pedal_noise_amount > 0.0
                    && self.has_noises()
                    && let Some((_, bank)) = self.noise_voices()
                {
                    bank.start_pedal_up(speed_gain);
                }
            }
        }
    }

    /// Forgets the released strikes of a fade-out that the pedals no longer let ring.
    fn pedal_moved(&mut self) {
        if self.fade == Fade::Out {
            let mut strikes = std::mem::take(&mut self.fade_strikes);
            strikes.pedal_moved(|key| self.rings_released(key));
            self.fade_strikes = strikes;
        }
    }

    fn pedal_breath(&mut self, len: f64, scale: f32) {
        self.measured_tasks.collect_rest(&mut self.state);
        for (k, ks) in self.keys.iter_mut().enumerate() {
            if !self.model.keys[k].has_damper
                || ks.held
                || ks.caught
                || ks.in_contact()
                || !self.set.breath_has_any[k]
            {
                continue;
            }
            let target = if len > 0.0 {
                &mut self.state.ur
            } else {
                &mut self.state.zr
            };
            let rest_start = self.set.rest_spans[k].start;
            let needed = self.set.breath_rest_len[k];
            for b in self.set.symp_ranges[k]
                .clone()
                .chain(rest_start..rest_start + needed)
            {
                let amp = self.set.breath_amp[b];
                if amp > 0.0 {
                    target[b] += scale * amp;
                }
            }
            ks.active_rest_len = if ks.active {
                ks.active_rest_len.max(needed)
            } else {
                needed
            };
            ks.active = true;
            ks.peak_bound = 0.;
            ks.symp_step = 0;
            ks.len = len;
            ks.steps = if len > 0.0 { contact::steps(len) } else { 0 };
            ks.step = 0;
        }
    }

    /// Marks keys whose output bound fell below [`ACTIVITY_THRESHOLD`] inactive and zeroes them.
    ///
    /// While the bridge is active across ≥ 2 coupled keys and at least one coupled key still
    /// carries energy above [`ACTIVITY_THRESHOLD`], individual coupled prefixes are kept intact so
    /// quiet strikes build resonance cleanly and independently of block-size pruning boundaries.
    fn check_activity(&mut self) {
        let activity_threshold = if self.set.quality.is_reference() {
            REFERENCE_ACTIVITY_THRESHOLD
        } else {
            ACTIVITY_THRESHOLD
        };
        let rest = self.rest();
        let weights: [f32; KEYS] =
            std::array::from_fn(|k| self.keys[k].damping(self.model.keys[k].has_damper, rest));
        let bridge_possible = self.sympathetic_amount > 0.0
            && weights
                .iter()
                .zip(&self.set.symp_ranges)
                .filter(|&(&w, range)| w < 1.0 && !range.is_empty())
                .nth(1)
                .is_some();

        let ratio = 10f32.powf(self.effective_cull_db() / 20.);
        let b = &mut self.state;
        let mut prefix_bounds = [0.0f32; KEYS];
        let mut rest_bounds = [0.0f32; KEYS];
        let mut coupled_group_alive = false;
        for (k, ks) in self.keys.iter().enumerate() {
            if !ks.active && !ks.symp_active {
                continue;
            }
            let prefix = self.set.symp_ranges[k].clone();
            let pb: f32 = prefix
                .map(|i| {
                    self.set.gain_abs[i]
                        * (b.zr[i].abs() + b.zi[i].abs() + b.ur[i].abs() + b.ui[i].abs())
                })
                .sum();
            let rb: f32 = if ks.active && ks.active_rest_len > 0 {
                let active_span = Span {
                    len: ks.active_rest_len,
                    ..self.set.rest_spans[k]
                };
                self.measured_tasks.with_rest(k, b, active_span, |b, span| {
                    span.range()
                        .map(|i| {
                            self.set.gain_abs[i + b.bank_offset]
                                * (b.zr[i].abs() + b.zi[i].abs() + b.ur[i].abs() + b.ui[i].abs())
                        })
                        .sum()
                })
            } else {
                0.0
            };
            prefix_bounds[k] = pb;
            rest_bounds[k] = rb;
            if bridge_possible
                && weights[k] < 1.0
                && !self.set.symp_ranges[k].is_empty()
                && pb >= activity_threshold
            {
                coupled_group_alive = true;
            }
        }

        for (k, ks) in self.keys.iter_mut().enumerate() {
            if !ks.active && !ks.symp_active {
                continue;
            }
            let prefix = self.set.symp_ranges[k].clone();
            let rest_span = self.set.rest_spans[k];
            let coupled = bridge_possible && weights[k] < 1.0 && !prefix.is_empty();
            let bound = prefix_bounds[k] + rest_bounds[k];
            ks.peak_bound = ks.peak_bound.max(bound);
            // The quality's cull level only trims trailing chunks of the rest span; the key
            // itself retires at the activity threshold, as at every level (review M4). Without
            // a sympathetic prefix the rest span's first chunk holds the fundamental and stays.
            let threshold = (ks.peak_bound * ratio).max(activity_threshold);
            let keep = if prefix.is_empty() { PAD } else { 0 };
            if ks.active
                && ks.active_rest_len >= keep + PAD
                && !ks.in_contact()
                && !self.set.quality.disable_culling
            {
                self.measured_tasks
                    .with_rest(k, b, rest_span, |b, rest_span| {
                        let chunk_threshold = threshold / (rest_span.len / PAD).max(1) as f32;
                        while ks.active_rest_len >= keep + PAD {
                            let end = rest_span.start + ks.active_rest_len;
                            let range = end - PAD..end;
                            let cb: f32 = range
                                .clone()
                                .map(|i| {
                                    self.set.gain_abs[i + b.bank_offset]
                                        * (b.zr[i].abs() + b.zi[i].abs())
                                })
                                .sum();
                            if cb >= chunk_threshold {
                                break;
                            }
                            b.clear(range.into());
                            ks.active_rest_len -= PAD;
                        }
                    });
            }
            if coupled && coupled_group_alive {
                // Keep the coupled prefix alive; retire only a finished struck rest span.
                if ks.active && bound < activity_threshold {
                    if ks.active_rest_len > 0 {
                        let active_span = Span {
                            len: ks.active_rest_len,
                            ..rest_span
                        };
                        self.measured_tasks
                            .with_rest(k, b, active_span, |b, s| b.clear(s));
                    }
                    *ks = KeyState {
                        held: ks.held,
                        strike_vel: ks.strike_vel,
                        hold_samples: ks.hold_samples,
                        caught: ks.caught,
                        symp_active: ks.symp_active,
                        ..KeyState::default()
                    };
                }
                continue;
            }
            if bound < activity_threshold {
                b.clear(prefix.into());
                if ks.active && ks.active_rest_len > 0 {
                    let active_span = Span {
                        len: ks.active_rest_len,
                        ..rest_span
                    };
                    self.measured_tasks
                        .with_rest(k, b, active_span, |b, s| b.clear(s));
                }
                *ks = KeyState {
                    held: ks.held,
                    strike_vel: ks.strike_vel,
                    hold_samples: ks.hold_samples,
                    caught: ks.caught,
                    ..KeyState::default()
                };
            }
        }
    }

    fn render_modes(&mut self, left: &mut [f32], right: &mut [f32], executor: &mut Executor) {
        let mut none: Option<fn()> = None;
        self.render_modes_with(left, right, executor, 0, &mut none);
    }

    fn render_modes_with<F: FnOnce()>(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        executor: &mut Executor,
        caller_load: usize,
        own: &mut Option<F>,
    ) {
        if self.set.symp_rate_div == 1 {
            self.render_mode_group(left, right, true, true, executor, caller_load, own);
            return;
        }
        let mut sl = [0.; MAX_BLOCK];
        let mut sr = [0.; MAX_BLOCK];
        let phase = self.symp_up.phase();
        let factor = QuarterRateUpsampler::FACTOR;
        let ticks = (left.len() + phase).div_ceil(factor) - usize::from(phase > 0);
        if ticks > 0 {
            let mut none: Option<fn()> = None;
            self.render_mode_group(
                &mut sl[..ticks],
                &mut sr[..ticks],
                true,
                false,
                executor,
                0,
                &mut none,
            );
        }
        self.render_mode_group(left, right, false, true, executor, caller_load, own);
        // The prefix back to the engine rate through a windowed-sinc interpolator (review
        // M7), continuous across segments of any length.
        let mut i = 0;
        for (l, r) in left.iter_mut().zip(right) {
            let sample = (self.symp_up.phase() == 0).then(|| {
                let frame = [sl[i], sr[i]];
                i += 1;
                frame
            });
            let [a, b] = self.symp_up.output(sample);
            *l += a;
            *r += b;
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn render_mode_group<F: FnOnce()>(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        prefix_on: bool,
        rest_on: bool,
        executor: &mut Executor,
        caller_load: usize,
        own: &mut Option<F>,
    ) {
        if !self.keys.iter().any(|ks| ks.active || ks.symp_active) {
            return;
        }
        let n = left.len();
        let rest = self.rest();
        let weights: [f32; KEYS] =
            std::array::from_fn(|k| self.keys[k].damping(self.model.keys[k].has_damper, rest));
        let has_coupled_source = self.keys.iter().enumerate().any(|(k, ks)| {
            (ks.active || ks.symp_active) && weights[k] < 1.0 && !self.set.symp_ranges[k].is_empty()
        });
        let bridge_on = prefix_on
            && self.sympathetic_amount > 0.0
            && has_coupled_source
            && weights
                .iter()
                .zip(&self.set.symp_ranges)
                .filter(|&(&w, range)| w < 1.0 && !range.is_empty())
                .nth(1)
                .is_some();
        let div = if rest_on { 1 } else { 4 };
        let h = self.sample_step * div as f32;
        let strength = self.sympathetic_amount.sqrt();
        let mut alpha2_sum = 0.0;
        let (mut spans, mut runs, mut contacts) = (0, 0, 0);
        let mut units = [Unit::default(); 2 * KEYS];
        let plan = executor.capacity() > 1;
        if !plan {
            self.measured_tasks.collect_rest(&mut self.state);
        }
        let bank = &self.set.bank;
        let mut last_shares: Option<(u32, u64, usize)> = None;
        for (k, (ks, w)) in self.keys.iter_mut().zip(weights).enumerate() {
            let range = &self.set.symp_ranges[k];
            let coupled = bridge_on && w < 1.0 && !range.is_empty();
            if !coupled && !ks.active && !ks.symp_active {
                continue;
            }
            let mut prefix = Span::from(range.clone());
            let mut rest = self.set.rest_spans[k];
            if !prefix_on {
                prefix.len = 0;
            }
            rest.len = if rest_on { ks.active_rest_len } else { 0 };
            let step = if rest_on { ks.step } else { ks.symp_step };
            let len = ks.len / div as f64;
            let in_contact = if rest_on {
                ks.in_contact()
            } else {
                ks.steps > 0 && step < contact::steps(len)
            };
            if in_contact {
                let len_bits = len.to_bits();
                if let Some((prev_step, prev_len, prev_k)) = last_shares
                    && prev_step == step
                    && prev_len == len_bits
                {
                    let (lo, hi) = self.shares.split_at_mut(k);
                    hi[0][..n].copy_from_slice(&lo[prev_k][..n]);
                } else {
                    contact::shares(step, len, &mut self.shares[k][..n]);
                    last_shares = Some((step, len_bits, k));
                }
            }
            if coupled {
                alpha2_sum += sympathetic::prepare_run(
                    &self.set,
                    &mut self.state,
                    range.clone(),
                    w,
                    (1.0 - w) * strength,
                    h,
                );
                // Adjacent keys form one SIMD run even when their individual ranges are short.
                if runs > 0 && self.coupled_runs[runs - 1].end == range.start {
                    self.coupled_runs[runs - 1].end = range.end;
                } else {
                    self.coupled_runs[runs] = range.clone();
                    runs += 1;
                }
                if in_contact {
                    self.coupled_contacts[contacts] = k;
                    contacts += 1;
                }
                ks.symp_active = true;
                prefix.len = 0;
            }
            if !ks.active {
                rest.len = 0;
            }
            for (part, mut span) in [prefix, rest]
                .into_iter()
                .enumerate()
                .filter(|(_, span)| span.len > 0)
            {
                span.decay = if w <= 0.0 {
                    Decay::Free
                } else if w >= 1.0 {
                    Decay::Damped
                } else {
                    self.state.blend(bank, span, w);
                    Decay::Blended
                };
                if plan {
                    units[2 * k + part] = Unit {
                        span,
                        attack: in_contact,
                    };
                }
                if in_contact && !plan {
                    resonator::process_attack(
                        self.arch,
                        bank,
                        &mut self.state,
                        span,
                        &self.shares[k][..n],
                        left,
                        right,
                    );
                } else if !in_contact {
                    self.spans[spans] = span;
                    spans += 1;
                }
            }
        }
        let scale = h / (1.0 + 0.5 * h * alpha2_sum);
        let rendered = plan
            && self.measured_tasks.render(
                executor,
                self.parallel_min_work,
                &self.set,
                &mut self.state,
                &units,
                &self.coupled_runs[..runs],
                &self.coupled_contacts[..contacts],
                &self.shares,
                scale,
                left,
                right,
                caller_load,
                own,
            );
        if !rendered {
            if plan {
                if rest_on {
                    self.measured_tasks.collect_rest(&mut self.state);
                }
                for (i, u) in units.iter().enumerate().filter(|(_, u)| u.attack) {
                    resonator::process_attack(
                        self.arch,
                        bank,
                        &mut self.state,
                        u.span,
                        &self.shares[i / 2][..n],
                        left,
                        right,
                    );
                }
            }
            if bridge_on {
                self.arch.dispatch(Bridge {
                    bank,
                    state: &mut self.state,
                    runs: &self.coupled_runs[..runs],
                    contacts: &self.coupled_contacts[..contacts],
                    key_ranges: &self.set.symp_ranges,
                    shares: &self.shares,
                    scale,
                    left,
                    right,
                });
            }
            resonator::process(
                self.arch,
                bank,
                &mut self.state,
                &self.spans[..spans],
                left,
                right,
            );
        }
        for (k, ks) in self.keys.iter_mut().enumerate() {
            if !rest_on {
                if ks.steps == 0 || ks.symp_step >= contact::steps(ks.len / 4.) {
                    continue;
                }
                ks.symp_step = ks.symp_step.saturating_add(n as u32);
                if ks.symp_step >= contact::steps(ks.len / 4.) {
                    self.state
                        .clear_pending(self.set.symp_ranges[k].clone().into());
                }
                continue;
            }
            if ks.in_contact() {
                ks.step = ks.step.saturating_add(n as u32);
                if !ks.in_contact() {
                    if prefix_on {
                        self.state
                            .clear_pending(self.set.symp_ranges[k].clone().into());
                    }
                    if ks.active_rest_len > 0 {
                        let active_span = Span {
                            len: ks.active_rest_len,
                            ..self.set.rest_spans[k]
                        };
                        self.measured_tasks.with_rest(
                            k,
                            &mut self.state,
                            active_span,
                            |b, span| b.clear_pending(span),
                        );
                    }
                }
            }
        }
    }

    fn render_chunk(&mut self, left: &mut [f32], right: &mut [f32], executor: &mut Executor) {
        let mut offset = 0;
        while offset < left.len() {
            let n = (MAX_BLOCK - self.since_check).min(left.len() - offset);
            self.render_internal(
                &mut left[offset..offset + n],
                &mut right[offset..offset + n],
                executor,
            );
            offset += n;
            self.since_check += n;
            if self.since_check == MAX_BLOCK {
                self.since_check = 0;
                if self.physical.is_none() {
                    self.check_activity();
                }
            }
        }
    }
    fn render_internal(&mut self, left: &mut [f32], right: &mut [f32], executor: &mut Executor) {
        if left.is_empty() {
            return;
        }
        let (release, pedal) = (
            f64::from(self.release_noise_amount),
            f64::from(self.pedal_noise_amount),
        );
        match self.physical.as_mut() {
            Some(core) => {
                let (sustain, settings) = (self.pedals.sustain, &self.pedal_settings);
                let sympathetic =
                    self.sympathetic_amount > 0.0 && core.coeff.quality.sympathetic_partials > 0;
                core.cull_db = (core.coeff.quality.cull_db + self.adaptive.boost_db).min(-40.);
                let phantom = f64::from(self.phantom_amount);
                core.render_chunk(
                    left,
                    right,
                    sustain,
                    settings,
                    sympathetic,
                    f64::from(self.sympathetic_amount),
                    phantom,
                    executor,
                    self.parallel_min_work,
                );
                core.process_noises(left, right, release, pedal);
            }
            None => {
                let noise_work = self
                    .noise_bank
                    .as_ref()
                    .map_or(0, |a| a.work_estimate(release, pedal));
                if noise_work > 0 && matches!(executor, Executor::Dedicated(_)) {
                    let n = left.len();
                    let (mut nl, mut nr) = ([0.0f32; MAX_BLOCK], [0.0f32; MAX_BLOCK]);
                    let mut noise_bank = self.noise_bank.take();
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let mut run_noise = Some(|| {
                            if let Some(a) = noise_bank.as_deref_mut() {
                                a.process(&mut nl[..n], &mut nr[..n], release, pedal);
                            }
                        });
                        self.render_modes_with(left, right, executor, noise_work, &mut run_noise);
                        if let Some(mut f) = run_noise.take() {
                            f();
                        }
                    }));
                    self.noise_bank = noise_bank;
                    if let Err(payload) = result {
                        std::panic::resume_unwind(payload);
                    }
                    for i in 0..n {
                        left[i] += nl[i];
                        right[i] += nr[i];
                    }
                } else {
                    self.render_modes(left, right, executor);
                    if let Some(a) = &mut self.noise_bank {
                        a.process(left, right, release, pedal);
                    }
                }
            }
        }
        if self.gain != 1.0 || self.gain_target != 1.0 {
            for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                self.gain += (self.gain_target - self.gain) * self.gain_coef;
                *l *= self.gain;
                *r *= self.gain;
            }
        }
        let samples = left.len() as u64;
        if self.physical.is_none() {
            for ks in &mut self.keys {
                if ks.held {
                    ks.hold_samples = ks.hold_samples.saturating_add(samples);
                }
            }
        }
        self.pedal_tracker.advance(samples);
    }
}

/// The measured fields' placeholder while the engine plays a physical model: no modes, no
/// layers, nothing that could sound.
fn empty_measured_model() -> PianoModel {
    PianoModel {
        keys: (0..KEYS).map(|_| KeyModel::default()).collect(),
        log10_b: None,
        layers: vec![127.0],
        below_first_db_per_velocity: 0.0,
        attack: None,
        noises: None,
    }
}

/// A pedal value clamped to 0…1, NaN as 0.
fn unit(x: f32) -> f32 {
    if x.is_nan() { 0.0 } else { x.clamp(0.0, 1.0) }
}

impl Processor for PianoEngine {
    fn prepare(&mut self, sample_rate: f64, _max_block: usize) {
        self.stop_worker();
        self.prepare_settings(sample_rate, Settings::default(), None, None, None);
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
                if !velocity.is_finite() {
                    return;
                }
                // a note-on without velocity is a note-off, as in MIDI
                if velocity <= 0.0 {
                    self.event(Event::NoteOff { key });
                    return;
                }
                if self.fade == Fade::Out {
                    // The old set plays it while it fades; the new one strikes it again.
                    self.fade_strikes.strike(key, velocity, self.pedals.soft);
                }
                self.strike(k, velocity);
            }
            Event::NoteOff { key } => {
                if let Some(k) = Self::key_index(key) {
                    let rings = self.rings_released(key);
                    self.fade_strikes.release(key, rings);
                    match self.physical.as_mut() {
                        Some(core) => {
                            let amount = f64::from(self.release_noise_amount);
                            core.note_off(k, amount);
                        }
                        None => self.note_off(k),
                    }
                }
            }
            Event::Sustain(travel) => {
                self.sustain(travel);
                self.pedal_moved();
            }
            Event::Sostenuto(down) => {
                // T-010 D3: going down, it catches the dampers that keys hold up now
                if down && !self.pedals.sostenuto {
                    match self.physical.as_mut() {
                        Some(core) => core.catch_keys(true),
                        None => {
                            for ks in &mut self.keys {
                                ks.caught = ks.held;
                            }
                        }
                    }
                } else if !down {
                    match self.physical.as_mut() {
                        Some(core) => core.catch_keys(false),
                        None => {
                            for ks in &mut self.keys {
                                ks.caught = false;
                            }
                        }
                    }
                }
                self.pedals.sostenuto = down;
                self.pedal_moved();
            }
            Event::Soft(amount) => self.pedals.soft = unit(amount),
            Event::AllNotesOff => self.silence(),
            Event::Gain(g) => self.gain_target = g.max(0.0),
        }
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.begin_block();
        self.render_segment(left, right);
        self.end_block();
    }

    fn is_active(&self) -> bool {
        if self.room.as_deref().is_some_and(Room::is_active) {
            return true;
        }
        match self.physical.as_ref() {
            Some(core) => {
                core.is_active(
                    f64::from(self.release_noise_amount),
                    f64::from(self.pedal_noise_amount),
                ) || (core.coeff.oversample > 1 && self.decimator.is_active())
            }
            None => {
                self.keys.iter().any(|k| k.active || k.symp_active)
                    || self.noise_bank.as_ref().is_some_and(|a| {
                        a.is_active(
                            f64::from(self.release_noise_amount),
                            f64::from(self.pedal_noise_amount),
                        )
                    })
            }
        }
    }
}

#[cfg(test)]
mod tests;
