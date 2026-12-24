//! [`PhysicalEngine`]: the state and the per-sample physics of the format-v8 physical piano —
//! the Rust counterpart of `PhysicalPiano.PhysicalState` and `step_sample!`. All buffers are
//! preallocated in [`Self::prepare`]; `render_chunk` (at most [`MAX_BLOCK`] samples) never
//! allocates, locks or does I/O.
//!
//! Per chunk it derives each key's damping weight from the pedals, blends the intrinsic and
//! damped coefficients exactly where the weight moved, and collects the active keys (those
//! with vibration energy, plus — while the bridge is on — every key whose damper is lifted).
//! Per sample it then runs the reference's coupled step: the coupled board modes' free force,
//! every active key's free force, up to three hammer/bridge sweeps over the keys in contact,
//! the resulting bridge force and velocity, the strings' advance, the hammers' advance, the
//! longitudinal (phantom) resonators of the bass (T-060, added to the direct and feed-forward
//! radiation only), and the board's radiation.

mod uncoupled;

use std::sync::Arc;

use crate::model_file::{FIRST_MIDI, KEYS, PhysicalStrings};

use super::super::attack::AttackBank;
use super::super::coeffs::Settings;
use super::super::edits::{NoteEdits, StringEdits};
use super::super::engine::{PedalSettings, PianoKeyState, rescale_samples};
use super::super::exchange::{AudioExchange, Worker};
use super::super::parallel::{DEFAULT_MIN_WORK_PER_TASK, Executor, RealTimePool, chunk_min_work};
use super::super::resonator::MAX_BLOCK;
use super::super::tuning::KeyTargets;
use super::super::variant::Board;
use super::coeffs::{MAX_PHANTOM_MODES, PhysicalCoeffSet, coeff_trapezoid_f32};
use super::hammer;
use super::kernel::{self, ActiveRun, RunDecay};
use super::model::PhysicalModelData;
use super::tasks::{StringTasks, UncoupledTasks};

/// A key's state falls silent when this bound on its modes' `|u| + |p|` is underrun and the
/// bridge has nothing left to feed it (checked about every [`CHECK_INTERVAL`] samples).
const PRUNE_BOUND: f64 = 1e-8;
const REFERENCE_PRUNE_BOUND: f64 = 1e-12;
/// Samples between two activity checks.
const CHECK_INTERVAL: usize = 512;
/// The hammer separates from the string below this position (m), as in the reference.
const RELEASE_POS: f64 = -0.002;

/// The hammer of one key: position (m), velocity (m/s) and the felt force (N) the last sweep
/// settled on, with the contact's cached geometry.
#[derive(Clone, Copy, Debug, Default)]
struct HammerState {
    pos: f64,
    vel: f64,
    force: f64,
    stiffness: f64,
    /// Samples since the strike.
    count: u64,
    mix: hammer::PulseMix,
    /// `Σ c γ g` — the string velocity's share of the bridge velocity.
    cross: f64,
    /// `Σ c g²` — the strings' compliance at the strike point.
    compliance: f64,
    in_contact: bool,
    /// The soft pedal travel latched at the strike (una corda is a property of the strike).
    latched_soft: f32,
    /// The una corda weights of the strings, latched at the strike.
    uc_w: [f64; 3],
    /// Their total.
    uc_total: f64,
    /// The strike's shift of the strike position (T-130), as a part of the string.
    shift: f64,
}

/// One key's playing state, besides its modes' `(u, p)` in the bank.
#[derive(Clone, Copy, Debug, Default)]
struct PhysicalKeyState {
    held: bool,
    caught: bool,
    /// The key was struck and its sound has not been pruned yet (shows as *sounding*).
    struck: bool,
    /// The strings carry vibration energy and join the bridge loop.
    live: bool,
    strike_vel: f64,
    hold_samples: u64,
    hammer: HammerState,
}

/// The physical piano engine, the core [`PianoEngine`](super::engine::PianoEngine) dispatches to.
#[derive(Debug)]
pub struct PhysicalEngine {
    pub(in crate::dsp) board: Board,
    pub(in crate::dsp) board_response: Option<Arc<super::BoardResponse>>,
    board_convolutions: super::board::BoardConvolutions,
    tasks: StringTasks,
    /// The uncoupled strings' state beside the coupled engine's (T-092); empty when coupled.
    unc: uncoupled::UncoupledState,
    utasks: UncoupledTasks,
    pub(crate) model: Arc<PhysicalModelData>,
    pub(crate) coeff: Arc<PhysicalCoeffSet>,
    pub(in crate::dsp) exchange: Option<AudioExchange<PhysicalCoeffSet>>,
    pub(in crate::dsp) worker: Option<Worker<PhysicalCoeffSet>>,
    pub(crate) cull_db: f32,
    active_len: [usize; KEYS],
    peak_vel: [f64; KEYS],
    gs_free: [f64; KEYS],
    gs_damped: [f64; KEYS],
    keys: [PhysicalKeyState; KEYS],
    /// The strings' velocity-like state, in bank order.
    u: Vec<f32>,
    /// The strings' displacement-like state.
    p: Vec<f32>,
    /// The free update's `dp`, kept for the hammer probe between a sample's phases.
    delta: Vec<f32>,
    /// The strike shape under the latched una corda weights (zero outside a contact's use).
    g: Vec<f32>,
    /// `g h / (2θ)` — the displacement probe of the strike point.
    gdisp: Vec<f32>,
    /// `c g` — the felt force's drive of the strings.
    c_g: Vec<f32>,
    /// The half-pedal blend of the coefficients, written when a key's damping weight moves.
    a_blend: Vec<f32>,
    b_blend: Vec<f32>,
    c_blend: Vec<f32>,
    c_gamma_blend: Vec<f32>,
    /// Per key, `Σ c γ²` of the blend (free and damped live in the coefficient set).
    gs_blend: [f64; KEYS],
    /// The damping weight each key's blend was built for (−1: none yet, or after a swap).
    last_w: [f32; KEYS],
    /// The current chunk's damping weights.
    w: [f32; KEYS],
    /// The coupled board modes' state, `f64` as in the reference.
    coupled_u: Vec<f64>,
    coupled_p: Vec<f64>,
    /// The feed-forward board modes' state.
    ff_u: Vec<f32>,
    ff_p: Vec<f32>,
    /// The longitudinal (phantom) resonators' state, per key and mode (T-060).
    phantom_u: Box<[[f64; MAX_PHANTOM_MODES]; KEYS]>,
    /// Their velocity-like state.
    phantom_p: Box<[[f64; MAX_PHANTOM_MODES]; KEYS]>,
    /// The even-parity drive's DC blocker mean per key.
    phantom_dc: Box<[f64; KEYS]>,
    /// Whether a key's phantom resonators can still radiate (T-060).
    phantom_live: [bool; KEYS],
    /// The chunk's transverse bridge force, used by formerly coupled feed-forward modes.
    f_transverse: [f32; MAX_BLOCK],
    /// The chunk's radiated force, including phantoms.
    f_board: [f32; MAX_BLOCK],
    /// The chunk's active keys, merged runs and keys in hammer contact.
    active: [usize; KEYS],
    force_runs: [ActiveRun; KEYS],
    adv_runs: [ActiveRun; KEYS],
    contacts: [usize; KEYS],
    /// The shared attack and mechanical noise filterbank.
    pub(crate) noise_bank: Option<Box<AttackBank>>,
    /// Whether the board can still radiate (its state's bound was above [`PRUNE_BOUND`]).
    board_live: bool,
    since_check: usize,
    /// Whether the last chunk ran the sympathetic bridge (culling keeps an undamped key's
    /// sympathetic prefix while it does; review M3).
    sympathetic: bool,
    arch: pulp::Arch,
    /// `1 / f_s`.
    h: f64,
}

impl Clone for PhysicalEngine {
    fn clone(&self) -> Self {
        Self {
            board: self.board,
            board_response: self.board_response.clone(),
            board_convolutions: self.board_convolutions.clone(),
            tasks: StringTasks::new(&self.model),
            unc: self.unc.clone(),
            utasks: UncoupledTasks::new(&self.model),
            model: Arc::clone(&self.model),
            coeff: Arc::new((*self.coeff).clone()),
            exchange: None,
            worker: None,
            cull_db: self.cull_db,
            active_len: self.active_len,
            peak_vel: self.peak_vel,
            gs_free: self.gs_free,
            gs_damped: self.gs_damped,
            keys: self.keys,
            u: self.u.clone(),
            p: self.p.clone(),
            delta: self.delta.clone(),
            g: self.g.clone(),
            gdisp: self.gdisp.clone(),
            c_g: self.c_g.clone(),
            a_blend: self.a_blend.clone(),
            b_blend: self.b_blend.clone(),
            c_blend: self.c_blend.clone(),
            c_gamma_blend: self.c_gamma_blend.clone(),
            gs_blend: self.gs_blend,
            last_w: self.last_w,
            w: self.w,
            coupled_u: self.coupled_u.clone(),
            coupled_p: self.coupled_p.clone(),
            ff_u: self.ff_u.clone(),
            ff_p: self.ff_p.clone(),
            phantom_u: self.phantom_u.clone(),
            phantom_p: self.phantom_p.clone(),
            phantom_dc: self.phantom_dc.clone(),
            phantom_live: self.phantom_live,
            f_transverse: self.f_transverse,
            f_board: self.f_board,
            active: self.active,
            force_runs: self.force_runs,
            adv_runs: self.adv_runs,
            contacts: self.contacts,
            noise_bank: self.noise_bank.clone(),
            board_live: self.board_live,
            since_check: self.since_check,
            sympathetic: self.sympathetic,
            arch: self.arch,
            h: self.h,
        }
    }
}

