//! Spec-driven tests of T-024 (multithreading across keys) in the piano engine, on both cores:
//! the measured-modal model (`salamander-c5/2026-12-18`) and the physical model
//! (`salamander-c5-physical/2026-12-10`).
//!
//! Written from the specification and the public API contract only, before the implementation
//! exists: this file has not been compiled or executed. The API under test:
//!
//! - `instruments_piano::dsp::{MAX_THREADS, DEFAULT_MIN_WORK_PER_TASK, ExternalPoolHandle,
//!   RealTimePool}`;
//! - `PianoEngine::{set_threads, threads, set_parallel_min_work, render_segment_with_external}`.
//!
//! The contract: a multithreaded render matches the single-threaded one within `1e-5` (max abs
//! error), a fixed thread count is deterministic (bit-identical across runs), and the order in
//! which an external host runs the tasks does not change the output (bit-identical). Tasks a
//! host skips or refuses are completed inline before `render_segment_with_external` returns.
//!
//! Choices of this file: the passages, the windows of the passivity check (with a 5 % slack per
//! window for beating), and the click factor of the swap tests (as in `quality_spec.rs`).
//!
//! No global allocator here: the "parallel host" spawns scoped threads inside `dispatch`, which
//! allocates. Allocation-freedom is checked in `parallel_no_alloc.rs`.

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::thread::sleep;
use std::time::{Duration, Instant};

use instruments_dsp::Event;
use instruments_piano::PianoEngine;
use instruments_piano::dsp::{
    DEFAULT_MIN_WORK_PER_TASK, ExternalPoolHandle, MAX_THREADS, PhysicalModelData, PianoModel,
    QualityLevel, QualityProfile, QualitySettings, RealTimePool, Settings, SettingsRequests,
};
use instruments_piano::model_file::PianoModelV8;

const RATE: f64 = 48_000.0;
const TOL: f32 = 1e-5;

type Stereo = [Vec<f32>; 2];

// ---------------------------------------------------------------------------------------------
// Models and engines
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Core {
    Measured,
    Physical,
}

fn repo_dir(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn measured_model() -> &'static PianoModelV8 {
    static M: OnceLock<PianoModelV8> = OnceLock::new();
    M.get_or_init(|| {
        PianoModelV8::load(&repo_dir("models/piano/salamander-c5/2026-12-18"))
            .expect("committed measured model loads")
    })
}

fn physical_model() -> &'static PianoModelV8 {
    static M: OnceLock<PianoModelV8> = OnceLock::new();
    M.get_or_init(|| {
        PianoModelV8::load(&repo_dir("models/piano/salamander-c5-physical/2026-12-10"))
            .expect("committed physical model loads")
    })
}

/// The core with (`full`) or without the attack knock and mechanical noises.
fn unprepared(core: Core, full: bool) -> PianoEngine {
    match core {
        Core::Measured => {
            let mut m = PianoModel::new(measured_model()).expect("measured layout");
            if !full {
                m.attack = None;
                m.noises = None;
            }
            PianoEngine::from_model(m)
        }
        Core::Physical => {
            let mut m = PhysicalModelData::new(physical_model()).expect("physical layout");
            if !full {
                m.attack = None;
                m.noises = None;
            }
            PianoEngine::from_physical(m)
        }
    }
}

fn with_level(level: QualityLevel) -> Settings {
    Settings {
        quality: QualitySettings {
            level,
            custom: QualityProfile::ULTRA,
        },
        ..Settings::default()
    }
}

/// An engine prepared (without a settings worker) at `level`, running on `threads` threads.
/// It gets a reported load of zero: below Ultra the adaptive quality otherwise culls by the
/// measured wall-clock load, so two engines could differ from run to run.
fn engine_at(core: Core, full: bool, level: QualityLevel, threads: usize) -> PianoEngine {
    let mut e = unprepared(core, full);
    e.prepare_with_settings(RATE, with_level(level));
    e.set_threads(threads).expect("set_threads");
    assert_eq!(e.threads(), threads.clamp(1, MAX_THREADS));
    e.observe_block_load(0.0, 0.001);
    e
}

fn engine(core: Core, threads: usize) -> PianoEngine {
    engine_at(core, false, QualityLevel::Ultra, threads)
}

// ---------------------------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------------------------

fn note_on(key: u8, midi_velocity: f32) -> Event {
    Event::NoteOn {
        key,
        velocity: midi_velocity / 127.0,
    }
}

fn note_off(key: u8) -> Event {
    Event::NoteOff { key }
}

fn samples(seconds: f64) -> usize {
    (RATE * seconds).round() as usize
}

