//! [`MeasuredEngine`]: the piano of a `measured-modal` model (format v6): 88 keys of measured
//! modes, a resistive bridge between the open ones, and the noises. The other
//! [`PianoCore`] is the physical engine.

use std::io;
use std::ops::Range;
use std::sync::Arc;

use crate::model_file::{FIRST_MIDI, KEYS};

use super::attack::AttackBank;
use super::coeffs::{CoeffSet, Settings};
use super::contact;
use super::core::{Controls, PianoCore, Requested, Soft};
use super::edits::{NoteEdits, StringEdits};
use super::engine::{ACTIVITY_THRESHOLD, PianoKeyState, rescale_samples};
#[cfg(test)]
use super::exchange::DropProbe;
use super::exchange::{AudioExchange, Registration, SettingsRequests, Worker};
use super::key::KeyState;
use super::measured_tasks::{MeasuredTasks, Unit};
use super::model::PianoModel;
use super::parallel::Executor;
use super::quality::QualityProfile;
use super::resample::QuarterRateUpsampler;
use super::resonator::{self, Decay, MAX_BLOCK, ModeState, PAD, Span};
use super::sympathetic::{self, Bridge};
use super::tuning::KeyTargets;
use super::variation::StrikeDraw;

const REFERENCE_ACTIVITY_THRESHOLD: f32 = 1e-9;

#[derive(Debug)]
pub(super) struct MeasuredEngine {
    measured_tasks: MeasuredTasks,
    pub(super) model: Arc<PianoModel>,
    pub(super) set: Arc<CoeffSet>,
    pub(super) state: ModeState,
    pub(super) exchange: Option<AudioExchange<CoeffSet>>,
    pub(super) worker: Option<Worker<CoeffSet>>,
    pub(super) keys: [KeyState; KEYS],
    /// Uncoupled, non-contact spans. A struck key can contribute both its prefix and rest span.
    spans: [Span; 2 * KEYS],
    coupled_runs: [Range<usize>; KEYS],
    coupled_contacts: [usize; KEYS],
    shares: [[f32; MAX_BLOCK]; KEYS],
    arch: pulp::Arch,
    /// The ¼-rate sympathetic prefix back to the engine rate (review M7).
    symp_up: QuarterRateUpsampler,
    /// Shared filterbank for the modeled attack and mechanical noises.
    pub(super) noise_bank: Option<Box<AttackBank>>,
}

impl Clone for MeasuredEngine {
    /// Copies playback state and coefficients, without the worker.
    fn clone(&self) -> Self {
        let mut state = self.state.clone();
        self.measured_tasks.copy_rest_to(&mut state);
        Self {
            measured_tasks: MeasuredTasks::new(self.model.keys.iter().map(|k| k.modes.len())),
            model: Arc::clone(&self.model),
            set: Arc::new((*self.set).clone()),
            state,
            exchange: None,
            worker: None,
            keys: self.keys,
            spans: self.spans,
            coupled_runs: self.coupled_runs.clone(),
            coupled_contacts: self.coupled_contacts,
            shares: self.shares,
            arch: self.arch,
            symp_up: self.symp_up.clone(),
            noise_bank: self.noise_bank.clone(),
        }
    }
}

/// A strike's amplitude, at most 300 dB. A model file may ask for as much as an `f32` holds, and
/// variation, voicing and further strikes come on top; below this limit sums and squares fit too.
fn amplitude(db: f64) -> f32 {
    10f64.powf(db.min(300.0) / 20.0) as f32
}

#[test]
fn the_variation_of_a_strike_never_overflows() {
    let loudest = 20.0 * f64::from(f32::MAX).log10();
    let twice = 2.0 * amplitude(loudest + 6.0);
    assert!((twice * twice).is_finite());
    assert_eq!(amplitude(-20.0), 0.1);
}

impl MeasuredEngine {
    /// Needs [`PianoCore::prepare`] before it sounds.
    pub(super) fn new(model: PianoModel) -> Self {
        Self {
            measured_tasks: MeasuredTasks::new(model.keys.iter().map(|k| k.modes.len())),
            model: Arc::new(model),
            set: Arc::default(),
            state: ModeState::default(),
            exchange: None,
            worker: None,
            keys: [KeyState::default(); KEYS],
            spans: [Span::default(); 2 * KEYS],
            coupled_runs: std::array::from_fn(|_| 0..0),
            coupled_contacts: [0; KEYS],
            shares: [[0.0; MAX_BLOCK]; KEYS],
            arch: pulp::Arch::new(),
            symp_up: Default::default(),
            noise_bank: None,
        }
    }