impl PhysicalEngine {
    /// An engine for a model in the engine's layout, unprepared until [`Self::prepare`].
    pub(crate) fn new(model: Arc<PhysicalModelData>, board: Board) -> Self {
        Self {
            board,
            board_response: None,
            board_convolutions: Default::default(),
            tasks: StringTasks::new(&model),
            unc: uncoupled::UncoupledState::default(),
            utasks: UncoupledTasks::new(&model),
            model,
            coeff: Arc::default(),
            exchange: None,
            worker: None,
            cull_db: -100.,
            active_len: [0; KEYS],
            peak_vel: [0.; KEYS],
            gs_free: [0.; KEYS],
            gs_damped: [0.; KEYS],
            keys: [PhysicalKeyState::default(); KEYS],
            u: Vec::new(),
            p: Vec::new(),
            delta: Vec::new(),
            g: Vec::new(),
            gdisp: Vec::new(),
            c_g: Vec::new(),
            a_blend: Vec::new(),
            b_blend: Vec::new(),
            c_blend: Vec::new(),
            c_gamma_blend: Vec::new(),
            gs_blend: [0.0; KEYS],
            last_w: [-1.0; KEYS],
            w: [1.0; KEYS],
            coupled_u: Vec::new(),
            coupled_p: Vec::new(),
            ff_u: Vec::new(),
            ff_p: Vec::new(),
            phantom_u: Box::new([[0.0; MAX_PHANTOM_MODES]; KEYS]),
            phantom_p: Box::new([[0.0; MAX_PHANTOM_MODES]; KEYS]),
            phantom_dc: Box::new([0.0; KEYS]),
            phantom_live: [false; KEYS],
            f_transverse: [0.0; MAX_BLOCK],
            f_board: [0.0; MAX_BLOCK],
            active: [0; KEYS],
            force_runs: [ActiveRun::default(); KEYS],
            adv_runs: [ActiveRun::default(); KEYS],
            contacts: [0; KEYS],
            noise_bank: None,
            board_live: false,
            since_check: 0,
            sympathetic: false,
            arch: pulp::Arch::new(),
            h: 1.0 / 48_000.0,
        }
    }

    /// Builds the coefficients for `rate`, (re)allocates the state and silences everything.
    /// Allocates. Off the audio thread.
    pub(crate) fn prepare(
        &mut self,
        rate: f64,
        settings: &Settings,
        targets: Option<&KeyTargets>,
        edits: Option<&NoteEdits>,
        string_edits: Option<&StringEdits>,
    ) {
        self.coeff = Arc::new(PhysicalCoeffSet::build_for_board(
            &self.model,
            self.board,
            rate,
            settings,
            targets,
            edits,
            string_edits,
        ));
        self.h = 1. / self.coeff.engine_rate;
        let total = (0..KEYS).map(|k| self.model.key_capacity(k)).sum();
        let zeros32 = |n: usize| vec![0.0f32; n];
        let zeros64 = |n: usize| vec![0.0f64; n];
        self.u = zeros32(total);
        self.p = zeros32(total);
        self.delta = zeros32(total);
        self.g = zeros32(total);
        self.gdisp = zeros32(total);
        self.c_g = zeros32(total);
        self.a_blend = zeros32(total);
        self.b_blend = zeros32(total);
        self.c_blend = zeros32(total);
        self.c_gamma_blend = zeros32(total);
        self.unc = uncoupled::UncoupledState::new(self.model.strings, total);
        let nc = if self.board == Board::Modal {
            self.model.soundboard.n_coupled
        } else {
            0
        };
        self.coupled_u = zeros64(nc);
        self.coupled_p = zeros64(nc);
        // Reserve room for coefficient swaps at any cutoff, including each group's padding.
        let pad = super::super::resonator::PAD;
        let board = &self.model.soundboard;
        let low = board.n_coupled.min(board.modes.len());
        let ff = (board.modes.len() - low).next_multiple_of(pad)
            + if self.board == Board::FeedForward {
                low.next_multiple_of(pad)
            } else {
                0
            };
        let ff = if self.board == Board::Convolution {
            0
        } else {
            ff
        };
        self.ff_u = zeros32(ff);
        self.ff_p = zeros32(ff);
        if let Some(response) = &self.board_response {
            self.board_convolutions.prepare(
                response,
                rate,
                self.coeff.rate_factor,
                self.coeff.oversample,
            );
        }
        self.noise_bank = Arc::get_mut(&mut self.coeff)
            .unwrap()
            .replacement_noise
            .take();
        self.silence();
    }

    pub(in crate::dsp) fn board_worker(&mut self) -> Option<super::board::BoardConvolutionWorker> {
        self.board_response
            .as_ref()
            .map(|response| self.board_convolutions.worker(Arc::clone(response)))
    }

    pub(crate) fn install_layout(&mut self) {
        self.board_convolutions.receive();
        self.h = 1. / self.coeff.engine_rate;
    }

    pub(in crate::dsp) fn keeps_board_tail(&self, scale: f64) -> bool {
        scale == 1.0 && self.board_response.is_some()
    }
    pub(crate) fn active_resonators(&self) -> usize {
        self.keys
            .iter()
            .enumerate()
            .filter(|(_, key)| key.live)
            .map(|(k, _)| self.active_len[k].min(self.coeff.n_modes[k]))
            .sum()
    }
    fn set_active_len(&mut self, k: usize, len: usize) {
        self.active_len[k] = len;
        self.last_w[k] = -1.;
        if len == self.coeff.spans[k].len() {
            self.gs_free[k] = self.coeff.gs_free[k];
            self.gs_damped[k] = self.coeff.gs_damped[k];
        } else {
            let s = self.coeff.spans[k].start;
            let gs = |c: &[f32]| {
                (s..s + len)
                    .map(|i| f64::from(c[i]) * f64::from(self.coeff.gamma[i]).powi(2))
                    .sum()
            };
            self.gs_free[k] = gs(&self.coeff.c_free);
            self.gs_damped[k] = gs(&self.coeff.c_damped);
        }
    }
    /// Silences the strings, the hammers, the board and every noise voice. Never allocates.
    pub(crate) fn silence(&mut self) {
        self.clear_state(false);
    }

    fn clear_state(&mut self, keep_board_tail: bool) {
        for array in [
            &mut self.u,
            &mut self.p,
            &mut self.delta,
            &mut self.g,
            &mut self.gdisp,
            &mut self.c_g,
            &mut self.a_blend,
            &mut self.b_blend,
            &mut self.c_blend,
            &mut self.c_gamma_blend,
            &mut self.ff_u,
            &mut self.ff_p,
        ] {
            array.fill(0.0);
        }
        self.coupled_u.fill(0.0);
        self.coupled_p.fill(0.0);
        self.unc.invalidate();
        *self.phantom_u = [[0.0; MAX_PHANTOM_MODES]; KEYS];
        *self.phantom_p = [[0.0; MAX_PHANTOM_MODES]; KEYS];
        *self.phantom_dc = [0.0; KEYS];
        self.phantom_live = [false; KEYS];
        self.keys = [PhysicalKeyState::default(); KEYS];
        self.gs_blend = [0.0; KEYS];
        self.last_w = [-1.0; KEYS];
        self.peak_vel.fill(0.);
        for k in 0..KEYS {
            self.set_active_len(k, self.coeff.spans[k].len());
        }
        if !keep_board_tail {
            self.board_live = false;
            if let Some(board) = self
                .board_convolutions
                .at(self.coeff.rate_factor, self.coeff.oversample)
            {
                board.reset();
            }
        }
        self.since_check = 0;
        if let Some(bank) = &mut self.noise_bank {
            bank.silence();
        }
    }

    /// Silences everything that sounds, as [`Self::silence`], for a layout swap (review H1):
    /// which keys are down and which dampers the sostenuto holds survive, and each held key's
    /// age is rescaled by `scale` (new engine rate over the old) so its release noise keeps its
    /// length. Never allocates.
    pub(crate) fn clear_for_layout_swap(&mut self, scale: f64) {
        let kept = self.keys;
        self.clear_state(self.keeps_board_tail(scale));
        for (ks, old) in self.keys.iter_mut().zip(kept) {
            ks.held = old.held;
            ks.caught = old.caught;
            ks.strike_vel = old.strike_vel;
            ks.hold_samples = rescale_samples(old.hold_samples, scale);
        }
    }