/// 40 keys from C2 (36) upwards, sustain down, struck within the first 256 samples (the hammer
/// contacts of many keys overlap in blocks 0..4 at block 64), velocities varied; three keys are
/// released while the pedal still holds them.
fn dense_passage() -> Vec<(usize, Event)> {
    let mut ev = vec![(0, Event::Sustain(1.0))];
    for (i, key) in (36u8..76).enumerate() {
        ev.push(((i * 37) % 256, note_on(key, 50.0 + (i * 13 % 70) as f32)));
    }
    for key in [40, 52, 64] {
        ev.push((samples(0.12), note_off(key)));
    }
    ev.sort_by_key(|(at, _)| *at);
    ev
}

/// A 10-note chord under half pedal, sostenuto and una corda, with releases (release noises),
/// pedal moves (pedal noises) and a strike under the soft pedal.
fn pedal_chord() -> Vec<(usize, Event)> {
    let mut ev = vec![(0, Event::Soft(0.8)), (0, Event::Sustain(0.45))];
    for (i, key) in [36u8, 43, 48, 52, 55, 60, 64, 67, 72, 79]
        .into_iter()
        .enumerate()
    {
        ev.push((3 + 11 * i, note_on(key, 95.0)));
    }
    ev.extend([
        (samples(0.03), Event::Sostenuto(true)),
        (samples(0.05), note_off(36)),
        (samples(0.05), note_off(60)),
        (samples(0.07), Event::Sustain(0.0)),
        (samples(0.08), note_on(84, 70.0)),
        (samples(0.10), Event::Sustain(1.0)),
        (samples(0.12), Event::Sostenuto(false)),
        (samples(0.14), note_off(43)),
        (samples(0.15), Event::Sustain(0.2)),
    ]);
    ev.sort_by_key(|(at, _)| *at);
    ev
}

// ---------------------------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------------------------

/// Renders `len` samples in blocks of `block`, events exactly at their samples (the plugin's
/// way: `begin_block` once per block, one `render_segment` per segment).
fn render_with(e: &mut PianoEngine, block: usize, len: usize, events: &[(usize, Event)]) -> Stereo {
    render_by(e, block, len, events, |e, l, r| e.render_segment(l, r))
}

fn render(e: &mut PianoEngine, len: usize, events: &[(usize, Event)]) -> Stereo {
    render_with(e, 64, len, events)
}

fn render_by(
    e: &mut PianoEngine,
    block: usize,
    len: usize,
    events: &[(usize, Event)],
    mut segment: impl FnMut(&mut PianoEngine, &mut [f32], &mut [f32]),
) -> Stereo {
    let (mut left, mut right) = (vec![0.0; len], vec![0.0; len]);
    let mut next = 0;
    let mut pos = 0;
    while pos < len {
        let end = (pos + block).min(len);
        let mut start = pos;
        e.begin_block();
        while next < events.len() && events[next].0 < end {
            let at = events[next].0.max(start);
            segment(e, &mut left[start..at], &mut right[start..at]);
            e.event(events[next].1);
            start = at;
            next += 1;
        }
        segment(e, &mut left[start..end], &mut right[start..end]);
        pos = end;
    }
    [left, right]
}

/// How a test host runs the tasks `render_segment_with_external` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Host {
    /// One scoped thread per task.
    Parallel,
    /// `0..n` on the calling thread.
    Sequential,
    /// `(0..n).rev()` on the calling thread.
    Reverse,
    /// Even indices only, then claims success (a buggy host).
    EvenOnly,
    /// Refuses without running anything.
    Deny,
    /// Runs task 0, then refuses.
    ZeroThenDeny,
    /// Runs task 0 twice, all tasks, then out-of-range and repeated indices.
    Duplicates,
}

/// What the hosts saw: the number of `dispatch` calls and the largest task count asked for.
#[derive(Default)]
struct Seen {
    calls: Cell<usize>,
    max_tasks: Cell<usize>,
}

fn dispatch(host: Host, handle: &ExternalPoolHandle, n: usize, seen: &Seen) -> bool {
    seen.calls.set(seen.calls.get() + 1);
    seen.max_tasks.set(seen.max_tasks.get().max(n));
    assert!(
        (2..=handle.max_tasks()).contains(&n),
        "task count {n} outside 2..={}",
        handle.max_tasks()
    );
    match host {
        Host::Parallel => {
            std::thread::scope(|s| {
                for i in 0..n {
                    s.spawn(move || handle.exec(i));
                }
            });
            true
        }
        Host::Sequential => {
            (0..n).for_each(|i| handle.exec(i));
            true
        }
        Host::Reverse => {
            (0..n).rev().for_each(|i| handle.exec(i));
            true
        }
        Host::EvenOnly => {
            (0..n).step_by(2).for_each(|i| handle.exec(i));
            true
        }
        Host::Deny => false,
        Host::ZeroThenDeny => {
            handle.exec(0);
            false
        }
        Host::Duplicates => {
            handle.exec(0);
            handle.exec(0);
            (0..n).for_each(|i| handle.exec(i));
            handle.exec(n);
            handle.exec(usize::MAX);
            handle.exec(0);
            handle.exec(n - 1);
            true
        }
    }
}