    pub(super) fn note_on(&mut self, k: usize, midi_velocity: f64, draw: StrikeDraw) {
        self.measured_tasks.collect_rest(&mut self.state);
        let (j, w, below) = self.model.velocity_weights(midi_velocity);
        let set = &self.set;
        for b in set.key_modes(k) {
            if set.muted[b] {
                continue;
            }
            let e = set.excite(j, w, below, b) + draw.partial_db(set.partial[b]);
            // the strike goes to the pending state; a re-strike adds to what is still pending
            // (it follows the new contact) and the mode keeps what it holds
            self.state.ur[b] += amplitude(e);
        }
        // T-047: the instrument's and the note's factor on the contact time
        let factor = set.contact.get(k).copied().unwrap_or(1.0);
        let len = self.model.contact_s(k, midi_velocity) * factor * set.engine_rate;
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

    fn render_modes(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        controls: Controls,
        executor: &mut Executor,
    ) {
        let mut none: Option<fn()> = None;
        self.render_modes_with(left, right, controls, executor, 0, &mut none);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_modes_with<F: FnOnce()>(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        controls: Controls,
        executor: &mut Executor,
        caller_load: usize,
        own: &mut Option<F>,
    ) {
        if self.set.symp_rate_div == 1 {
            self.render_mode_group(
                left,
                right,
                true,
                true,
                controls,
                executor,
                caller_load,
                own,
            );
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
                controls,
                executor,
                0,
                &mut none,
            );
        }
        self.render_mode_group(
            left,
            right,
            false,
            true,
            controls,
            executor,
            caller_load,
            own,
        );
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
        controls: Controls,
        executor: &mut Executor,
        caller_load: usize,
        own: &mut Option<F>,
    ) {
        if !self.keys.iter().any(|ks| ks.active || ks.symp_active) {
            return;
        }
        let n = left.len();
        let rest = controls.rest();
        let weights: [f32; KEYS] =
            std::array::from_fn(|k| self.keys[k].damping(self.model.keys[k].has_damper, rest));
        let has_coupled_source = self.keys.iter().enumerate().any(|(k, ks)| {
            (ks.active || ks.symp_active) && weights[k] < 1.0 && !self.set.symp_ranges[k].is_empty()
        });
        let bridge_on = prefix_on
            && controls.sympathetic > 0.0
            && has_coupled_source
            && weights
                .iter()
                .zip(&self.set.symp_ranges)
                .filter(|&(&w, range)| w < 1.0 && !range.is_empty())
                .nth(1)
                .is_some();
        let div = if rest_on { 1 } else { 4 };
        let h = (1. / self.set.engine_rate) as f32 * div as f32;
        let strength = controls.sympathetic.sqrt();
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
                controls.min_work,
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
}

impl PianoCore for MeasuredEngine {
    fn prepare(
        &mut self,
        rate: f64,
        settings: &Settings,
        targets: Option<&KeyTargets>,
        edits: Option<&NoteEdits>,
        _string_edits: Option<&StringEdits>,
    ) {
        self.measured_tasks.collect_rest(&mut self.state);
        self.set = Arc::new(CoeffSet::build(&self.model, rate, settings, targets, edits));
        let modes: usize = self.model.keys.iter().map(|key| key.modes.len()).sum();
        self.state =
            ModeState::with_sympathetic_prefix(modes + (KEYS + 1) * PAD, modes.div_ceil(PAD) * PAD);
        self.noise_bank = Arc::get_mut(&mut self.set)
            .unwrap()
            .replacement_noise
            .take();
    }

    fn start_worker(
        &mut self,
        rate: f64,
        requests: Arc<SettingsRequests>,
        registration: Registration,
        built: Requested,
    ) -> io::Result<()> {
        let model = Arc::clone(&self.model);
        let (worker, exchange) = Worker::start(
            requests,
            registration,
            built.settings,
            built.targets,
            built.edits,
            built.string_edits,
            false,
            move |req| {
                let mut next =
                    CoeffSet::build(&model, rate, req.settings, req.targets, Some(req.edits));
                next.offline = req.offline;
                #[cfg(test)]
                {
                    next.drop_probe = Some(DropProbe::build(req.stats));
                }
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
            worker.stop(exchange, std::mem::take(&mut self.set));
        }
    }

    fn pending(&mut self) -> Option<(bool, bool)> {
        let next = self.exchange.as_mut()?.pending()?;
        Some((next.layout_hash != self.set.layout_hash, next.offline))
    }

    fn install(&mut self, layout: bool) -> bool {
        self.measured_tasks.collect_rest(&mut self.state);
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

    fn clear_for_layout_swap(&mut self, scale: f64) {
        self.symp_up = Default::default();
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

    fn engine_rate(&self) -> f64 {
        self.set.engine_rate
    }
    fn rate_factor(&self) -> usize {
        self.set.rate_factor
    }
    fn quality(&self) -> QualityProfile {
        self.set.quality
    }
    fn real_modes(&self) -> usize {
        self.set.real_mode_count
    }
    fn modes(&self) -> usize {
        self.set.bank.len()
    }

    fn active_resonators(&self) -> usize {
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

    fn active_keys(&self) -> usize {
        self.keys.iter().filter(|k| k.struck).count()
    }

    fn key_states(&self, rest: f32) -> [PianoKeyState; KEYS] {
        std::array::from_fn(|k| {
            let key = &self.keys[k];
            PianoKeyState {
                held: key.held,
                sounding: key.struck,
                undamped: key.damping(self.model.keys[k].has_damper, rest) == 0.0,
            }
        })
    }

    fn has_damper(&self, k: usize) -> bool {
        self.model.keys[k].has_damper
    }
    fn caught(&self, k: usize) -> bool {
        self.keys[k].caught
    }

    fn is_active(&self, release_noise: f64, pedal_noise: f64) -> bool {
        self.keys.iter().any(|k| k.active || k.symp_active)
            || self
                .noise_bank
                .as_ref()
                .is_some_and(|a| a.is_active(release_noise, pedal_noise))
    }

    fn silence(&mut self) {
        self.measured_tasks.collect_rest(&mut self.state);
        self.symp_up = Default::default();
        self.state.zr.fill(0.0);
        self.state.zi.fill(0.0);
        self.state.ur.fill(0.0);
        self.state.ui.fill(0.0);
        self.keys = [KeyState::default(); KEYS];
        if let Some(a) = &mut self.noise_bank {
            a.silence();
        }
    }

    fn strike(&mut self, k: usize, velocity: f32, soft: Soft, draw: StrikeDraw) {
        let velocity = draw.velocity(f64::from(velocity) * 127.0);
        let velocity = self.soft_velocity(k, velocity, soft.drop_db);
        self.note_on(k, velocity, draw);
    }

    /// The velocity whose strike level is `drop_db` below that of `vel`, from the set's level
    /// table; `vel` itself while the pedal is up.
    fn soft_velocity(&self, k: usize, vel: f64, drop_db: f64) -> f64 {
        if drop_db.is_nan() || drop_db <= 0.0 {
            return vel;
        }
        self.set.softer(k, vel, drop_db)
    }

    fn note_off(&mut self, k: usize, release_noise: f64) {
        let ks = &mut self.keys[k];
        if !ks.held {
            return;
        }
        ks.held = false;
        if release_noise > 0.0
            && let (Some(noises), Some(bank)) = (&self.model.noises, &mut self.noise_bank)
        {
            bank.start_release(
                noises,
                k,
                ks.strike_vel,
                ks.hold_samples as f64 / self.set.engine_rate,
                f64::from(self.set.level.get(k).copied().unwrap_or(0.0)),
            );
        }
    }

    fn choke(&mut self, k: usize) {
        self.measured_tasks.collect_rest(&mut self.state);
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

    fn catch_keys(&mut self, catch: bool) {
        for ks in &mut self.keys {
            ks.caught = catch && ks.held;
        }
    }

    fn pedal_noises(&mut self) -> Option<&mut AttackBank> {
        self.model
            .noises
            .as_ref()
            .and(self.noise_bank.as_deref_mut())
    }

    fn pedal_breath(&mut self, scale: f32) {
        let Some(noises) = &self.model.noises else {
            return;
        };
        let len = noises.pedal_breath_rise_s * self.set.engine_rate;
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

    fn render(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        controls: Controls,
        executor: &mut Executor,
    ) {
        let (release, pedal) = (controls.release_noise, controls.pedal_noise);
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
                self.render_modes_with(left, right, controls, executor, noise_work, &mut run_noise);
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
            self.render_modes(left, right, controls, executor);
            if let Some(a) = &mut self.noise_bank {
                a.process(left, right, release, pedal);
            }
        }
        let samples = left.len() as u64;
        for ks in &mut self.keys {
            if ks.held {
                ks.hold_samples = ks.hold_samples.saturating_add(samples);
            }
        }
    }

    /// Marks keys whose output bound fell below [`ACTIVITY_THRESHOLD`] inactive and zeroes them.
    ///
    /// While the bridge is active across ≥ 2 coupled keys and at least one coupled key still
    /// carries energy above [`ACTIVITY_THRESHOLD`], individual coupled prefixes are kept intact so
    /// quiet strikes build resonance cleanly and independently of block-size pruning boundaries.
    fn check_activity(&mut self, controls: Controls) {
        let activity_threshold = if self.set.quality.is_reference() {
            REFERENCE_ACTIVITY_THRESHOLD
        } else {
            ACTIVITY_THRESHOLD
        };
        let rest = controls.rest();
        let weights: [f32; KEYS] =
            std::array::from_fn(|k| self.keys[k].damping(self.model.keys[k].has_damper, rest));
        let bridge_possible = controls.sympathetic > 0.0
            && weights
                .iter()
                .zip(&self.set.symp_ranges)
                .filter(|&(&w, range)| w < 1.0 && !range.is_empty())
                .nth(1)
                .is_some();

        let ratio = 10f32.powf((self.set.quality.cull_db + controls.cull_boost_db).min(-40.) / 20.);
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
}