    /// Number of struck keys whose sound has not been pruned yet.
    pub(crate) fn active_keys(&self) -> usize {
        self.keys.iter().filter(|k| k.struck).count()
    }

    /// Whether the strings, the board or a noise voice can still contribute.
    pub(crate) fn is_active(&self, release_amount: f64, pedal_amount: f64) -> bool {
        self.keys.iter().any(|k| k.live)
            || self.board_live
            || (self.coeff.quality.is_reference() && self.phantom_live.iter().any(|&live| live))
            || self
                .noise_bank
                .as_ref()
                .is_some_and(|a| a.is_active(release_amount, pedal_amount))
    }

    /// The keys' states, for display, at the sustain travel's current damper rest.
    pub(crate) fn key_states(&self, rest: f32) -> [PianoKeyState; KEYS] {
        std::array::from_fn(|k| {
            let ks = &self.keys[k];
            let w = if ks.held || ks.caught || !self.coeff.has_damper[k] {
                0.0
            } else {
                rest
            };
            PianoKeyState {
                held: ks.held,
                sounding: ks.struck,
                undamped: w == 0.0,
            }
        })
    }

    /// Going down, the sostenuto pedal catches the dampers the keys hold up now; going up it
    /// releases them (T-010 D3).
    pub(crate) fn catch_keys(&mut self, catch: bool) {
        for ks in &mut self.keys {
            if catch {
                ks.caught = ks.held;
            } else {
                ks.caught = false;
            }
        }
    }

    /// Whether the sostenuto pedal holds up key `k`'s damper.
    pub(crate) fn caught(&self, k: usize) -> bool {
        self.keys[k].caught
    }

    /// Immediately silences one key without touching the pedal state.
    pub(crate) fn choke(&mut self, k: usize) {
        let (s, e) = (self.coeff.spans[k].start, self.coeff.spans[k].end);
        self.u[s..e].fill(0.0);
        self.p[s..e].fill(0.0);
        self.delta[s..e].fill(0.0);
        self.g[s..e].fill(0.0);
        self.gdisp[s..e].fill(0.0);
        self.c_g[s..e].fill(0.0);
        self.phantom_u[k] = [0.0; MAX_PHANTOM_MODES];
        self.phantom_p[k] = [0.0; MAX_PHANTOM_MODES];
        self.phantom_dc[k] = 0.0;
        self.phantom_live[k] = false;
        self.keys[k] = PhysicalKeyState {
            caught: self.keys[k].caught,
            ..PhysicalKeyState::default()
        };
        if let Some(bank) = &mut self.noise_bank {
            bank.stop_key(k);
        }
    }

    /// A strike: latches the una corda weights, resets the hammer and its contact geometry,
    /// and starts the attack's voice (the knock) at the strike's velocity and level. The
    /// strings keep whatever they hold; the hammer restarts without force, so a re-strike is
    /// continuous (`PhysicalPiano.apply_event!`, `PHYS_ON`).
    pub(crate) fn note_on(&mut self, k: usize, midi_vel: f64, soft: f32, shift: f64) {
        let law = self.model.velocity;
        let level_scale = self.coeff.level_scale[k];
        let n_strings = self.coeff.n_strings[k];
        let v = hammer::hammer_speed(law.v_min, law.v_max, law.gamma, midi_vel) * level_scale;
        if !v.is_finite() || v <= 0.0 {
            return;
        }
        let soft = if soft.is_nan() {
            0.0
        } else {
            soft.clamp(0.0, 1.0)
        };
        let n = usize::from(n_strings);
        let (uc_w, uc_total) = hammer::una_corda_weights(n, f64::from(soft));
        self.set_active_len(k, self.coeff.spans[k].len());
        self.peak_vel[k] = 0.;
        self.keys[k] = PhysicalKeyState {
            held: true,
            caught: self.keys[k].caught,
            struck: true,
            live: true,
            strike_vel: midi_vel,
            hold_samples: 0,
            hammer: HammerState {
                vel: v,
                force: 0.0,
                count: 0,
                mix: hammer::PulseMix::new(midi_vel),
                in_contact: true,
                latched_soft: soft,
                uc_w,
                uc_total,
                shift,
                ..HammerState::default()
            },
        };
        self.last_w[k] = -1.0;
        self.fill_strike_geometry(k, true);
        if let (Some(bank), Some(_)) = (&mut self.noise_bank, &self.model.attack)
            && !self.model.attack_layers.is_empty()
        {
            let weights = PhysicalModelData::velocity_weights(&self.model.attack_layers, midi_vel);
            bank.start_attack(
                k,
                f64::from(FIRST_MIDI) + k as f64,
                weights,
                self.model.attack_below_first_db,
                self.coeff.level_db[k],
                0.0,
            );
        }
    }

    /// Refills the strike geometry of key `k` from the current coefficients and the latched
    /// una corda weights: `g`, `g_disp`, `c_g`, `cross`, `compliance` and the felt stiffness.
    /// With `reset_pos`, the hammer position starts at the strings' displacement at the
    /// strike point (a strike); without it the hammer keeps its position (a coefficient swap).
    fn fill_strike_geometry(&mut self, k: usize, reset_pos: bool) {
        let coeff = &*self.coeff;
        let (s, e) = (coeff.spans[k].start, coeff.spans[k].end);
        let hammer = &self.keys[k].hammer;
        let soft = f64::from(hammer.latched_soft);
        let mut pos = 0.0;
        let mut cross = 0.0;
        let mut compliance = 0.0;
        // A resonator standing for `m` merged strings takes the RMS of their una corda weights
        // so hammer compliance `Σ c g²` and total strike energy match `m` separate strings
        // exactly (review M9).
        let merged_weight = |m: usize| {
            let m = m.clamp(1, hammer.uc_w.len());
            (hammer.uc_w[..m].iter().map(|w| w * w).sum::<f64>() / m as f64).sqrt()
        };
        for i in s..e {
            if coeff.muted[i] {
                self.g[i] = 0.0;
                self.gdisp[i] = 0.0;
                self.c_g[i] = 0.0;
                continue;
            }
            let merged = coeff.merged_count.get(i).map_or(1, |&m| usize::from(m));
            let weight = if merged > 1 {
                merged_weight(merged)
            } else {
                hammer.uc_w[usize::from(coeff.string_idx[i])]
            };
            // without a shift the shape stays exact, also in its last bit
            let shape = if hammer.shift == 0.0 {
                coeff.base_g[i]
            } else {
                coeff.base_g[i] + hammer.shift * coeff.base_dg[i]
            };
            let gv = shape * weight / hammer.uc_total;
            self.g[i] = gv as f32;
            self.gdisp[i] = (gv * self.h / (2.0 * coeff.theta[i])) as f32;
            pos += f64::from(self.gdisp[i]) * f64::from(self.u[i]);
            let c = f64::from(coeff.c_free[i]);
            self.c_g[i] = (c * gv) as f32;
            cross += c * f64::from(coeff.gamma[i]) * gv;
            compliance += c * gv * gv;
        }
        let n = usize::from(coeff.n_strings[k]);
        let hammer = &mut self.keys[k].hammer;
        if reset_pos {
            hammer.pos = pos;
        }
        hammer.cross = cross;
        hammer.compliance = compliance;
        hammer.stiffness = coeff.felt_k[k]
            * (hammer.uc_total / n as f64)
            * (1.0 - soft * (1.0 - coeff.uc_felt_scale[k]));
    }

    /// A release: the key's damper follows the pedal again; the release noise, if any.
    pub(crate) fn note_off(&mut self, k: usize, release_amount: f64) {
        let ks = &mut self.keys[k];
        if !ks.held {
            return;
        }
        ks.held = false;
        let (vel, hold) = (ks.strike_vel, ks.hold_samples);
        if release_amount > 0.0
            && let (Some(noises), Some(bank)) = (&self.model.noises, &mut self.noise_bank)
        {
            bank.start_release(noises, k, vel, hold as f64 * self.h, self.coeff.level_db[k]);
        }
    }

    /// Adds the shared attack and mechanical noise to a rendered chunk.
    pub(crate) fn process_noises(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        release_amount: f64,
        pedal_amount: f64,
    ) {
        if let Some(bank) = &mut self.noise_bank {
            bank.process(left, right, release_amount, pedal_amount);
        }
    }

    /// Applies a freshly swapped coefficient set: the modes the new tuning mutes lose their
    /// state, every key's blend rebuilds from scratch, and a key in hammer contact takes the
    /// new strike geometry (its hammer keeps position and velocity). Never allocates.
    pub(crate) fn apply_swap(&mut self) {
        for i in 0..self.coeff.total {
            if self.coeff.muted[i] {
                self.u[i] = 0.0;
                self.p[i] = 0.0;
                self.delta[i] = 0.0;
            }
        }
        self.last_w.fill(-1.0);
        self.unc.invalidate();
        for k in 0..KEYS {
            self.set_active_len(k, self.active_len[k]);
            if self.keys[k].hammer.in_contact {
                self.fill_strike_geometry(k, false);
            }
        }
    }

