//! [`PianoEngine`]: events, pedal, dampers, activity and block processing.

use std::sync::{Arc, Once};

use crate::model_file::{ModelData, PianoModelV8};

use super::coeffs::Settings;
use super::core::{Controls, Core, Requested, Soft};
use super::edits::{NoteEdits, StringEdits};
use super::exchange::SettingsRequests;
use super::measured::MeasuredEngine;
use super::model::{ModelError, PianoModel};
use super::parallel::{DEFAULT_MIN_WORK_PER_TASK, Executor, ExternalPoolHandle, RealTimePool};
use super::physical::{BoardResponse, PhysicalEngine, PhysicalModelData};
use super::quality::QualityProfile;
use super::resample::{self, Decimator, Upsampler};
use super::resonator::MAX_BLOCK;
use super::room::Room;
use super::tuning::KeyTargets;
use super::variant::{AttackChoice, Board, EngineVariant, VariantError};
use super::variation::StrikeVariation;
use instruments_dsp::{
    DenormalGuard, Event, Processor, adaptive::AdaptiveController, fade_strikes::FadeStrikes,
    room::RoomTail,
};

/// A key stops being computed when an upper bound of its output, $\sum \lvert G\rvert\,
/// (\lvert z_r\rvert + \lvert z_i\rvert + \lvert u_r\rvert + \lvert u_i\rvert)$ over its
/// modes ($u$: the pending state of a key in hammer contact), falls below this (−110 dBFS; T-008
/// D5). Checked about once per [`MAX_BLOCK`] samples.
pub const ACTIVITY_THRESHOLD: f32 = 3.162_277_7e-6;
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

/// The piano engine: plays a model of either kind (see the module docs of `piano`).
///
/// Built off the audio thread with [`PianoEngine::new`]; [`Processor::prepare`] computes the
/// coefficients for the host's rate (allocates); [`Processor::event`] and
/// [`Processor::render`] never allocate, lock or block. `render` sets flush-to-zero for its own
/// duration.
///
/// `new` picks the [`Core`] for the model's kind: the measured engine or, for a format-v8
/// `physical` model, the physical one (T-067). Pedals, fades, rates, room and gain are here,
/// once for both (T-122).
#[derive(Debug)]
pub struct PianoEngine {
    variant: EngineVariant,
    pool: Option<Arc<RealTimePool>>,
    parallel_min_work: usize,
    core: Core,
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
    gain: f32,
    gain_target: f32,
    gain_coef: f32,
    room: Option<Box<Room>>,
    room_tail: RoomTail,
    since_check: usize,
}

