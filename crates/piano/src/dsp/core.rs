//! What tells the two pianos apart (T-122): [`PianoCore`], everything [`super::PianoEngine`] asks
//! of the engine behind it, and [`Core`], one of the two.

use std::io;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use super::attack::AttackBank;
use super::coeffs::Settings;
use super::edits::{NoteEdits, StringEdits};
use super::engine::{PedalSettings, PianoKeyState};
use super::exchange::{Registration, SettingsRequests, Worker};
use super::measured::MeasuredEngine;
use super::parallel::Executor;
use super::physical::{PhysicalCoeffSet, PhysicalEngine};
use super::quality::QualityProfile;
use super::tuning::KeyTargets;
use super::variation::StrikeDraw;
use crate::model_file::KEYS;

/// What a coefficient set is built from.
pub(super) struct Requested {
    pub settings: Settings,
    pub targets: Option<KeyTargets>,
    pub edits: NoteEdits,
    pub string_edits: StringEdits,
}

/// The settings and pedals that act on every chunk.
#[derive(Clone, Copy)]
pub(super) struct Controls {
    /// Sustain travel, 0 to 1, and the zone in which it acts.
    pub sustain: f32,
    pub pedals: PedalSettings,
    pub sympathetic: f32,
    pub phantom: f32,
    pub release_noise: f64,
    pub pedal_noise: f64,
    /// What the adaptive quality adds to the cull level, dB.
    pub cull_boost_db: f32,
    pub min_work: usize,
}

impl Controls {
    /// What the sustain pedal leaves of a released key's damping, 0…1.
    pub fn rest(&self) -> f32 {
        self.pedals.rest(self.sustain)
    }
}

/// The soft pedal at a strike: its travel, 0 to 1, and the level drop set for it, dB.
#[derive(Clone, Copy)]
pub(super) struct Soft {
    pub travel: f32,
    pub drop_db: f64,
}

/// One kind of piano at the engine's own rate: keys, dampers, strings and mechanical noises.
/// Rates, fades, pedal noises' timing, gain, room and the load controller are the engine's.
/// Keys are indices from A0. `prepare` and the worker's methods are for the control thread, the
/// others real-time safe.
pub(super) trait PianoCore {
    /// Builds the set for `rate` (host, Hz). The caller then calls [`Self::silence`].
    fn prepare(
        &mut self,
        rate: f64,
        settings: &Settings,
        targets: Option<&KeyTargets>,
        edits: Option<&NoteEdits>,
        string_edits: Option<&StringEdits>,
    );
    /// Starts the worker for the set prepared from `built`.
    fn start_worker(
        &mut self,
        rate: f64,
        requests: Arc<SettingsRequests>,
        registration: Registration,
        built: Requested,
    ) -> io::Result<()>;
    fn stop_worker(&mut self);
    /// Whether the newest waiting set has another layout, and whether it is for offline
    /// rendering. `None` without a waiting set.
    fn pending(&mut self) -> Option<(bool, bool)>;
    /// Installs the waiting set, `layout` as [`Self::pending`] said.
    fn install(&mut self, layout: bool) -> bool;
    /// Silences what sounds for a new layout; keys that are down and dampers the sostenuto
    /// holds stay. `scale`: new engine rate over the old.
    fn clear_for_layout_swap(&mut self, scale: f64);
    /// Whether the board rings on through a new layout.
    fn keeps_board_tail(&self, _scale: f64) -> bool {
        false
    }

    fn engine_rate(&self) -> f64;
    fn rate_factor(&self) -> usize;
    /// Ticks per host sample when oversampling.
    fn oversample(&self) -> usize {
        1
    }
    fn quality(&self) -> QualityProfile;
    fn real_modes(&self) -> usize;
    /// Modes computed per sample while every key is active (padding included).
    fn modes(&self) -> usize;
    fn active_resonators(&self) -> usize;
    fn active_keys(&self) -> usize;
    fn key_states(&self, rest: f32) -> [PianoKeyState; KEYS];
    fn has_damper(&self, k: usize) -> bool;
    fn caught(&self, k: usize) -> bool;
    fn is_active(&self, release_noise: f64, pedal_noise: f64) -> bool;

    fn silence(&mut self);
    /// `velocity`: 0 to 1, finite and positive.
    fn strike(&mut self, k: usize, velocity: f32, soft: Soft, draw: StrikeDraw);
    /// The MIDI velocity at which key `k` sounds with the soft pedal lowering it by `drop_db`.
    fn soft_velocity(&self, _k: usize, velocity: f64, _drop_db: f64) -> f64 {
        velocity
    }
    fn note_off(&mut self, k: usize, release_noise: f64);
    fn choke(&mut self, k: usize);
    /// The sostenuto pedal catches the dampers of the keys that are down, or lets them go.
    fn catch_keys(&mut self, catch: bool);
    /// The bank of the pedal noises, if the model has mechanical noises.
    fn pedal_noises(&mut self) -> Option<&mut AttackBank>;
    /// The lifted dampers excite the strings by `amount`.
    fn pedal_breath(&mut self, _amount: f32) {}
    /// Adds to `left` and `right`, at most [`super::resonator::MAX_BLOCK`] samples.
    fn render(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        controls: Controls,
        executor: &mut Executor,
    );
    /// Retires what no longer sounds. Called every [`super::resonator::MAX_BLOCK`] samples.
    fn check_activity(&mut self, _controls: Controls) {}
}

/// The engine behind a [`super::PianoEngine`].
#[derive(Clone, Debug)]
pub(super) enum Core {
    Measured(Box<MeasuredEngine>),
    Physical(Box<PhysicalEngine>),
}