    /// The damping weight of every key at the current sustain rest.
    fn damping_weights(&mut self, rest: f32) {
        for k in 0..KEYS {
            let ks = &self.keys[k];
            self.w[k] = if ks.held || ks.caught || !self.coeff.has_damper[k] {
                0.0
            } else {
                rest
            };
        }
    }

    /// Writes the blended coefficients of key `k` for the damping weight `w` (the exact
    /// trapezoidal triple of `σ_int + w (σ_damped − σ_int)`), its `gs`, and — while the hammer
    /// is in contact — the contact geometry that depends on them.
    fn refresh_blend(&mut self, k: usize, w: f32) {
        let coeff = &*self.coeff;
        let (s, e) = (coeff.spans[k].start, coeff.spans[k].end);
        let e = e.min(s + self.active_len[k]);
        let h = self.h;
        let mut gs = 0.0;
        for i in s..e {
            if coeff.muted[i] {
                self.a_blend[i] = 0.0;
                self.b_blend[i] = 0.0;
                self.c_blend[i] = 0.0;
                self.c_gamma_blend[i] = 0.0;
                continue;
            }
            let si = coeff.sigma_int[i];
            let sd = coeff.sigma_damped[i];
            let (a, b, c) = coeff_trapezoid_f32(coeff.theta[i], h, si + f64::from(w) * (sd - si));
            let gamma = f64::from(coeff.gamma[i]);
            self.a_blend[i] = a;
            self.b_blend[i] = b;
            self.c_blend[i] = c as f32;
            self.c_gamma_blend[i] = (c * gamma) as f32;
            gs += c * gamma * gamma;
        }
        self.gs_blend[k] = gs;
    }

    /// Refreshes a key in hammer contact after its damping weight moved: `c_g`, `cross` and
    /// `compliance` follow the new coefficients (as the reference's `refresh!` does).
    fn refresh_contact(&mut self, k: usize, w: f32) {
        let coeff = &*self.coeff;
        let (s, e) = (coeff.spans[k].start, coeff.spans[k].end);
        let mut cross = 0.0;
        let mut compliance = 0.0;
        for i in s..e {
            let c = if w <= 0.0 {
                f64::from(coeff.c_free[i])
            } else if w >= 1.0 {
                f64::from(coeff.c_damped[i])
            } else {
                f64::from(self.c_blend[i])
            };
            let gv = f64::from(self.g[i]);
            self.c_g[i] = (c * gv) as f32;
            cross += c * f64::from(coeff.gamma[i]) * gv;
            compliance += c * gv * gv;
        }
        self.keys[k].hammer.cross = cross;
        self.keys[k].hammer.compliance = compliance;
    }

    /// Derives the damping weights, refreshes the blends whose weight moved, and collects the
    /// chunk's active keys and hammer contacts. Returns `(active, contacts)` counts.
    fn prepare_chunk(&mut self, rest: f32, sympathetic: bool) -> (usize, usize) {
        self.damping_weights(rest);
        let mut active_n = 0;
        let mut contact_n = 0;
        for k in 0..KEYS {
            let w = self.w[k];
            if !self.keys[k].live && !(sympathetic && w < 1.0) {
                continue;
            }
            if !self.keys[k].struck && self.active_len[k] != self.coeff.symp_len[k] {
                self.set_active_len(k, self.coeff.symp_len[k]);
            } else if sympathetic && w < 1.0 && self.active_len[k] < self.coeff.symp_len[k] {
                // A struck key whose culling went below its sympathetic prefix gets the prefix
                // back while its damper is lifted (review M3): the culled modes are zero and
                // pick the bridge's energy up again like an unstruck key's.
                self.set_active_len(k, self.coeff.symp_len[k]);
            }
            if w != self.last_w[k] {
                if w > 0.0 && w < 1.0 {
                    self.refresh_blend(k, w);
                }
                if self.keys[k].hammer.in_contact {
                    self.refresh_contact(k, w);
                }
                self.last_w[k] = w;
            }
            self.active[active_n] = k;
            active_n += 1;
            if self.keys[k].hammer.in_contact {
                self.contacts[contact_n] = k;
                contact_n += 1;
            }
        }
        (active_n, contact_n)
    }

