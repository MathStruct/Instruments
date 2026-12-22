//! T-024: multithreaded rendering allocates nothing, on the audio thread or on any worker
//! (debug builds: `assert_no_alloc` aborts on an allocation inside its closure).
//!
//! Written from the specification and the public API contract only, before the implementation
//! exists: this file has not been compiled or executed.
//!
//! `assert_no_alloc` is per thread. For `ExternalPoolHandle` the test's own pre-spawned workers
//! wrap every `handle.exec(i)` in it. `RealTimePool`'s workers belong to the engine, so the
//! global allocator here also counts the allocations made on *any* thread while a render is
//! watched: the audio thread is under `assert_no_alloc`, so whatever the count sees comes from
//! elsewhere. That count is only meaningful while nothing else in the process allocates, so the
//! counted tests hold `SERIAL` and use engines without a settings worker (`prepare_with_settings`).

use std::alloc::{GlobalAlloc, Layout};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex, OnceLock};
use std::thread::{JoinHandle, sleep};
use std::time::{Duration, Instant};

use assert_no_alloc::assert_no_alloc;
use instruments_dsp::Event;
use instruments_piano::PianoEngine;
use instruments_piano::dsp::{
    ExternalPoolHandle, PhysicalModelData, PianoModel, QualityLevel, QualityProfile,
    QualitySettings, Settings, SettingsRequests,
};
use instruments_piano::model_file::PianoModelV8;

// ---------------------------------------------------------------------------------------------
// The allocator: assert_no_alloc's (debug builds) plus a process-wide count while watched
// ---------------------------------------------------------------------------------------------

struct Counting;

static WATCH: AtomicBool = AtomicBool::new(false);
static WATCHED: AtomicUsize = AtomicUsize::new(0);

#[cfg(debug_assertions)]
type Inner = assert_no_alloc::AllocDisabler;
#[cfg(not(debug_assertions))]
type Inner = std::alloc::System;