/// The tests look into the measured engine.
#[cfg(test)]
impl Core {
    pub(super) fn measured(&self) -> &MeasuredEngine {
        match self {
            Self::Measured(core) => core,
            Self::Physical(_) => panic!("a physical engine"),
        }
    }
    pub(super) fn measured_mut(&mut self) -> &mut MeasuredEngine {
        match self {
            Self::Measured(core) => core,
            Self::Physical(_) => panic!("a physical engine"),
        }
    }
}

impl Deref for Core {
    type Target = dyn PianoCore;
    fn deref(&self) -> &Self::Target {
        match self {
            Self::Measured(core) => &**core,
            Self::Physical(core) => &**core,
        }
    }
}

impl DerefMut for Core {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            Self::Measured(core) => &mut **core,
            Self::Physical(core) => &mut **core,
        }
    }
}

impl PianoCore for PhysicalEngine {
    fn prepare(
        &mut self,
        rate: f64,
        settings: &Settings,
        targets: Option<&KeyTargets>,
        edits: Option<&NoteEdits>,
        string_edits: Option<&StringEdits>,
    ) {
        self.prepare(rate, settings, targets, edits, string_edits);
    }

    fn start_worker(
        &mut self,
        rate: f64,
        requests: Arc<SettingsRequests>,
        registration: Registration,
        built: Requested,
    ) -> io::Result<()> {
        let model = Arc::clone(&self.model);
        let board = self.board;
        let mut board_worker = self.board_worker();
        let (worker, exchange) = Worker::start(
            requests,
            registration,
            built.settings,
            built.targets,
            built.edits,
            built.string_edits,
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
                next
            },
        )?;
        self.worker = Some(worker);
        self.exchange = Some(exchange);
        Ok(())
    }

    fn stop_worker(&mut self) {
        if let Some(worker) = self.worker.take() {
            let exchange = self.exchange.take().expect("active worker has an exchange");
            worker.stop(exchange, std::mem::take(&mut self.coeff));
        }
    }

    fn pending(&mut self) -> Option<(bool, bool)> {
        let next = self.exchange.as_mut()?.pending()?;
        Some((next.layout_hash != self.coeff.layout_hash, next.offline))
    }

    fn install(&mut self, layout: bool) -> bool {
        let swapped = self.exchange.as_mut().is_some_and(|exchange| {
            exchange.swap(&mut self.coeff, |old, next| {
                if layout {
                    std::mem::swap(&mut next.replacement_noise, &mut self.noise_bank);
                    std::mem::swap(&mut next.replacement_noise, &mut old.replacement_noise);
                }
            })
        });
        if swapped {
            if layout {
                self.install_layout();
            } else {
                self.apply_swap();
            }
        }
        swapped
    }

    fn clear_for_layout_swap(&mut self, scale: f64) {
        self.clear_for_layout_swap(scale);
    }
    fn keeps_board_tail(&self, scale: f64) -> bool {
        self.keeps_board_tail(scale)
    }
    fn engine_rate(&self) -> f64 {
        self.coeff.engine_rate
    }
    fn rate_factor(&self) -> usize {
        self.coeff.rate_factor
    }
    fn oversample(&self) -> usize {
        self.coeff.oversample
    }
    fn quality(&self) -> QualityProfile {
        self.coeff.quality
    }
    fn real_modes(&self) -> usize {
        self.coeff.real_mode_count
    }
    fn modes(&self) -> usize {
        self.coeff.total
    }
    fn active_resonators(&self) -> usize {
        self.active_resonators()
    }
    fn active_keys(&self) -> usize {
        self.active_keys()
    }
    fn key_states(&self, rest: f32) -> [PianoKeyState; KEYS] {
        self.key_states(rest)
    }
    fn has_damper(&self, k: usize) -> bool {
        self.coeff.has_damper[k]
    }
    fn caught(&self, k: usize) -> bool {
        self.caught(k)
    }
    fn is_active(&self, release_noise: f64, pedal_noise: f64) -> bool {
        self.is_active(release_noise, pedal_noise)
    }
    fn silence(&mut self) {
        self.silence();
    }

    /// The una corda is part of the strike (T-067 D4 b), not a velocity shift.
    fn strike(&mut self, k: usize, velocity: f32, soft: Soft, draw: StrikeDraw) {
        let velocity = draw.velocity((velocity.clamp(0.0, 1.0) * 127.0) as f64);
        self.note_on(k, velocity, soft.travel, draw.position());
    }

    fn note_off(&mut self, k: usize, release_noise: f64) {
        self.note_off(k, release_noise);
    }
    fn choke(&mut self, k: usize) {
        self.choke(k);
    }
    fn catch_keys(&mut self, catch: bool) {
        self.catch_keys(catch);
    }
    fn pedal_noises(&mut self) -> Option<&mut AttackBank> {
        self.model
            .noises
            .as_ref()
            .and(self.noise_bank.as_deref_mut())
    }

    fn render(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        c: Controls,
        executor: &mut Executor,
    ) {
        let quality = self.coeff.quality;
        self.cull_db = (quality.cull_db + c.cull_boost_db).min(-40.);
        self.render_chunk(
            left,
            right,
            c.sustain,
            &c.pedals,
            c.sympathetic > 0.0 && quality.sympathetic_partials > 0,
            f64::from(c.sympathetic),
            f64::from(c.phantom),
            executor,
            c.min_work,
        );
        self.process_noises(left, right, c.release_noise, c.pedal_noise);
    }
}