    /// Renders one chunk of at most [`MAX_BLOCK`] samples. Never allocates.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::dsp) fn render_chunk(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        sustain: f32,
        pedal_settings: &PedalSettings,
        sympathetic: bool,
        sympathetic_amount: f64,
        phantom_amount: f64,
        executor: &mut Executor,
        min_work: usize,
    ) {
        if self.model.strings == PhysicalStrings::Uncoupled {
            return self.render_chunk_uncoupled(
                left,
                right,
                sustain,
                pedal_settings,
                sympathetic_amount,
                phantom_amount,
                executor,
                min_work,
            );
        }
        let n = left.len();
        debug_assert_eq!(n, right.len());
        let rest = pedal_settings.rest(sustain);
        self.sympathetic = sympathetic;
        let (active_n, contact_n) = self.prepare_chunk(rest, sympathetic);
        // Held keys always age (for release-noise hold decay), even after strings decay to silence.
        let samples = n as u64;
        for ks in self.keys.iter_mut() {
            if ks.held {
                ks.hold_samples = ks.hold_samples.saturating_add(samples);
            }
        }
        // T-060: at amount 0 the phantom resonator states and DC means are zeroed, so toggling
        // 1 → 0 → 1 never emits stale state (the reference's `set_phantom_amount!`).
        if phantom_amount == 0.0 && self.phantom_live.iter().any(|&v| v) {
            *self.phantom_u = [[0.0; MAX_PHANTOM_MODES]; KEYS];
            *self.phantom_p = [[0.0; MAX_PHANTOM_MODES]; KEYS];
            *self.phantom_dc = [0.0; KEYS];
            self.phantom_live = [false; KEYS];
        }
        // Zero CPU at rest: nothing is live, the board is silent and no hammer touches.
        if !self.keys.iter().any(|k| k.live)
            && !self.board_live
            && !self.phantom_live.iter().any(|&v| v)
        {
            return;
        }
        // Merge contiguous active keys with the same damping mode into runs, and compute the
        // constant chunk bridge conductance `gsum` once per chunk.
        let mut force_runs_n = 0usize;
        let mut adv_runs_n = 0usize;
        let mut gsum = 0.0f64;
        for idx in 0..active_n {
            let k = self.active[idx];
            let w_k = self.w[k];
            let decay = if w_k <= 0.0 {
                gsum += self.gs_free[k];
                RunDecay::Free
            } else if w_k >= 1.0 {
                gsum += self.gs_damped[k];
                RunDecay::Damped
            } else {
                gsum += self.gs_blend[k];
                RunDecay::Blended
            };
            let start = self.coeff.spans[k].start;
            let span = start..start + self.active_len[k];
            if force_runs_n > 0
                && self.force_runs[force_runs_n - 1].end == span.start
                && self.force_runs[force_runs_n - 1].decay == decay
            {
                self.force_runs[force_runs_n - 1].end = span.end;
            } else {
                self.force_runs[force_runs_n] = ActiveRun {
                    start: span.start,
                    end: span.end,
                    decay,
                };
                force_runs_n += 1;
            }
            if !self.keys[k].hammer.in_contact {
                if adv_runs_n > 0
                    && self.adv_runs[adv_runs_n - 1].end == span.start
                    && self.adv_runs[adv_runs_n - 1].decay == decay
                {
                    self.adv_runs[adv_runs_n - 1].end = span.end;
                } else {
                    self.adv_runs[adv_runs_n] = ActiveRun {
                        start: span.start,
                        end: span.end,
                        decay,
                    };
                    adv_runs_n += 1;
                }
            }
        }
        // T-024 D4: the coupled step needs a barrier per sample, which CLAP's thread-pool
        // forbids, so only dedicated workers share it.
        let pool = match executor {
            Executor::Dedicated(pool) => Some(*pool).filter(|pool| {
                let mut weights = [0; KEYS];
                for &k in &self.active[..active_n] {
                    weights[k] = self.active_len[k];
                }
                self.tasks.plan(
                    &weights,
                    chunk_min_work(physical_min_work(min_work), n),
                    pool,
                    &self.coeff,
                )
            }),
            _ => None,
        };
        if pool.is_some() {
            for &k in &self.active[..active_n] {
                let start = self.coeff.spans[k].start;
                let (a, b, c) = if self.w[k] <= 0. {
                    (
                        &self.coeff.a_free,
                        &self.coeff.b_free,
                        &self.coeff.c_gamma_free,
                    )
                } else if self.w[k] >= 1. {
                    (
                        &self.coeff.a_damped,
                        &self.coeff.b_damped,
                        &self.coeff.c_gamma_damped,
                    )
                } else {
                    (&self.a_blend, &self.b_blend, &self.c_gamma_blend)
                };
                self.tasks.stage(
                    k,
                    start..start + self.active_len[k],
                    &self.u,
                    &self.p,
                    a,
                    b,
                    c,
                    &self.g,
                    &self.gdisp,
                    &self.c_g,
                    self.keys[k].hammer.in_contact,
                    phantom_amount > 0. && self.coeff.phantom.n_modes[k] > 0,
                    self.coeff.spans[k].len(),
                );
            }
        }
        let first_force = pool.map(|pool| self.tasks.pass(pool, None, true));
        let Self {
            tasks,
            coeff,
            keys,
            u,
            p,
            delta,
            g,
            gdisp,
            c_g,
            a_blend,
            b_blend,
            c_gamma_blend,
            gs_free,
            gs_damped,
            gs_blend,
            coupled_u,
            coupled_p,
            ff_u,
            ff_p,
            phantom_u,
            phantom_p,
            phantom_dc,
            phantom_live,
            f_transverse,
            f_board,
            active,
            force_runs,
            adv_runs,
            contacts,
            w,
            board_live,
            arch,
            h,
            ..
        } = self;
        arch.dispatch(StepChunk {
            workers: pool.map(|pool| (&*tasks, pool)),
            first_force,
            coeff,
            keys,
            u,
            p,
            delta,
            g,
            gdisp,
            c_g,
            a_blend,
            b_blend,
            c_gamma_blend,
            gs_free,
            gs_damped,
            gs_blend,
            coupled_u,
            coupled_p,
            ff_u,
            ff_p,
            phantom_amount,
            phantom_u,
            phantom_p,
            phantom_dc,
            phantom_live,
            f_transverse: &mut f_transverse[..n],
            f_board: &mut f_board[..n],
            active: &active[..active_n],
            force_runs: &force_runs[..force_runs_n],
            adv_runs: &adv_runs[..adv_runs_n],
            contacts: &contacts[..contact_n],
            w,
            gsum,
            h: *h,
            left: &mut *left,
            right: &mut *right,
            board_live,
        });
        if let Some(board) = self
            .board_convolutions
            .at(self.coeff.rate_factor, self.coeff.oversample)
        {
            self.board_live = board.process(&self.f_board[..n], left, right);
        }
        if let Some(pool) = pool {
            for &k in &self.active[..active_n] {
                self.tasks.with_key(k, |key| {
                    let start = self.coeff.spans[k].start;
                    let n = self.active_len[k];
                    self.u[start..start + n].copy_from_slice(&key.u[..n]);
                    self.p[start..start + n].copy_from_slice(&key.p[..n]);
                });
            }
            self.tasks.finish(pool);
        }
        self.since_check += n;
        if self.since_check >= CHECK_INTERVAL {
            self.since_check = 0;
            self.check_activity();
        }
    }

    /// Retires keys whose state fell silent and the board with them. Never allocates.
    fn check_activity(&mut self) {
        let prune_bound = if self.coeff.quality.is_reference() {
            REFERENCE_PRUNE_BOUND
        } else {
            PRUNE_BOUND
        };
        let mut bounds = [0.0f64; KEYS];
        let mut total = 0.0f64;
        for k in 0..KEYS {
            let ks = &self.keys[k];
            if ks.hammer.in_contact {
                total = f64::INFINITY;
                continue;
            }
            if !ks.live {
                continue;
            }
            let (s, e) = (self.coeff.spans[k].start, self.coeff.spans[k].end);
            if ks.struck && !self.coeff.quality.disable_culling {
                // Weights in 0..=1 per key (`cull_weight`): the bound stays in the strings'
                // units, so the prune floor means the same on keys with and without phantom
                // slope weights.
                let contribution = |i: usize| {
                    f64::from(self.coeff.cull_weight[i])
                        * (f64::from(self.p[i]).abs() + f64::from(self.u[i]).abs())
                };
                let mut len = self.active_len[k];
                self.peak_vel[k] = self.peak_vel[k].max((s..s + len).map(contribution).sum());
                let pad = super::super::resonator::PAD;
                let threshold = (self.peak_vel[k] * 10f64.powf(f64::from(self.cull_db) / 20.))
                    .max(prune_bound)
                    / (self.coeff.spans[k].len() / pad).max(1) as f64;
                // Culling trims trailing chunks only: the first chunk (the fundamental) is
                // left to the prune bound, and an undamped key keeps its sympathetic prefix
                // while the bridge runs (review M3).
                let floor = if self.sympathetic && self.w[k] < 1.0 {
                    self.coeff.symp_len[k].max(pad)
                } else {
                    pad
                };
                while len >= floor + pad
                    && (s + len - pad..s + len).map(contribution).sum::<f64>() < threshold
                {
                    len -= pad;
                }
                if len < self.active_len[k] {
                    let end = s + self.active_len[k];
                    self.u[s + len..end].fill(0.);
                    self.p[s + len..end].fill(0.);
                    self.delta[s + len..end].fill(0.);
                    self.set_active_len(k, len);
                }
            }
            let mut bound = 0.0f64;
            for i in s..e {
                bound = bound
                    .max(f64::from(self.u[i]).abs())
                    .max(f64::from(self.p[i]).abs());
            }
            bounds[k] = bound;
            total += bound;
        }
        for k in 0..KEYS {
            let ks = &mut self.keys[k];
            if !ks.live || ks.hammer.in_contact {
                continue;
            }
            // A key whose damper rests may still be building up from the bridge; only the
            // bridge's own silence releases it.
            if bounds[k] < prune_bound && (self.w[k] >= 1.0 || total < prune_bound) {
                let (s, e) = (self.coeff.spans[k].start, self.coeff.spans[k].end);
                self.u[s..e].fill(0.0);
                self.p[s..e].fill(0.0);
                self.delta[s..e].fill(0.0);
                ks.live = false;
                ks.struck = false;
            }
        }
        // T-060: retire a key's phantom resonators once the key itself is silent and their
        // state fell below the bound.
        for k in 0..KEYS {
            if !self.phantom_live[k] || self.keys[k].live {
                continue;
            }
            let mut bound = self.phantom_dc[k].abs();
            for r in 0..MAX_PHANTOM_MODES {
                bound = bound
                    .max(self.phantom_u[k][r].abs())
                    .max(self.phantom_p[k][r].abs());
            }
            if bound < prune_bound {
                self.phantom_u[k] = [0.0; MAX_PHANTOM_MODES];
                self.phantom_p[k] = [0.0; MAX_PHANTOM_MODES];
                self.phantom_dc[k] = 0.0;
                self.phantom_live[k] = false;
            }
        }
        if self.board_response.is_some() {
            return;
        }
        let mut board_bound = 0.0f64;
        for j in 0..self.coeff.board.nc {
            board_bound = board_bound
                .max(self.coupled_u[j].abs())
                .max(self.coupled_p[j].abs());
        }
        for i in 0..self.coeff.board.ff.len {
            board_bound = board_bound
                .max(f64::from(self.ff_u[i]).abs())
                .max(f64::from(self.ff_p[i]).abs());
        }
        self.board_live = board_bound >= prune_bound;
        if !self.board_live {
            self.coupled_u.fill(0.0);
            self.coupled_p.fill(0.0);
            self.ff_u.fill(0.0);
            self.ff_p.fill(0.0);
        }
    }
}

/// The string slopes' energies `(e_k, o_k)` that drive key `k`'s phantoms. `u` starts at bank
/// index `offset`.
#[inline(always)]
pub(super) fn phantom_slope(
    ph: &super::coeffs::PhantomCoeffs,
    k: usize,
    u: &[f32],
    offset: usize,
) -> (f64, f64) {
    if ph.simd_stride[k] != 0 {
        kernel::phantom_slope_regular(
            &ph.simd_w[ph.simd_w_spans[k].clone()],
            &u[ph.simd_u_spans[k].start - offset..ph.simd_u_spans[k].end - offset],
            ph.simd_stride[k],
        )
    } else {
        let mut sums = [0.0f64; 12];
        for idx in ph.slope_spans[k].clone() {
            sums[usize::from(ph.slope_slot[idx])] +=
                ph.slope_weight[idx] * f64::from(u[ph.slope_mode_idx[idx] as usize - offset]);
        }
        let (mut ek, mut ok) = (0.0f64, 0.0f64);
        for sq in 0..6 {
            let se = sums[2 * sq];
            let so = sums[2 * sq + 1];
            ek += se * se + so * so;
            ok += se * so;
        }
        (ek, 2.0 * ok)
    }
}

/// Active modes below which the physical core stays on one thread: its per-sample barriers cost
/// more than the measured core's one batch per chunk. At least 2048 unless tuned.
fn physical_min_work(min_work: usize) -> usize {
    let work = min_work.saturating_mul(4);
    if min_work == DEFAULT_MIN_WORK_PER_TASK {
        work.max(2048)
    } else {
        work
    }
}