fn render_external(
    e: &mut PianoEngine,
    block: usize,
    len: usize,
    events: &[(usize, Event)],
    handle: &ExternalPoolHandle,
    host: Host,
    seen: &Seen,
) -> Stereo {
    render_by(e, block, len, events, |e, l, r| {
        e.render_segment_with_external(l, r, handle, |n| dispatch(host, handle, n, seen))
    })
}

// ---------------------------------------------------------------------------------------------
// Measurements
// ---------------------------------------------------------------------------------------------

fn max_err(a: &Stereo, b: &Stereo) -> f32 {
    assert_eq!(a[0].len(), b[0].len());
    a.iter()
        .zip(b)
        .flat_map(|(x, y)| x.iter().zip(y).map(|(p, q)| (p - q).abs()))
        .fold(0.0, f32::max)
}

fn peak(x: &Stereo) -> f32 {
    x.iter().flatten().fold(0.0, |m, v| m.max(v.abs()))
}

fn assert_finite(x: &Stereo, what: &str) {
    assert!(
        x.iter().flatten().all(|v| v.is_finite()),
        "{what}: non-finite output"
    );
}

fn assert_close(got: &Stereo, want: &Stereo, what: &str) {
    assert_finite(got, what);
    assert!(peak(want) > 1e-4, "{what}: the reference is silent");
    let err = max_err(got, want);
    assert!(err <= TOL, "{what}: max abs error {err:e} > {TOL:e}");
}

fn assert_bits(got: &Stereo, want: &Stereo, what: &str) {
    for c in 0..2 {
        let same = got[c]
            .iter()
            .zip(&want[c])
            .all(|(a, b)| a.to_bits() == b.to_bits());
        assert!(
            same && got[c].len() == want[c].len(),
            "{what}: channel {c} not bit-identical (max abs error {:e})",
            max_err(got, want)
        );
    }
}

fn max_step(x: &Stereo) -> f32 {
    x.iter()
        .flat_map(|ch| ch.windows(2).map(|w| (w[1] - w[0]).abs()))
        .fold(0.0, f32::max)
}

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

fn append(into: &mut Stereo, more: &Stereo) {
    for c in 0..2 {
        into[c].extend_from_slice(&more[c]);
    }
}

// ---------------------------------------------------------------------------------------------
// 1. Constants, construction and clamping
// ---------------------------------------------------------------------------------------------

#[test]
fn constants_are_as_specified() {
    assert_eq!(MAX_THREADS, 8);
    assert_eq!(DEFAULT_MIN_WORK_PER_TASK, 384);
}

#[test]
fn handles_and_pools_clamp_and_are_send_sync() {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<ExternalPoolHandle>();
    send_sync::<RealTimePool>();

    assert_eq!(ExternalPoolHandle::new(0).max_tasks(), 1);
    assert_eq!(ExternalPoolHandle::new(1).max_tasks(), 1);
    assert_eq!(ExternalPoolHandle::new(4).max_tasks(), 4);
    assert_eq!(
        ExternalPoolHandle::new(MAX_THREADS).max_tasks(),
        MAX_THREADS
    );
    assert_eq!(ExternalPoolHandle::new(usize::MAX).max_tasks(), MAX_THREADS);

    for (asked, want) in [(0, 1), (1, 1), (2, 2), (4, 4), (8, 8), (99, MAX_THREADS)] {
        let pool = RealTimePool::new(asked).expect("pool");
        assert_eq!(pool.threads(), want, "RealTimePool::new({asked})");
        drop(pool); // joins its workers without hanging
    }
}

#[test]
fn engine_defaults_to_one_thread_and_clamps() {
    let mut e = unprepared(Core::Measured, false);
    e.prepare_with_settings(RATE, Settings::default());
    assert_eq!(e.threads(), 1);
    for (asked, want) in [
        (0, 1),
        (1, 1),
        (3, 3),
        (MAX_THREADS, MAX_THREADS),
        (99, MAX_THREADS),
    ] {
        e.set_threads(asked).expect("set_threads");
        assert_eq!(e.threads(), want, "set_threads({asked})");
    }
}