impl Clone for PianoEngine {
    /// Copies playback state and coefficients into an independent engine.
    fn clone(&self) -> Self {
        Self {
            pool: None,
            parallel_min_work: self.parallel_min_work,
            core: self.core.clone(),
            pedals: self.pedals,
            pedal_settings: self.pedal_settings,
            sympathetic_amount: self.sympathetic_amount,
            release_noise_amount: self.release_noise_amount,
            pedal_noise_amount: self.pedal_noise_amount,
            variant: self.variant.clone(),
            phantom_amount: self.phantom_amount,
            variation: self.variation,
            pedal_tracker: self.pedal_tracker,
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
            gain: self.gain,
            gain_target: self.gain_target,
            gain_coef: self.gain_coef,
            room: self.room.clone(),
            room_tail: self.room_tail,
            since_check: self.since_check,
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

    /// An engine for a physical model already in the engine's layout (for instance one whose
    /// `attack` was set to `None`), prepared for 48 kHz. Allocates.
    pub fn from_physical(model: PhysicalModelData) -> Self {
        Self::from_physical_variant(model, EngineVariant::default(), Board::Modal, None)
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

    /// Jumps to a gain without smoothing, for an engine that has not sounded yet.
    pub fn set_gain(&mut self, gain: f32) {
        self.event(Event::Gain(gain));
        self.gain = self.gain_target;
    }

    fn set_clock(&mut self) {
        self.sample_rate = self.engine_sample_rate();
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
    /// Output latency in host samples introduced by Reference-tier oversampling (`0` on live tiers).
    pub fn latency_samples(&self) -> usize {
        if self.oversample_factor() > 1 {
            Decimator::LATENCY_HOST_SAMPLES
        } else {
            0
        }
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
                        if self
                            .core
                            .keeps_board_tail(self.engine_sample_rate() / old_rate)
                        {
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

    pub fn sample_rate(&self) -> f64 {
        self.host_sample_rate()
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

    fn key_index(key: u8) -> Option<usize> {
        PianoModelV8::key_index(key)
    }

    /// An engine for a model already in the engine's layout (for instance one whose `attack`
    /// was set to `None`), prepared for 48 kHz. Allocates.
    pub fn from_model(model: PianoModel) -> Self {
        let core = Core::Measured(Box::new(MeasuredEngine::new(model)));
        Self::with_core(core, EngineVariant::default())
    }

    fn with_core(core: Core, variant: EngineVariant) -> Self {
        let mut e = Self {
            pool: None,
            parallel_min_work: DEFAULT_MIN_WORK_PER_TASK,
            core,
            pedals: Pedals::default(),
            pedal_settings: PedalSettings::default(),
            sympathetic_amount: Self::SYMPATHETIC_DEFAULT,
            release_noise_amount: Self::RELEASE_NOISE_DEFAULT,
            pedal_noise_amount: Self::PEDAL_NOISE_DEFAULT,
            phantom_amount: Self::PHANTOM_MIN,
            variant,
            variation: StrikeVariation::default(),
            pedal_tracker: PedalNoiseTracker::default(),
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
            gain: 1.0,
            gain_target: 1.0,
            gain_coef: 0.0,
            room: None,
            room_tail: RoomTail::Full,
            since_check: 0,
        };
        e.set_phantom_amount(Self::PHANTOM_DEFAULT);
        e.prepare(DEFAULT_RATE, MAX_BLOCK);
        e
    }

    fn from_physical_variant(
        model: PhysicalModelData,
        variant: EngineVariant,
        board: Board,
        response: Option<BoardResponse>,
    ) -> Self {
        let mut core = Box::new(PhysicalEngine::new(Arc::new(model), board));
        core.board_response = response.map(Arc::new);
        Self::with_core(Core::Physical(core), variant)
    }

    /// Prepares the engine at the requested settings and starts its worker. Call off the audio
    /// thread. Dropping the engine or preparing it again joins the worker.
    pub fn activate(
        &mut self,
        sample_rate: f64,
        requests: Arc<SettingsRequests>,
    ) -> std::io::Result<()> {
        self.stop_worker();
        let registration = requests.register();
        let settings = requests.build_settings();
        let built = Requested {
            targets: requests.targets(&settings),
            edits: requests.note_edits(),
            string_edits: requests.string_edits(),
            settings,
        };
        self.prepare_settings(
            sample_rate,
            built.settings,
            built.targets.as_ref(),
            Some(&built.edits),
            Some(&built.string_edits),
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
        self.core
            .start_worker(sample_rate, requests, registration, built)
    }

    fn stop_worker(&mut self) {
        self.core.stop_worker();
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
        let Some((layout, off)) = self.core.pending() else {
            return;
        };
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

    fn install(&mut self, layout: bool) {
        let old_rate = self.engine_sample_rate();
        if self.core.install(layout) && layout {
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
        self.core.clear_for_layout_swap(scale);
        let t = &mut self.pedal_tracker;
        t.samples_since_move = rescale_samples(t.samples_since_move, scale);
        t.samples_since_down = rescale_samples(t.samples_since_down, scale);
        t.samples_since_up = rescale_samples(t.samples_since_up, scale);
        self.since_check = 0;
    }

    /// Lifts `key` without emitting key-release noise, for replaying notes already released
    /// during a fade-out (T-118, review M2).
    pub fn release_silent(&mut self, key: u8) {
        if let Some(k) = Self::key_index(key) {
            self.core.note_off(k, 0.0);
        }
    }

    /// Whether the sostenuto pedal holds up the damper of MIDI key `key`.
    pub fn caught(&self, key: u8) -> bool {
        Self::key_index(key).is_some_and(|k| self.core.caught(k))
    }

    /// Whether the string of MIDI key `key` can ring without its key held down: it has no
    /// damper, the sostenuto holds it, or the sustain pedal lifts it at least partly.
    pub fn rings_released(&self, key: u8) -> bool {
        Self::key_index(key)
            .is_some_and(|k| !self.core.has_damper(k) || self.rest() < 1.0 || self.core.caught(k))
    }

    pub fn engine_sample_rate(&self) -> f64 {
        self.core.engine_rate()
    }
    pub fn rate_factor(&self) -> usize {
        self.core.rate_factor()
    }
    /// Physical engine ticks per host sample when oversampling is enabled.
    pub fn oversample_factor(&self) -> usize {
        self.core.oversample()
    }
    pub fn total_bank_modes(&self) -> usize {
        self.core.real_modes()
    }
    pub fn effective_quality(&self) -> QualityProfile {
        self.core.quality()
    }
    pub fn active_resonators(&self) -> usize {
        self.core.active_resonators()
    }

    fn prepare_settings(
        &mut self,
        sample_rate: f64,
        settings: Settings,
        targets: Option<&KeyTargets>,
        edits: Option<&NoteEdits>,
        string_edits: Option<&StringEdits>,
    ) {
        self.room = None;
        self.host_rate = sample_rate;
        resample::init();
        self.fade = Fade::Idle;
        self.fade_strikes.clear();
        self.block_elapsed_s = 0.0;
        self.block_frames = 0;
        self.core
            .prepare(sample_rate, &settings, targets, edits, string_edits);
        self.set_clock();
        self.adaptive = Default::default();
        self.update_adaptive();
        self.reset();
    }

    /// Number of struck keys whose modes are still ringing.
    pub fn active_keys(&self) -> usize {
        self.core.active_keys()
    }

    /// Current key states in ascending pitch order (A0 through C8).
    pub fn key_states(&self) -> impl ExactSizeIterator<Item = PianoKeyState> + '_ {
        self.core.key_states(self.rest()).into_iter()
    }

    /// The MIDI velocity at which key `k` sounds when struck at `vel` with the current soft
    /// pedal (T-010 D4): the velocity whose strike level is `soft · depth` dB below that of
    /// `vel`, from the set's level table; `vel` itself while the pedal is up.
    pub fn soft_velocity(&self, k: usize, vel: f64) -> f64 {
        self.core.soft_velocity(k, vel, self.soft_drop_db())
    }

    /// Modes computed per sample while every key is active (padding included).
    pub fn modes(&self) -> usize {
        self.core.modes()
    }

    fn silence(&mut self) {
        if let Some(room) = &mut self.room {
            room.reset();
        }
        self.upsampler = Default::default();
        self.decimator = Default::default();
        self.fade_strikes.clear();
        self.variation.reset();
        self.core.silence();
        self.pedals = Pedals::default();
        self.pedal_tracker = PedalNoiseTracker::default();
        self.since_check = 0;
    }

    /// Immediately silences one key without changing the damper pedal.
    pub fn choke(&mut self, key: u8) {
        if let Some(k) = Self::key_index(key) {
            self.fade_strikes.forget(key);
            self.core.choke(k);
        }
    }

    /// A strike of key `k` at `velocity` (0 to 1, finite and positive), with the soft pedal as
    /// it is now.
    fn strike(&mut self, k: usize, velocity: f32) {
        let draw = self.variation.next(k);
        let soft = Soft {
            travel: self.pedals.soft,
            drop_db: self.soft_drop_db(),
        };
        self.core.strike(k, velocity, soft, draw);
    }

    fn soft_drop_db(&self) -> f64 {
        f64::from(self.pedals.soft * self.pedal_settings.soft_depth_db)
    }

    fn controls(&self) -> Controls {
        Controls {
            sustain: self.pedals.sustain,
            pedals: self.pedal_settings,
            sympathetic: self.sympathetic_amount,
            phantom: self.phantom_amount,
            release_noise: f64::from(self.release_noise_amount),
            pedal_noise: f64::from(self.pedal_noise_amount),
            cull_boost_db: self.adaptive.boost_db,
            min_work: self.parallel_min_work,
        }
    }

    fn render_internal(&mut self, left: &mut [f32], right: &mut [f32], executor: &mut Executor) {
        if left.is_empty() {
            return;
        }
        let controls = self.controls();
        self.core.render(left, right, controls, executor);
        if self.gain != 1.0 || self.gain_target != 1.0 {
            for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                self.gain += (self.gain_target - self.gain) * self.gain_coef;
                *l *= self.gain;
                *r *= self.gain;
            }
        }
        self.pedal_tracker.advance(left.len() as u64);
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
                if self.pedal_noise_amount > 0.0
                    && let Some(bank) = self.core.pedal_noises()
                {
                    bank.start_pedal_down(speed_gain);
                    self.core
                        .pedal_breath((f64::from(self.pedal_noise_amount) * speed_gain) as f32);
                }
            }
        } else if up_edge {
            if let Some(bank) = self.core.pedal_noises() {
                bank.stop_pedal_down();
            }
            if self.pedal_tracker.samples_since_up >= min_retrigger {
                self.pedal_tracker.samples_since_up = 0;
                if self.pedal_noise_amount > 0.0
                    && let Some(bank) = self.core.pedal_noises()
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
                let controls = self.controls();
                self.core.check_activity(controls);
            }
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
                    self.core.note_off(k, f64::from(self.release_noise_amount));
                }
            }
            Event::Sustain(travel) => {
                self.sustain(travel);
                self.pedal_moved();
            }
            Event::Sostenuto(down) => {
                // T-010 D3: going down, it catches the dampers that keys hold up now
                if !(down && self.pedals.sostenuto) {
                    self.core.catch_keys(down);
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
        self.core.is_active(
            f64::from(self.release_noise_amount),
            f64::from(self.pedal_noise_amount),
        ) || (self.core.oversample() > 1 && self.decimator.is_active())
    }
}

#[cfg(test)]
mod tests;