/// One chunk's coupled physical step dispatched once into the active SIMD target.
struct StepChunk<'a> {
    /// The string-side tasks and the threads that run them; `None` runs the strings here.
    workers: Option<(&'a StringTasks, &'a RealTimePool)>,
    first_force: Option<f64>,
    coeff: &'a PhysicalCoeffSet,
    keys: &'a mut [PhysicalKeyState; KEYS],
    u: &'a mut [f32],
    p: &'a mut [f32],
    delta: &'a mut [f32],
    g: &'a [f32],
    gdisp: &'a [f32],
    c_g: &'a [f32],
    a_blend: &'a [f32],
    b_blend: &'a [f32],
    c_gamma_blend: &'a [f32],
    gs_free: &'a [f64; KEYS],
    gs_damped: &'a [f64; KEYS],
    gs_blend: &'a [f64; KEYS],
    coupled_u: &'a mut [f64],
    coupled_p: &'a mut [f64],
    ff_u: &'a mut [f32],
    ff_p: &'a mut [f32],
    /// The phantom (longitudinal) amount of the chunk (T-060).
    phantom_amount: f64,
    phantom_u: &'a mut [[f64; MAX_PHANTOM_MODES]; KEYS],
    phantom_p: &'a mut [[f64; MAX_PHANTOM_MODES]; KEYS],
    phantom_dc: &'a mut [f64; KEYS],
    phantom_live: &'a mut [bool; KEYS],
    f_transverse: &'a mut [f32],
    f_board: &'a mut [f32],
    active: &'a [usize],
    force_runs: &'a [ActiveRun],
    adv_runs: &'a [ActiveRun],
    contacts: &'a [usize],
    w: &'a [f32; KEYS],
    gsum: f64,
    h: f64,
    left: &'a mut [f32],
    right: &'a mut [f32],
    board_live: &'a mut bool,
}