#[test]
fn idle_exec_calls_are_ignored() {
    let handle = ExternalPoolHandle::new(4);
    for i in [0, 1, 3, 4, 99, usize::MAX] {
        handle.exec(i); // nothing is pending: no panic, no effect
    }
    // the handle still serves a render afterwards
    let passage = dense_passage();
    let len = samples(0.1);
    let want = render(&mut engine(Core::Measured, 1), len, &passage);
    let mut e = engine(Core::Measured, 1);
    e.set_parallel_min_work(1);
    let seen = Seen::default();
    let got = render_external(&mut e, 64, len, &passage, &handle, Host::Sequential, &seen);
    assert!(seen.calls.get() > 0);
    assert_close(&got, &want, "after idle exec calls");
    for i in [0, 1, 4, usize::MAX] {
        handle.exec(i);
    }
}

// ---------------------------------------------------------------------------------------------
// 2. Measured-modal, RealTimePool: equivalence to one thread
// ---------------------------------------------------------------------------------------------

#[expect(clippy::too_many_arguments, reason = "shared spec fixture parameters")]
fn compare_threads(
    core: Core,
    full: bool,
    level: QualityLevel,
    setup: impl Fn(&mut PianoEngine),
    events: &[(usize, Event)],
    len: usize,
    threads: &[usize],
    what: &str,
) {
    let mut one = engine_at(core, full, level, 1);
    setup(&mut one);
    let want = render(&mut one, len, events);
    for &t in threads {
        for forced in [false, true] {
            let mut e = engine_at(core, full, level, t);
            setup(&mut e);
            if forced {
                e.set_parallel_min_work(1);
            }
            let got = render(&mut e, len, events);
            assert_close(
                &got,
                &want,
                &format!("{what}: {t} threads, forced {forced}"),
            );
        }
    }
}

/// [`compare_threads`] on the dense passage at each level, without and with a reported
/// overload, which makes the adaptive quality cull more.
fn compare_threads_at_levels(core: Core, levels: &[QualityLevel], len: usize) {
    for &level in levels {
        for load in [0.0, 1.0] {
            compare_threads(
                core,
                false,
                level,
                |e| {
                    for _ in 0..10 {
                        e.observe_block_load(load, 0.001);
                    }
                    let overloaded = load > 0.0 && level != QualityLevel::Ultra;
                    assert_eq!(e.adaptive_boost_db(), if overloaded { 30.0 } else { 0.0 });
                },
                &dense_passage(),
                len,
                &[4],
                &format!("{core:?} {level:?}, load {load}"),
            );
        }
    }
}

#[test]
fn measured_dense_pedalled_passage_matches_one_thread() {
    compare_threads(
        Core::Measured,
        false,
        QualityLevel::Ultra,
        |_| {},
        &dense_passage(),
        samples(0.3),
        &[2, 4, 8],
        "measured 40-key passage",
    );
}

#[test]
fn measured_pedal_chord_with_noises_matches_one_thread() {
    compare_threads(
        Core::Measured,
        true,
        QualityLevel::Ultra,
        |e| {
            e.set_release_noise_amount(1.0);
            e.set_pedal_noise_amount(1.0);
        },
        &pedal_chord(),
        samples(0.25),
        &[2, 4, 8],
        "measured pedal chord",
    );
}

#[test]
fn measured_sympathetic_on_and_off_match_one_thread() {
    // Ultra: full-rate sympathetic resonance; Medium: quarter-rate; and resonance off.
    for (level, amount) in [
        (QualityLevel::Ultra, 1.0),
        (QualityLevel::Medium, 1.0),
        (QualityLevel::Ultra, 0.0),
    ] {
        compare_threads(
            Core::Measured,
            false,
            level,
            |e| e.set_sympathetic_amount(amount),
            &dense_passage(),
            samples(0.2),
            &[2, 4],
            &format!("measured {level:?} sympathetic {amount}"),
        );
    }
}

#[test]
fn measured_every_quality_level_matches_one_thread() {
    let levels = [
        QualityLevel::Ultra,
        QualityLevel::High,
        QualityLevel::Medium,
        QualityLevel::Low,
    ];
    compare_threads_at_levels(Core::Measured, &levels, samples(0.15));
}

#[test]
fn measured_arbitrary_block_sizes_match_one_thread_at_block_64() {
    let passage = dense_passage();
    let len = samples(0.1);
    let want = render_with(&mut engine(Core::Measured, 1), 64, len, &passage);
    for block in [1, 7, 13, 64, 513] {
        let same_block = render_with(&mut engine(Core::Measured, 1), block, len, &passage);
        for t in [2, 4] {
            let mut e = engine(Core::Measured, t);
            e.set_parallel_min_work(1);
            let got = render_with(&mut e, block, len, &passage);
            // the threads' property at this block size ...
            assert_close(
                &got,
                &same_block,
                &format!("block {block}, {t} threads vs 1 thread"),
            );
            // ... and the whole stream against the 1-thread stream at block 64
            assert_close(
                &got,
                &want,
                &format!("block {block}, {t} threads vs block 64"),
            );
        }
    }
}