#[cfg(debug_assertions)]
const INNER: Inner = assert_no_alloc::AllocDisabler;
#[cfg(not(debug_assertions))]
const INNER: Inner = std::alloc::System;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if WATCH.load(Ordering::Relaxed) {
            WATCHED.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { INNER.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if WATCH.load(Ordering::Relaxed) {
            WATCHED.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { INNER.dealloc(ptr, layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if WATCH.load(Ordering::Relaxed) {
            WATCHED.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { INNER.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if WATCH.load(Ordering::Relaxed) {
            WATCHED.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { INNER.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

/// Held by every test of this binary, so that while one counts, no other test allocates.
static SERIAL: Mutex<()> = Mutex::new(());

// ---------------------------------------------------------------------------------------------
// Engines and events
// ---------------------------------------------------------------------------------------------

const RATE: f64 = 48_000.0;
const BLOCK: usize = 64;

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

fn model(core: Core) -> &'static PianoModelV8 {
    static M: OnceLock<PianoModelV8> = OnceLock::new();
    static P: OnceLock<PianoModelV8> = OnceLock::new();
    match core {
        Core::Measured => M.get_or_init(|| {
            PianoModelV8::load(&repo_dir("models/piano/salamander-c5/2026-12-18")).unwrap()
        }),
        Core::Physical => P.get_or_init(|| {
            PianoModelV8::load(&repo_dir("models/piano/salamander-c5-physical/2026-12-10")).unwrap()
        }),
    }
}

/// The full core (knock and noises included: they run on the audio thread too).
fn unprepared(core: Core) -> PianoEngine {
    match core {
        Core::Measured => PianoEngine::from_model(PianoModel::new(model(core)).unwrap()),
        Core::Physical => PianoEngine::from_physical(PhysicalModelData::new(model(core)).unwrap()),
    }
}

fn engine(core: Core, threads: usize) -> PianoEngine {
    let mut e = unprepared(core);
    e.prepare_with_settings(
        RATE,
        Settings {
            quality: QualitySettings {
                level: QualityLevel::Ultra,
                custom: QualityProfile::ULTRA,
            },
            ..Settings::default()
        },
    );
    e.set_threads(threads).unwrap();
    e.set_phantom_amount(1.0);
    e.set_sympathetic_amount(1.0);
    e.set_release_noise_amount(1.0);
    e.set_pedal_noise_amount(1.0);
    e
}

fn on(key: u8, v: f32) -> Event {
    Event::NoteOn {
        key,
        velocity: v / 127.0,
    }
}

/// Per block: the events at the start of block `b` of a dense chord with a pedal sweep, the
/// attack in blocks 0..4, releases, sostenuto and una corda, a re-strike, then the tail.
fn block_events(b: usize, out: &mut [Event; 48]) -> usize {
    let mut n = 0;
    let mut push = |e: Event| {
        out[n] = e;
        n += 1;
    };
    match b {
        0 => {
            push(Event::Sustain(1.0));
            push(Event::Soft(0.6));
            for k in 21u8..31 {
                push(on(k, 110.0)); // bass, phantoms
            }
        }
        1..=3 => {
            for k in 0..10u8 {
                push(on(31 + (b as u8 - 1) * 10 + k, 60.0 + 10.0 * b as f32));
            }
        }
        6 => push(Event::Sostenuto(true)),
        8 => push(Event::Sustain(0.45)),
        10 => {
            for k in [40u8, 45, 50, 55] {
                push(Event::NoteOff { key: k });
            }
        }
        12 => push(Event::Sustain(0.2)),
        14 => push(Event::Sustain(0.8)),
        16 => push(on(84, 100.0)),
        20 => push(Event::Sostenuto(false)),
        24 => push(Event::Sustain(0.0)),
        _ => {}
    }
    n
}

// ---------------------------------------------------------------------------------------------
// The test's external host: pre-spawned workers, each `exec` under `assert_no_alloc`
// ---------------------------------------------------------------------------------------------

struct Shared {
    start: Barrier,
    done: Barrier,
    count: AtomicUsize,
    next: AtomicUsize,
    stop: AtomicBool,
    executed: AtomicUsize,
    handle: Arc<ExternalPoolHandle>,
}

struct Workers {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

impl Workers {
    fn new(handle: Arc<ExternalPoolHandle>, workers: usize) -> Self {
        let shared = Arc::new(Shared {
            start: Barrier::new(workers + 1),
            done: Barrier::new(workers + 1),
            count: AtomicUsize::new(0),
            next: AtomicUsize::new(0),
            stop: AtomicBool::new(false),
            executed: AtomicUsize::new(0),
            handle,
        });
        let threads = (0..workers)
            .map(|_| {
                let s = Arc::clone(&shared);
                std::thread::spawn(move || {
                    loop {
                        s.start.wait();
                        if s.stop.load(Ordering::Acquire) {
                            break;
                        }
                        assert_no_alloc(|| {
                            loop {
                                let i = s.next.fetch_add(1, Ordering::AcqRel);
                                if i >= s.count.load(Ordering::Acquire) {
                                    break;
                                }
                                s.handle.exec(i);
                                s.executed.fetch_add(1, Ordering::Relaxed);
                            }
                        });
                        s.done.wait();
                    }
                })
            })
            .collect();
        Self { shared, threads }
    }

    /// Runs tasks `0..n` on the workers and waits for them: allocation-free on this thread.
    fn run(&self, n: usize) -> bool {
        self.shared.count.store(n, Ordering::Release);
        self.shared.next.store(0, Ordering::Release);
        self.shared.start.wait();
        self.shared.done.wait();
        true
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        self.shared.start.wait();
        for t in self.threads.drain(..) {
            t.join().expect("a worker panicked");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Rendering under assert_no_alloc
// ---------------------------------------------------------------------------------------------

enum Mode<'a> {
    Pool,
    External(&'a Workers),
}

/// Renders `blocks` blocks of the passage with allocation forbidden on this thread; returns
/// whether anything sounded.
fn play(e: &mut PianoEngine, mode: &Mode, blocks: usize, first: usize) -> bool {
    play_watched(e, mode, blocks, first, false)
}

/// With `watch`, the process-wide allocator counts during each block's checked region only
/// (this function's buffers are allocated and freed outside it).
fn play_watched(
    e: &mut PianoEngine,
    mode: &Mode,
    blocks: usize,
    first: usize,
    watch: bool,
) -> bool {
    let mut left = vec![0f32; BLOCK];
    let mut right = vec![0f32; BLOCK];
    let mut events = [Event::AllNotesOff; 48];
    let mut sounded = false;
    for b in first..first + blocks {
        WATCH.store(watch, Ordering::SeqCst);
        assert_no_alloc(|| {
            e.begin_block();
            let n = block_events(b, &mut events);
            for ev in &events[..n] {
                e.event(*ev);
            }
            // two segments per block, as when an event falls mid-block
            let (l1, l2) = left.split_at_mut(BLOCK / 3);
            let (r1, r2) = right.split_at_mut(BLOCK / 3);
            match mode {
                Mode::Pool => {
                    e.render_segment(l1, r1);
                    e.render_segment(l2, r2);
                }
                Mode::External(w) => {
                    let h: &ExternalPoolHandle = &w.shared.handle;
                    e.render_segment_with_external(l1, r1, h, |n| w.run(n));
                    e.render_segment_with_external(l2, r2, h, |n| w.run(n));
                }
            }
        });
        WATCH.store(false, Ordering::SeqCst);
        sounded |= left.iter().chain(&right).any(|v| *v != 0.0);
        assert!(left.iter().chain(&right).all(|v| v.is_finite()));
    }
    sounded
}

fn pool_renders_without_allocating(core: Core, blocks: usize) {
    let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
    for forced in [false, true] {
        let mut e = engine(core, 4);
        if forced {
            e.set_parallel_min_work(1);
        }
        // warm-up block outside the watch: workers started, first wake-up done
        play(&mut e, &Mode::Pool, 1, 0);
        WATCHED.store(0, Ordering::SeqCst);
        let sounded = play_watched(&mut e, &Mode::Pool, blocks, 1, true);
        let count = WATCHED.load(Ordering::SeqCst);
        assert!(sounded, "{core:?}: the passage sounds");
        assert_eq!(
            count, 0,
            "{core:?}, forced {forced}: {count} allocations/frees on some thread while rendering \
             on 4 threads (the audio thread is under assert_no_alloc: a pool worker allocated)"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[test]
fn measured_real_time_pool_does_not_allocate_on_any_thread() {
    pool_renders_without_allocating(Core::Measured, 40);
}

#[test]
fn physical_real_time_pool_does_not_allocate_on_any_thread() {
    pool_renders_without_allocating(Core::Physical, 12);
}

#[test]
fn measured_external_pool_does_not_allocate_on_audio_or_worker_threads() {
    external_without_allocating(Core::Measured, 40);
}

#[test]
fn physical_external_pool_does_not_allocate_on_audio_or_worker_threads() {
    external_without_allocating(Core::Physical, 12);
}

fn external_without_allocating(core: Core, blocks: usize) {
    let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
    for forced in [false, true] {
        let handle = ExternalPoolHandle::new(4);
        let workers = Workers::new(Arc::clone(&handle), 3);
        let mut e = engine(core, 1);
        if forced {
            e.set_parallel_min_work(1);
        }
        assert!(play(&mut e, &Mode::External(&workers), blocks, 0));
        assert_eq!(
            workers.shared.executed.load(Ordering::Relaxed) > 0,
            core == Core::Measured, // T-024 D4: the physical core never uses the host pool
            "{core:?}, forced {forced}: whether the workers ran tasks"
        );
        drop(workers);
    }
}

#[test]
fn live_quality_swap_on_four_threads_does_not_allocate_on_the_audio_thread() {
    // every test of this binary holds `SERIAL`: the counted tests need a quiet process
    let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
    for core in [Core::Measured, Core::Physical] {
        let requests = Arc::new(SettingsRequests::default());
        requests.set_quality_level(QualityLevel::Ultra as usize);
        let mut e = unprepared(core);
        e.activate(RATE, Arc::clone(&requests)).unwrap();
        e.set_threads(4).unwrap();
        e.set_parallel_min_work(1);
        let ultra = e.total_bank_modes();
        assert!(play(&mut e, &Mode::Pool, 8, 0));

        requests.set_quality_level(QualityLevel::Medium as usize);
        let began = Instant::now();
        let mut b = 8;
        while e.total_bank_modes() == ultra {
            assert!(
                began.elapsed() < Duration::from_secs(10),
                "{core:?}: no swap"
            );
            sleep(Duration::from_millis(2)); // the settings worker builds (and allocates) here
            play(&mut e, &Mode::Pool, 1, b);
            b += 1;
        }
        // through the fade and on at Medium
        play(&mut e, &Mode::Pool, 30, b);
        assert_eq!(e.effective_quality(), QualityProfile::MEDIUM);
        assert_eq!(e.threads(), 4);
    }
}

#[test]
fn room_processing_switching_and_level_changes_do_not_allocate() {
    let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
    let mut engine = unprepared(Core::Measured);
    engine
        .activate(RATE, Arc::new(SettingsRequests::default()))
        .unwrap();
    engine.event(Event::NoteOn {
        key: 60,
        velocity: 0.8,
    });
    let (mut left, mut right) = ([0.; 128], [0.; 128]);
    assert_no_alloc(|| {
        for (enabled, db) in [(true, 0.), (true, -12.), (false, -12.), (true, 6.)] {
            engine.set_room(enabled, db);
            for _ in 0..20 {
                engine.render_segment(&mut left, &mut right);
            }
        }
    });
}