impl pulp::WithSimd for StepChunk<'_> {
    type Output = ();

    #[inline(always)]
    fn with_simd<S: pulp::Simd>(self, simd: S) {
        let coeff = self.coeff;
        let board = &coeff.board;
        let d = 1.0 + self.gsum * board.y;
        let sweeps = if self.contacts.len() <= 1 {
            1
        } else if coeff.quality.is_reference() {
            16
        } else {
            3
        };
        let mut bridge_any_moved = false;
        let n = self.left.len();
        let mut next_force = self.first_force;
        let tasks = self.workers.map(|(tasks, _)| tasks);
        for t in 0..n {
            let vfree = board.free_velocity(self.coupled_u, self.coupled_p);
            // Active string runs' free force into a single SIMD accumulator.
            // Not a closure: it would be compiled without the dispatched SIMD target.
            let ffree = if let Some(f) = next_force.take() {
                f
            } else {
                let mut acc = simd.splat_f32s(0.0);
                for run in self.force_runs {
                    let (s, e) = (run.start, run.end);
                    let (a, b) = match run.decay {
                        RunDecay::Free => (&coeff.a_free[s..e], &coeff.b_free[s..e]),
                        RunDecay::Damped => (&coeff.a_damped[s..e], &coeff.b_damped[s..e]),
                        RunDecay::Blended => (&self.a_blend[s..e], &self.b_blend[s..e]),
                    };
                    kernel::free_force_simd(
                        simd,
                        a,
                        b,
                        &coeff.gamma[s..e],
                        &self.u[s..e],
                        &self.p[s..e],
                        &mut self.delta[s..e],
                        &mut acc,
                    );
                }
                f64::from(simd.reduce_sum_f32s(acc))
            };
            // Hammer/bridge Gauss-Seidel sweeps over keys in contact.
            let mut extra = 0.0f64;
            for &k in self.contacts {
                if self.keys[k].hammer.in_contact {
                    if let Some(bank) = &coeff.pulses {
                        let h = &mut self.keys[k].hammer;
                        h.force = bank.force(k, h.mix, h.count) * coeff.level_scale[k];
                    }
                    extra += self.keys[k].hammer.cross * self.keys[k].hammer.force;
                }
            }
            if coeff.pulses.is_none() && !self.contacts.is_empty() {
                for _ in 0..sweeps {
                    let mut change = 0.0f64;
                    for &k in self.contacts {
                        let ks = &mut self.keys[k];
                        if !ks.hammer.in_contact {
                            continue;
                        }
                        let (s, e) = (coeff.spans[k].start, coeff.spans[k].end);
                        extra -= ks.hammer.cross * ks.hammer.force;
                        let v = (vfree + board.y * (ffree + extra)) / d;
                        let (probe_v, probe_y) = if let Some(tasks) = tasks {
                            tasks.with_key(k, |key| key.probe)
                        } else {
                            kernel::contact_probe_simd(
                                simd,
                                &self.g[s..e],
                                &self.gdisp[s..e],
                                &self.u[s..e],
                                &self.p[s..e],
                                &self.delta[s..e],
                            )
                        };
                        let string_v = probe_v - ks.hammer.cross * v;
                        let rel = ks.hammer.vel - string_v;
                        let deformation = ks.hammer.pos - probe_y + self.h / 2.0 * rel;
                        let compliance = self.h / (2.0 * coeff.hammer_mass[k])
                            + (ks.hammer.compliance
                                - (board.y / d) * ks.hammer.cross * ks.hammer.cross)
                                .max(0.0);
                        let f = hammer::solve_hammer_force(
                            deformation,
                            rel,
                            self.h / 2.0 * compliance,
                            compliance,
                            ks.hammer.stiffness,
                            coeff.felt_p[k],
                            coeff.felt_alpha[k],
                        )
                        .0;
                        change = change.max((f - ks.hammer.force).abs());
                        ks.hammer.force = f;
                        extra += ks.hammer.cross * f;
                    }
                    if change < 1e-12 {
                        break;
                    }
                }
            }
            // Bridge force and velocity.
            let big_f = (ffree - self.gsum * vfree + extra) / d;
            let vbridge = vfree + board.y * big_f;
            let vb = vbridge as f32;
            // Non-contact active string runs.
            if tasks.is_none() {
                for run in self.adv_runs {
                    let (s, e) = (run.start, run.end);
                    let c_gamma = match run.decay {
                        RunDecay::Free => &coeff.c_gamma_free[s..e],
                        RunDecay::Damped => &coeff.c_gamma_damped[s..e],
                        RunDecay::Blended => &self.c_gamma_blend[s..e],
                    };
                    kernel::advance_strings_free_simd(
                        simd,
                        &coeff.two_theta[s..e],
                        c_gamma,
                        &self.delta[s..e],
                        &mut self.u[s..e],
                        &mut self.p[s..e],
                        vb,
                    );
                }
            }
            // Contact keys (including any that released mid-chunk).
            for &k in self.contacts {
                let (s, e) = (coeff.spans[k].start, coeff.spans[k].end);
                let w_k = self.w[k];
                let c_gamma = if w_k <= 0.0 {
                    &coeff.c_gamma_free[s..e]
                } else if w_k >= 1.0 {
                    &coeff.c_gamma_damped[s..e]
                } else {
                    &self.c_gamma_blend[s..e]
                };
                let ks = &mut self.keys[k];
                if let Some(tasks) = tasks {
                    tasks.set_force(k, ks.hammer.in_contact.then_some(ks.hammer.force as f32));
                }
                if ks.hammer.in_contact {
                    if tasks.is_none() {
                        kernel::advance_strings_contact_simd(
                            simd,
                            &coeff.two_theta[s..e],
                            c_gamma,
                            &self.c_g[s..e],
                            &self.delta[s..e],
                            &mut self.u[s..e],
                            &mut self.p[s..e],
                            ks.hammer.force as f32,
                            vb,
                        );
                    }
                    if let Some(bank) = &coeff.pulses {
                        ks.hammer.count += 1;
                        if ks.hammer.count >= bank.len(k, ks.hammer.mix) {
                            ks.hammer.in_contact = false;
                            ks.hammer.force = 0.;
                        }
                        continue;
                    }
                    let dv = -self.h * ks.hammer.force / coeff.hammer_mass[k];
                    ks.hammer.pos += self.h * (ks.hammer.vel + dv / 2.0);
                    ks.hammer.vel += dv;
                    ks.hammer.count += 1;
                    if (ks.hammer.force == 0.0
                        && ks.hammer.vel < 0.0
                        && ks.hammer.pos < RELEASE_POS)
                        || ks.hammer.count >= coeff.max_contact_samples
                    {
                        ks.hammer.in_contact = false;
                        ks.hammer.force = 0.0;
                    }
                } else if tasks.is_none() {
                    kernel::advance_strings_free_simd(
                        simd,
                        &coeff.two_theta[s..e],
                        c_gamma,
                        &self.delta[s..e],
                        &mut self.u[s..e],
                        &mut self.p[s..e],
                        vb,
                    );
                }
            }
            if let Some((tasks, pool)) = self.workers {
                next_force = Some(tasks.pass(pool, Some(vb), t + 1 < n));
            }
            // Mark sympathetically excited active keys live on the exact sample the bridge
            // first moves (matching `PhysicalPiano.advance_strings!`), before `step_phantom`
            // runs, so block-size 1 vs 64/513 stay bit-tightly aligned.
            if !bridge_any_moved && vbridge != 0.0 {
                bridge_any_moved = true;
                for &k in self.active {
                    let w_k = self.w[k];
                    let gs_k = if w_k <= 0.0 {
                        self.gs_free[k]
                    } else if w_k >= 1.0 {
                        self.gs_damped[k]
                    } else {
                        self.gs_blend[k]
                    };
                    if gs_k > 0.0 {
                        self.keys[k].live = true;
                    }
                }
            }
            // T-060: the longitudinal (phantom) resonators of the bass, stepped on the freshly
            // advanced string state (the reference's `step_phantom!`); their force adds to the
            // direct and feed-forward radiation only, never to the coupled board modes.
            let mut f_long = 0.0f64;
            let ph = &coeff.phantom;
            if self.phantom_amount > 0.0 && ph.has_phantom {
                for &kb in &ph.active_keys {
                    let k = usize::from(kb);
                    if !self.keys[k].live && !self.phantom_live[k] {
                        continue;
                    }
                    let n_m = usize::from(ph.n_modes[k]);
                    let (e_k, o_k) = if !self.keys[k].live {
                        (0., 0.)
                    } else if let Some(tasks) = tasks {
                        tasks.with_key(k, |key| key.slope)
                    } else {
                        phantom_slope(ph, k, self.u, 0)
                    };
                    self.phantom_dc[k] += ph.alpha_dc * (e_k - self.phantom_dc[k]);
                    let e_ac = e_k - self.phantom_dc[k];
                    for r in 0..n_m {
                        let drv = if ph.parity[k][r] == 0 { e_ac } else { o_k };
                        let dw = ph.a[k][r] * self.phantom_p[k][r]
                            + ph.b[k][r] * self.phantom_u[k][r]
                            + ph.drive[k][r] * drv;
                        let w = self.phantom_p[k][r] + dw;
                        let du = ph.theta[k][r] * w;
                        f_long += ph.gain[k][r] * (self.phantom_u[k][r] + du);
                        self.phantom_p[k][r] += 2.0 * dw;
                        self.phantom_u[k][r] += 2.0 * du;
                    }
                    if self.keys[k].live {
                        self.phantom_live[k] = true;
                    }
                }
                f_long *= self.phantom_amount;
            }
            let f_rad = big_f + f_long;
            self.f_board[t] = f_rad as f32;
            if board.ff.transverse_len != 0 {
                self.f_transverse[t] = big_f as f32;
            }
            if f_rad != 0.0 || (board.ff.transverse_len != 0 && big_f != 0.0) {
                *self.board_live = true;
            }
            // Coupled board modes (transverse force only, exact passivity) and direct radiation.
            let mut l = board.direct_gain[0] * f_rad;
            let mut r = board.direct_gain[1] * f_rad;
            for j in 0..board.nc {
                let dw = board.a[j] * self.coupled_p[j]
                    + board.b[j] * self.coupled_u[j]
                    + board.drive[j] * big_f;
                let wv = self.coupled_p[j] + dw;
                let du = board.theta[j] * wv;
                let u_mid = self.coupled_u[j] + du;
                l += board.re1[j] * wv + board.im1[j] * u_mid;
                r += board.re2[j] * wv + board.im2[j] * u_mid;
                self.coupled_p[j] += 2.0 * dw;
                self.coupled_u[j] += 2.0 * du;
            }
            self.left[t] += l as f32;
            self.right[t] += r as f32;
        }
        // Feed-forward soundboard modes, block-wise inside the same SIMD dispatch.
        kernel::ff_board_block_simd(
            simd,
            &board.ff,
            &mut self.ff_u[..board.ff.len],
            &mut self.ff_p[..board.ff.len],
            [self.f_transverse, self.f_board],
            self.left,
            self.right,
        );
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn physical_engine() -> PhysicalEngine {
        physical_engine_with_board(Board::Modal)
    }

    fn physical_engine_with_board(board: Board) -> PhysicalEngine {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../models/piano/salamander-c5-physical/2026-12-10");
        let file = crate::model_file::PianoModelV8::load(&dir).unwrap();
        let data = Arc::new(PhysicalModelData::new(&file).unwrap());
        let mut e = PhysicalEngine::new(data, board);
        e.prepare(48_000.0, &Settings::default(), None, None, None);
        e
    }

    #[test]
    fn feed_forward_board_has_resistive_admittance_and_no_bridge_feedback() {
        let mut e = physical_engine_with_board(Board::FeedForward);
        let modal = physical_engine();
        let board = &e.coeff.board;
        assert_eq!(modal.coeff.board.nc, 11);
        assert_eq!(board.nc, 0);
        assert!(board.feedback.is_empty());
        assert_eq!(board.y.to_bits(), e.model.soundboard.y0.to_bits());
        assert_eq!(board.direct_gain, modal.coeff.board.direct_gain);
        assert_eq!(board.ff.drive.iter().filter(|&&c| c != 0.0).count(), 334);
        assert_eq!(
            &board.ff.drive[board.ff.transverse_len..],
            &modal.coeff.board.ff.drive
        );

        let k = 27; // C3
        e.note_on(k, 90.0, 0.0, 0.0);
        let (mut l, mut r) = ([0.0; 64], [0.0; 64]);
        e.render_chunk(
            &mut l,
            &mut r,
            0.0,
            &PedalSettings::default(),
            false,
            1.0,
            1.0,
            &mut Executor::Inline,
            384,
        );
        assert!(
            e.f_board.iter().any(|&f| f != 0.0),
            "string drives the board"
        );
        assert!(e.ff_p.iter().any(|&p| p != 0.0), "feed-forward modes ring");
        assert_eq!(e.coeff.board.free_velocity(&e.coupled_u, &e.coupled_p), 0.0);
    }

    #[test]
    fn feed_forward_phantoms_skip_the_formerly_coupled_modes() {
        let render = |phantom_amount| {
            let mut e = physical_engine_with_board(Board::FeedForward);
            e.note_on(0, 115.0, 0.0, 0.0); // A0
            let (mut l, mut r) = ([0.0; 64], [0.0; 64]);
            for _ in 0..32 {
                e.render_chunk(
                    &mut l,
                    &mut r,
                    0.0,
                    &PedalSettings::default(),
                    false,
                    1.0,
                    phantom_amount,
                    &mut Executor::Inline,
                    384,
                );
            }
            e
        };
        let off = render(0.0);
        let on = render(1.0);
        let low = off.model.soundboard.n_coupled;
        assert_ne!(
            on.f_board, off.f_board,
            "phantoms contribute to radiated force"
        );
        let high = off.coeff.board.ff.transverse_len;
        assert_ne!(
            on.ff_p[high..],
            off.ff_p[high..],
            "higher board modes receive phantoms"
        );
        assert_eq!(
            on.ff_p[..low],
            off.ff_p[..low],
            "low modes receive transverse force only"
        );
        assert_eq!(
            on.ff_u[..low],
            off.ff_u[..low],
            "low modes receive transverse force only"
        );
    }

    /// Review regression (Opus #2): a same-sample NoteOn + NoteOff when `last_w` is already 1.0
    /// must still refresh the contact's `cross`/`compliance` to the damped coefficients.
    #[test]
    fn same_sample_strike_and_release_uses_damped_contact_geometry() {
        let mut e = physical_engine();
        let k = 39; // C4
        let ps = PedalSettings::default();
        let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
        // First settle `last_w[k] = 1.0` on a released sounding note.
        e.note_on(k, 80.0, 0.0, 0.0);
        e.render_chunk(
            &mut l,
            &mut r,
            0.0,
            &ps,
            false,
            1.0,
            1.0,
            &mut Executor::Inline,
            384,
        );
        e.note_off(k, 0.0);
        e.render_chunk(
            &mut l,
            &mut r,
            0.0,
            &ps,
            false,
            1.0,
            1.0,
            &mut Executor::Inline,
            384,
        );
        assert_eq!(e.last_w[k], 1.0);
        // Now strike and immediately release before any chunk renders.
        e.note_on(k, 80.0, 0.0, 0.0);
        e.note_off(k, 0.0);
        let free_cross = e.keys[k].hammer.cross;
        e.prepare_chunk(1.0, false);
        let (s, end) = (e.coeff.spans[k].start, e.coeff.spans[k].end);
        let damped_cross: f64 = (s..end)
            .map(|i| {
                f64::from(e.coeff.c_damped[i]) * f64::from(e.coeff.gamma[i]) * f64::from(e.g[i])
            })
            .sum();
        assert!(
            (free_cross - damped_cross).abs() > 1e-12,
            "test fixture must distinguish free and damped cross"
        );
        assert!(
            (e.keys[k].hammer.cross - damped_cross).abs() < 1e-12,
            "contact cross stayed on free ({}) instead of damped ({damped_cross})",
            e.keys[k].hammer.cross
        );
    }

    /// Review regression (Opus #3): a held key continues ageing `hold_samples` even after its
    /// strings and board have decayed to silence.
    #[test]
    fn held_key_ages_even_when_engine_is_silent() {
        let mut e = physical_engine();
        let k = 39;
        let ps = PedalSettings::default();
        e.keys[k].held = true;
        e.keys[k].hold_samples = 0;
        let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
        e.render_chunk(
            &mut l,
            &mut r,
            0.0,
            &ps,
            false,
            1.0,
            1.0,
            &mut Executor::Inline,
            384,
        );
        assert_eq!(e.keys[k].hold_samples, 64);
    }

    fn at_level(level: crate::dsp::QualityLevel) -> Settings {
        Settings {
            quality: crate::dsp::QualitySettings {
                level,
                custom: crate::dsp::QualityProfile::ULTRA,
            },
            ..Settings::default()
        }
    }

    /// Renders `seconds` in 64-sample chunks at the given sustain travel.
    fn run(e: &mut PhysicalEngine, seconds: f64, sustain: f32, sympathetic: bool) {
        let ps = PedalSettings::default();
        let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
        for _ in 0..(seconds * 48_000.0 / 64.0) as usize {
            e.render_chunk(
                &mut l,
                &mut r,
                sustain,
                &ps,
                sympathetic,
                1.0,
                1.0,
                &mut Executor::Inline,
                384,
            );
        }
    }

    /// `Σ |u| + |p|` over the key's sympathetic prefix.
    fn prefix_level(e: &PhysicalEngine, k: usize) -> f64 {
        let s = e.coeff.spans[k].start;
        (s..s + e.coeff.symp_len[k])
            .map(|i| f64::from(e.u[i]).abs() + f64::from(e.p[i]).abs())
            .sum()
    }

    /// Review M3: a struck key whose decayed partials were culled keeps (or gets back) its
    /// sympathetic prefix while its damper is lifted, so it still answers another key's strike
    /// through the bridge, as an unstruck key does.
    #[test]
    fn a_culled_struck_key_keeps_its_sympathetic_prefix() {
        let (c2, c3) = (15, 27);
        let mut e = physical_engine();
        e.prepare(
            48_000.0,
            &at_level(crate::dsp::QualityLevel::High),
            None,
            None,
            None,
        );
        let symp = e.coeff.symp_len[c2];
        assert!(
            symp > 0 && symp < e.coeff.spans[c2].len(),
            "fixture: C2 has a sympathetic prefix shorter than its span"
        );
        // culling far harsher than any level, so it reaches the prefix quickly
        e.cull_db = -40.0;
        e.note_on(c2, 110.0, 0.0, 0.0);
        e.note_off(c2, 0.0);
        run(&mut e, 1.5, 1.0, true); // sustain down: the bridge runs
        assert!(e.keys[c2].struck, "fixture: C2 still sounds");
        assert!(
            e.active_len[c2] >= symp,
            "C2 culled into its sympathetic prefix: {} < {symp}",
            e.active_len[c2]
        );
        // a struck key whose culling went below the prefix gets it back while undamped
        let s = e.coeff.spans[c2].start;
        e.u[s..s + e.active_len[c2]].fill(0.0);
        e.p[s..s + e.active_len[c2]].fill(0.0);
        e.set_active_len(c2, 0);
        let mut quiet = e.clone();
        e.note_on(c3, 110.0, 0.0, 0.0);
        run(&mut e, 0.2, 1.0, true);
        run(&mut quiet, 0.2, 1.0, true);
        assert_eq!(e.active_len[c2], symp);
        let (struck, alone) = (prefix_level(&e, c2), prefix_level(&quiet, c2));
        assert!(
            struck > 1.1 * alone && struck > 0.0,
            "C2 did not answer C3 sympathetically: {struck:e} vs {alone:e} without C3"
        );
    }

    /// Review M9: a resonator standing for `m` merged strings takes the RMS of the strings'
    /// una corda weights (the first string's weight, always 1, made merged partials 1.8–3 dB
    /// too loud under the soft pedal); separate strings keep their own weight.
    #[test]
    fn merged_strings_take_the_rms_una_corda_weight() {
        let mut e = physical_engine();
        let settings = Settings {
            quality: crate::dsp::QualitySettings {
                level: crate::dsp::QualityLevel::Custom,
                custom: crate::dsp::QualityProfile {
                    separate_string_partials: 4,
                    ..crate::dsp::QualityProfile::ULTRA
                },
            },
            ..Settings::default()
        };
        e.prepare(48_000.0, &settings, None, None, None);
        let k = 39;
        e.note_on(k, 100.0, 1.0, 0.0);
        let n = usize::from(e.coeff.n_strings[k]);
        let (w, total) = hammer::una_corda_weights(n, 1.0);
        assert!(
            n > 1 && w[n - 1] < 1.0,
            "fixture: una corda lightens a string"
        );
        let mut merged = 0;
        for i in e.coeff.spans[k].clone() {
            if e.coeff.muted[i] {
                continue;
            }
            let m = usize::from(e.coeff.merged_count[i]);
            let weight = if m > 1 {
                merged += 1;
                (w[..m].iter().map(|x| x * x).sum::<f64>() / m as f64).sqrt()
            } else {
                w[usize::from(e.coeff.string_idx[i])]
            };
            let want = (e.coeff.base_g[i] * weight / total) as f32;
            assert!(
                (e.g[i] - want).abs() <= 1e-6 * want.abs(),
                "mode {i} (merged {m}): g {} vs {want}",
                e.g[i]
            );
        }
        assert!(merged > 0, "fixture: separate 4 merges C4's upper partials");
    }

    /// The strings' and the coupled board's energy `Σ u² + p²`.
    fn energy(e: &PhysicalEngine) -> f64 {
        let strings: f64 =
            e.u.iter()
                .zip(&e.p)
                .map(|(&u, &p)| f64::from(u).powi(2) + f64::from(p).powi(2))
                .sum();
        let board: f64 = e
            .coupled_u
            .iter()
            .zip(&e.coupled_p)
            .map(|(u, p)| u * u + p * p)
            .sum();
        strings + board
    }

    /// Review (physical cull bound): culling at Low (−60 dB) only removes decayed state: after
    /// the hammer has left and the key is released, the strings' and coupled board's energy
    /// never grows from one activity check to the next, phantom keys (slope weights)
    /// included. The cull weights stay within 0..=1, so the prune floor keeps its meaning.
    #[test]
    fn culling_at_low_keeps_the_released_strings_passive() {
        // Low, with the phantom resonators kept up to C4 so A0 carries slope weights
        let settings = Settings {
            quality: crate::dsp::QualitySettings {
                level: crate::dsp::QualityLevel::Custom,
                custom: crate::dsp::QualityProfile {
                    phantom_max_key: crate::dsp::PhantomKeyCap::C4,
                    ..crate::dsp::QualityProfile::LOW
                },
            },
            ..Settings::default()
        };
        for key in [0usize, 15, 39] {
            let mut e = physical_engine();
            e.prepare(48_000.0, &settings, None, None, None);
            for i in e.coeff.spans[key].clone() {
                let w = e.coeff.cull_weight[i];
                assert!(
                    (0.0..=1.0).contains(&w),
                    "key {key}, mode {i}: cull weight {w}"
                );
            }
            if key == 0 {
                assert!(
                    e.coeff.spans[key]
                        .clone()
                        .any(|i| e.coeff.slope_weight[i] != 0.0),
                    "fixture: key {key} has slope weights"
                );
            }
            e.cull_db = -60.0;
            e.note_on(key, 120.0, 0.0, 0.0);
            run(&mut e, 0.05, 0.0, false);
            assert!(!e.keys[key].hammer.in_contact, "key {key}: fixture");
            e.note_off(key, 0.0);
            let start_len = e.active_len[key];
            let mut last = energy(&e);
            for step in 0..400 {
                run(&mut e, 512.0 / 48_000.0, 0.0, false);
                let now = energy(&e);
                assert!(
                    now <= last * (1.0 + 1e-5),
                    "key {key}, check {step}: energy grew {last:e} -> {now:e}"
                );
                last = now;
            }
            assert!(
                e.active_len[key] < start_len || !e.keys[key].live,
                "key {key}: nothing was culled at -60 dB"
            );
        }
    }

    /// Review regression (Opus #4): a sequence of tiny half-pedal moves (`<= 1e-7`) must not
    /// let `last_w` drift away from the actual blended coefficients.
    #[test]
    fn tiny_half_pedal_steps_do_not_leave_blend_stale() {
        let mut e = physical_engine();
        let k = 39;
        e.keys[k].live = true;
        // Start blend at w = 0.25.
        e.prepare_chunk(0.25, false);
        let start_gs = e.gs_blend[k];
        // Creep w from 0.25 to 0.75 in steps of 5e-8 (10_000 steps would move 5e-4, enough to check).
        let mut w = 0.25f32;
        for _ in 0..2000 {
            w += 5e-8;
            e.prepare_chunk(w, false);
        }
        let drifted_gs = e.gs_blend[k];
        let mut fresh = physical_engine();
        fresh.keys[k].live = true;
        fresh.prepare_chunk(w, false);
        let want_gs = fresh.gs_blend[k];
        assert!(
            (want_gs - start_gs).abs() > 1e-12,
            "gs_blend should move across w"
        );
        assert!(
            (drifted_gs - want_gs).abs() < 1e-9 * want_gs.abs().max(1.0),
            "blend stayed stale: got {drifted_gs}, start {start_gs}, want {want_gs}"
        );
    }
}