#[test]
fn silent_engine_renders_exact_zeros_on_four_threads() {
    for core in [Core::Measured, Core::Physical] {
        for forced in [false, true] {
            let mut e = engine(core, 4);
            if forced {
                e.set_parallel_min_work(1);
            }
            let got = render(&mut e, samples(0.05), &[]);
            assert!(
                got.iter().flatten().all(|v| *v == 0.0),
                "{core:?}: a silent engine must output exact zeros (forced {forced})"
            );
        }
    }
}

#[test]
fn single_key_matches_one_thread_below_threshold_and_forced() {
    let events = [(0, note_on(60, 100.0)), (samples(0.08), note_off(60))];
    compare_threads(
        Core::Measured,
        false,
        QualityLevel::Ultra,
        |_| {},
        &events,
        samples(0.12),
        &[2, 4, 8],
        "measured single key",
    );
}

// ---------------------------------------------------------------------------------------------
// 3. Measured-modal, ExternalPoolHandle
// ---------------------------------------------------------------------------------------------

fn external(
    core: Core,
    host: Host,
    max_tasks: usize,
    forced: bool,
    events: &[(usize, Event)],
    len: usize,
) -> (Stereo, Seen) {
    let handle = ExternalPoolHandle::new(max_tasks);
    let mut e = engine(core, 1);
    if forced {
        e.set_parallel_min_work(1);
    }
    let seen = Seen::default();
    let out = render_external(&mut e, 64, len, events, &handle, host, &seen);
    (out, seen)
}

#[test]
fn external_parallel_host_matches_one_thread_and_is_asked_to_parallelise() {
    let passage = dense_passage();
    let len = samples(0.2);
    let want = render(&mut engine(Core::Measured, 1), len, &passage);
    for forced in [false, true] {
        let (got, seen) = external(Core::Measured, Host::Parallel, 4, forced, &passage, len);
        assert_close(&got, &want, &format!("external parallel, forced {forced}"));
        assert!(
            seen.calls.get() > 0 && seen.max_tasks.get() >= 2,
            "a 40-key passage must be dispatched (calls {}, max tasks {}, forced {forced})",
            seen.calls.get(),
            seen.max_tasks.get()
        );
    }
}

#[test]
fn external_task_order_does_not_change_the_output() {
    let passage = dense_passage();
    let len = samples(0.2);
    let (parallel, _) = external(Core::Measured, Host::Parallel, 4, true, &passage, len);
    for host in [Host::Sequential, Host::Reverse, Host::Duplicates] {
        let (got, seen) = external(Core::Measured, host, 4, true, &passage, len);
        assert!(seen.calls.get() > 0, "{host:?} was never asked");
        assert_bits(&got, &parallel, &format!("{host:?} vs Parallel"));
    }
}

#[test]
fn external_skipped_or_denied_tasks_are_completed_inline() {
    let passage = dense_passage();
    let len = samples(0.2);
    let want = render(&mut engine(Core::Measured, 1), len, &passage);
    for host in [Host::EvenOnly, Host::Deny, Host::ZeroThenDeny] {
        let (got, seen) = external(Core::Measured, host, 4, true, &passage, len);
        assert!(seen.calls.get() > 0, "{host:?} was never asked");
        assert_close(&got, &want, &format!("{host:?}"));
    }
}

#[test]
fn external_with_one_task_never_dispatches() {
    // `max_tasks == 1`: nothing to share, the render runs inline (and `dispatch` asserts
    // `2 <= n <= max_tasks` if it is called).
    let passage = dense_passage();
    let len = samples(0.1);
    let want = render(&mut engine(Core::Measured, 1), len, &passage);
    let (got, seen) = external(Core::Measured, Host::Sequential, 1, true, &passage, len);
    assert_eq!(seen.calls.get(), 0);
    assert_close(&got, &want, "external, max_tasks 1");
}

#[test]
fn external_duplicate_and_out_of_range_exec_do_not_double_advance() {
    let passage = dense_passage();
    let len = samples(0.2);
    let want = render(&mut engine(Core::Measured, 1), len, &passage);
    let handle = ExternalPoolHandle::new(4);
    handle.exec(0); // idle before the first render
    let mut e = engine(Core::Measured, 1);
    e.set_parallel_min_work(1);
    let seen = Seen::default();
    let got = render_external(&mut e, 64, len, &passage, &handle, Host::Duplicates, &seen);
    handle.exec(0); // idle after
    handle.exec(usize::MAX);
    assert!(seen.max_tasks.get() >= 2);
    assert_close(&got, &want, "duplicate execs");
    // the engine keeps rendering correctly afterwards
    let tail_want = {
        let mut one = engine(Core::Measured, 1);
        render(&mut one, len, &passage);
        render(&mut one, samples(0.05), &[])
    };
    let tail = render_external(
        &mut e,
        64,
        samples(0.05),
        &[],
        &handle,
        Host::Sequential,
        &seen,
    );
    assert_close(&tail, &tail_want, "after duplicate execs");
}

// ---------------------------------------------------------------------------------------------
// 4. Determinism
// ---------------------------------------------------------------------------------------------

#[test]
fn four_threads_are_bit_identical_across_runs_on_both_cores() {
    for core in [Core::Measured, Core::Physical] {
        let passage = dense_passage();
        let len = samples(if core == Core::Physical { 0.1 } else { 0.2 });
        let run = |forced: bool| {
            let mut e = engine(core, 4);
            if forced {
                e.set_parallel_min_work(1);
            }
            render(&mut e, len, &passage)
        };
        for forced in [false, true] {
            let a = run(forced);
            let b = run(forced);
            assert_finite(&a, "determinism");
            assert_bits(
                &a,
                &b,
                &format!("{core:?}, forced {forced}, run 1 vs run 2"),
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// 5. Physical, RealTimePool: equivalence and passivity
// ---------------------------------------------------------------------------------------------

#[test]
fn physical_dense_chord_attack_matches_one_thread() {
    // 40 strikes overlapping in the first blocks: simultaneous hammer contacts and the
    // contact sweeps across keys.
    compare_threads(
        Core::Physical,
        false,
        QualityLevel::Ultra,
        |_| {},
        &dense_passage(),
        samples(0.08),
        &[2, 4],
        "physical 40-key attack",
    );
}

#[test]
fn physical_sustain_and_sympathetic_match_one_thread() {
    let events = [
        (0, Event::Sustain(1.0)),
        (0, note_on(48, 110.0)),
        (0, note_on(55, 100.0)),
        (5, note_on(60, 105.0)),
        (5, note_on(64, 90.0)),
        (samples(0.04), note_off(48)),
        (samples(0.04), note_off(60)),
    ];
    compare_threads(
        Core::Physical,
        false,
        QualityLevel::Ultra,
        |e| e.set_sympathetic_amount(1.0),
        &events,
        samples(0.1),
        &[2, 4],
        "physical sustain + sympathetic",
    );
}

#[test]
fn physical_half_pedal_sostenuto_una_corda_match_one_thread() {
    compare_threads(
        Core::Physical,
        false,
        QualityLevel::Ultra,
        |_| {},
        &pedal_chord(),
        samples(0.18),
        &[2, 4],
        "physical pedal chord",
    );
}

#[test]
fn physical_bass_phantoms_match_one_thread() {
    // A0..G#2 (21..44), phantom partials at full amount.
    let mut events = vec![(0, Event::Sustain(1.0))];
    events.extend(
        (21u8..45)
            .enumerate()
            .map(|(i, k)| ((i * 5) % 128, note_on(k, 110.0))),
    );
    events.sort_by_key(|(at, _)| *at);
    compare_threads(
        Core::Physical,
        false,
        QualityLevel::Ultra,
        |e| e.set_phantom_amount(1.0),
        &events,
        samples(0.08),
        &[2, 4],
        "physical bass phantoms",
    );
}

#[test]
fn physical_block_sizes_match_one_thread() {
    let passage = dense_passage();
    let len = samples(0.04);
    let want = render_with(&mut engine(Core::Physical, 1), 64, len, &passage);
    for block in [1, 13, 64, 128] {
        let same_block = render_with(&mut engine(Core::Physical, 1), block, len, &passage);
        let mut e = engine(Core::Physical, 4);
        e.set_parallel_min_work(1);
        let got = render_with(&mut e, block, len, &passage);
        assert_close(
            &got,
            &same_block,
            &format!("physical block {block} vs 1 thread"),
        );
        assert_close(&got, &want, &format!("physical block {block} vs block 64"));
    }
}

#[test]
fn physical_quality_levels_match_one_thread() {
    let levels = [QualityLevel::Ultra, QualityLevel::Medium, QualityLevel::Low];
    compare_threads_at_levels(Core::Physical, &levels, samples(0.05));
}

#[test]
fn physical_four_threads_stay_passive_after_release() {
    for forced in [false, true] {
        let mut e = engine(Core::Physical, 4);
        if forced {
            e.set_parallel_min_work(1);
        }
        e.set_phantom_amount(1.0);
        let keys = [21u8, 28, 33, 36, 40, 45, 48, 52, 55, 60, 64, 72];
        let mut strike = vec![(0, Event::Sustain(1.0)), (0, Event::Sostenuto(false))];
        strike.extend(
            keys.iter()
                .enumerate()
                .map(|(i, &k)| (i * 3, note_on(k, 120.0))),
        );
        let attack = render(&mut e, samples(0.15), &strike);
        assert_finite(&attack, "physical strike");
        assert!(peak(&attack) > 1e-3, "the chord sounds");

        let mut release: Vec<(usize, Event)> = keys.iter().map(|&k| (0, note_off(k))).collect();
        release.push((0, Event::Sustain(0.0)));
        let mut tail = render(&mut e, 64, &release);
        append(&mut tail, &render(&mut e, samples(0.4), &[]));
        assert_finite(&tail, "physical release tail");

        let window = 2048;
        let levels: Vec<f64> = tail[0]
            .chunks_exact(window)
            .zip(tail[1].chunks_exact(window))
            .map(|(l, r)| rms(l).max(rms(r)))
            .collect();
        for w in levels.windows(2) {
            assert!(
                w[1] <= w[0] * 1.05 + 1e-9,
                "forced {forced}: energy grows after release: {levels:?}"
            );
        }
        assert!(
            levels.last().unwrap() < &(levels[0] * 0.5),
            "forced {forced}: the released chord must decay: {levels:?}"
        );
    }
}

#[test]
fn physical_under_an_external_pool_stays_on_the_calling_thread() {
    // T-024 D4: CLAP forbids barriers between tasks, so the coupled core never asks the host.
    let passage = dense_passage();
    let len = samples(0.06);
    let want = render(&mut engine(Core::Physical, 1), len, &passage);
    for host in [Host::Parallel, Host::Sequential, Host::Deny] {
        let (got, seen) = external(Core::Physical, host, 4, true, &passage, len);
        assert_eq!(
            seen.calls.get(),
            0,
            "{host:?}: the physical core was dispatched"
        );
        assert_bits(&got, &want, &format!("physical external {host:?}"));
    }
}

/// Review finding 1: a key with no active modes (Medium's 1 kHz sympathetic limit leaves the
/// damperless top keys none) kept its task index from an earlier, wider partition, so its
/// string buffers were lost and the next chunk panicked.
#[test]
fn physical_keys_without_active_modes_survive_a_shrinking_partition() {
    let play = |threads| {
        let mut e = engine_at(Core::Physical, false, QualityLevel::Medium, threads);
        e.set_parallel_min_work(1);
        let wide: Vec<_> = (36..48)
            .chain(89..=108)
            .map(|k| (0, note_on(k, 90.0)))
            .collect();
        let mut out = render(&mut e, 128, &wide);
        e.event(Event::AllNotesOff);
        append(
            &mut out,
            &render(
                &mut e,
                512,
                &[(0, note_on(48, 90.0)), (0, note_on(55, 90.0))],
            ),
        );
        append(&mut out, &render(&mut e, 512, &wide));
        out
    };
    let want = play(1);
    for threads in [2, 4, 8] {
        assert_close(&play(threads), &want, &format!("{threads} threads"));
    }
}

// ---------------------------------------------------------------------------------------------
// 6. Live swaps and lifecycle
// ---------------------------------------------------------------------------------------------

fn activated(
    core: Core,
    setup: impl FnOnce(&SettingsRequests),
) -> (PianoEngine, Arc<SettingsRequests>) {
    let requests = Arc::new(SettingsRequests::default());
    setup(&requests);
    let mut e = unprepared(core, false);
    e.activate(RATE, Arc::clone(&requests)).expect("activate");
    (e, requests)
}

fn render_until(
    e: &mut PianoEngine,
    block: usize,
    heard: &mut Stereo,
    what: &str,
    done: impl Fn(&PianoEngine) -> bool,
) {
    let began = Instant::now();
    while !done(e) {
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "{what}: the swap never happened"
        );
        sleep(Duration::from_millis(2));
        let got = render_with(e, block, block, &[]);
        append(heard, &got);
    }
}

#[test]
fn live_quality_and_tuning_swaps_on_four_threads_are_finite_and_click_free() {
    const BLOCK: usize = 96;
    for core in [Core::Measured, Core::Physical] {
        let ultra_modes = engine_at(core, false, QualityLevel::Ultra, 1).total_bank_modes();
        let medium_modes = engine_at(core, false, QualityLevel::Medium, 1).total_bank_modes();
        assert_ne!(ultra_modes, medium_modes);

        let (mut e, requests) = activated(core, |r| r.set_quality_level(0));
        e.set_threads(4).expect("set_threads");
        let chord: Vec<(usize, Event)> = [36, 48, 55, 60, 64, 67, 72, 79]
            .into_iter()
            .map(|k| (0, note_on(k, 100.0)))
            .collect();
        render_with(&mut e, BLOCK, samples(0.1), &chord);
        let before = render_with(&mut e, BLOCK, samples(0.05), &[]);
        let mut heard = before.clone();

        requests.set_quality_level(QualityLevel::Medium as usize);
        render_until(&mut e, BLOCK, &mut heard, "Ultra -> Medium", |e| {
            e.total_bank_modes() == medium_modes
        });
        append(&mut heard, &render_with(&mut e, BLOCK, samples(0.05), &[]));
        requests.set_quality_level(QualityLevel::Ultra as usize);
        render_until(&mut e, BLOCK, &mut heard, "Medium -> Ultra", |e| {
            e.total_bank_modes() == ultra_modes
        });
        append(&mut heard, &render_with(&mut e, BLOCK, samples(0.05), &[]));

        requests.set_a4_hz(443.0);
        for _ in 0..20 {
            sleep(Duration::from_millis(2));
            append(&mut heard, &render_with(&mut e, BLOCK, BLOCK, &[]));
        }
        append(&mut heard, &render_with(&mut e, BLOCK, samples(0.05), &[]));

        assert_eq!(e.threads(), 4, "swaps keep the thread count");
        assert_finite(&heard, &format!("{core:?} swaps on 4 threads"));
        assert!(
            max_step(&heard) <= 2.0 * max_step(&before),
            "{core:?}: click at a swap ({} vs {})",
            max_step(&heard),
            max_step(&before)
        );
        assert!(
            peak(&heard) <= 2.0 * peak(&before),
            "{core:?}: level jump at a swap"
        );
    }
}

#[test]
fn thread_count_lifecycle_completes_without_hangs() {
    for core in [Core::Measured, Core::Physical] {
        let passage = dense_passage();
        let mut e = engine(core, 1);
        for (asked, want) in [(4, 4), (1, 1), (0, 1), (99, MAX_THREADS), (2, 2)] {
            e.set_threads(asked).expect("set_threads");
            assert_eq!(e.threads(), want, "{core:?} set_threads({asked})");
            let out = render(&mut e, samples(0.02), &passage);
            assert_finite(&out, &format!("{core:?} after set_threads({asked})"));
        }
        // switching while notes ring and rendering on matches a single-threaded run
        let mut one = engine(core, 1);
        let mut many = engine(core, 1);
        let a = render(&mut one, samples(0.03), &passage);
        let b = render(&mut many, samples(0.03), &passage);
        assert_bits(&a, &b, "identical before the switch");
        many.set_threads(4).expect("set_threads");
        many.set_parallel_min_work(1);
        let want = render(&mut one, samples(0.03), &[]);
        let got = render(&mut many, samples(0.03), &[]);
        assert_close(
            &got,
            &want,
            &format!("{core:?} switched to 4 threads mid-passage"),
        );
        let began = Instant::now();
        drop(e);
        drop(many);
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "{core:?}: drop hangs"
        );
    }
}

#[test]
fn clone_of_a_four_thread_engine_is_independent_and_single_threaded() {
    for core in [Core::Measured, Core::Physical] {
        let passage = dense_passage();
        let mut e = engine(core, 4);
        e.set_parallel_min_work(1);
        render(&mut e, samples(0.03), &passage);
        let mut c = e.clone();
        assert_eq!(c.threads(), 1, "{core:?}: a clone starts single-threaded");
        assert_eq!(e.threads(), 4);
        let tail = [(samples(0.01), note_on(84, 90.0))];
        let from_clone = render(&mut c, samples(0.04), &tail);
        let from_original = render(&mut e, samples(0.04), &tail);
        assert_close(
            &from_clone,
            &from_original,
            &format!("{core:?} clone vs original"),
        );
        drop(e); // the original's pool goes; the clone renders on
        let more = render(&mut c, samples(0.02), &[]);
        assert_finite(&more, "clone after the original dropped");
    }
}

#[test]
fn feed_forward_board_matches_one_thread() {
    let variant = "board-ff+no-phantom".parse().unwrap();
    let mut serial = PianoEngine::with_variant(physical_model(), &variant).unwrap();
    serial.prepare_with_settings(RATE, with_level(QualityLevel::Ultra));
    let mut parallel = serial.clone();
    parallel.set_threads(4).unwrap();
    parallel.set_parallel_min_work(1);
    let events = dense_passage();
    let len = samples(0.08);
    let want = render_with(&mut serial, 64, len, &events);
    let got = render_with(&mut parallel, 64, len, &events);
    assert_eq!(parallel.threads(), 4);
    assert_finite(&got, "feed-forward board, four threads");
    let reference_peak = peak(&want);
    assert!(reference_peak > 1e-4);
    // The full unnormalised feed-forward chord is much louder than the string-only control.
    let relative_error = max_err(&got, &want) / reference_peak;
    assert!(
        relative_error <= TOL,
        "feed-forward, four threads: relative error {relative_error:e}"
    );
}
