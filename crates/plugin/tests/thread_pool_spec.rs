//! Spec-driven tests of T-024 (multithreading across keys) in the CLAP plugin: the plugin's
//! `thread-pool` extension (`PluginThreadPool`) driven by in-process hosts that offer
//! `HostThreadPool` in several behaviours (`pool_host/mod.rs`).
//!
//! Written from the specification and the public API contract only, before the implementation
//! exists: this file has not been compiled or executed. See `pool_host/mod.rs` for the clack
//! host-side calls (marked `CLACK-API`) that still need checking against the crate source.
//!
//! The contract: whatever the host does with `request_exec` (runs the tasks concurrently, in
//! order, in reverse, only some of them, or refuses), the output matches a host without
//! `thread-pool` within `1e-5`; `exec` on an inactive plugin or with an out-of-range index is a
//! no-op. `testing::set_thread_pool_max_tasks(Some(4))` makes the plugin use up to four tasks
//! even on a 1-2 core runner.

use std::ops::Range;
use std::time::{Duration, Instant};

use clack_extensions::thread_pool::PluginThreadPool;
use clack_host::events::Match;
use clack_host::events::event_types::{MidiEvent, NoteOffEvent, NoteOnEvent};
use clack_host::prelude::*;

mod pool_host;
use pool_host::{MaxTasks, Mode, Physical, PoolAudio, PoolHost, load};

const BLOCK: usize = 256;
const RATE: f64 = 48_000.0;
const TOL: f32 = 1e-5;

const POOL_MODES: [Mode; 5] = [
    Mode::Parallel,
    Mode::Sequential,
    Mode::Reverse,
    Mode::PartialSkip,
    Mode::Deny,
];

fn config() -> PluginAudioConfiguration {
    PluginAudioConfiguration {
        sample_rate: RATE,
        min_frames_count: 1,
        max_frames_count: BLOCK as u32,
    }
}

fn key(k: u16) -> Pckn {
    Pckn::new(0u16, 0u16, k, Match::All)
}

/// Block `b`'s events of the dense passage: sustain down, 40 keys from C2 struck across the
/// first block (velocities varied), then sostenuto, una corda and half pedal, three releases
/// and a re-strike, pedal fully down again.
fn passage(b: usize) -> EventBuffer {
    let mut e = EventBuffer::with_capacity(48);
    match b {
        0 => {
            e.push(&MidiEvent::new(0, 0, [0xB0, 64, 127]));
            for (i, k) in (36u16..76).enumerate() {
                e.push(&NoteOnEvent::new(
                    ((i * 37) % BLOCK) as u32,
                    key(k),
                    0.4 + (i % 7) as f64 * 0.08,
                ));
            }
        }
        4 => {
            e.push(&MidiEvent::new(0, 0, [0xB0, 66, 127]));
            e.push(&MidiEvent::new(10, 0, [0xB0, 67, 100]));
            e.push(&MidiEvent::new(20, 0, [0xB0, 64, 57]));
        }
        8 => {
            for k in [40u16, 52, 64] {
                e.push(&NoteOffEvent::new(0, key(k), 0.0));
            }
            e.push(&NoteOnEvent::new(100, key(84), 0.8));
        }
        12 => e.push(&MidiEvent::new(0, 0, [0xB0, 64, 127])),
        _ => {}
    }
    e
}

/// Processes the passage's blocks `blocks` with `channels` output channels; returns them.
fn run(
    processor: &mut StartedPluginAudioProcessor<PoolHost>,
    channels: usize,
    blocks: Range<usize>,
) -> Vec<Vec<f32>> {
    let mut heard = vec![Vec::new(); channels];
    let mut out = vec![vec![0f32; BLOCK]; channels];
    let mut out_ports = AudioPorts::with_capacity(channels, 1);
    let mut output_events = EventBuffer::with_capacity(16);
    let inputs = InputAudioBuffers::empty();
    for b in blocks {
        let events = passage(b);
        let mut outputs = out_ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|c| c.as_mut_slice()),
            ),
            latency: 0,
        }]);
        processor
            .process(
                &inputs,
                &mut outputs,
                &events.as_input(),
                &mut output_events.as_output(),
                None,
                None,
            )
            .unwrap();
        for (h, o) in heard.iter_mut().zip(&out) {
            h.extend_from_slice(o);
        }
    }
    heard
}

struct Rendered {
    out: Vec<Vec<f32>>,
    requests: usize,
    max_task_count: u32,
}

/// Loads the piano in a host of `mode`, activates, renders `blocks` blocks, deactivates.
fn render(mode: Mode, channels: usize, blocks: usize) -> Rendered {
    let (_entry, mut plugin, counters) = load(mode, false);
    let processor = plugin
        .activate(|shared, _| PoolAudio { shared }, config())
        .unwrap();
    let mut processor = processor.start_processing().unwrap();
    let out = run(&mut processor, channels, 0..blocks);
    plugin.deactivate(processor.stop_processing());
    Rendered {
        out,
        requests: counters.requests(),
        max_task_count: counters.max_task_count(),
    }
}

fn assert_close(got: &[Vec<f32>], want: &[Vec<f32>], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}: channel count");
    assert!(
        got.iter().flatten().all(|v| v.is_finite()),
        "{what}: non-finite output"
    );
    assert!(
        want.iter().flatten().any(|v| v.abs() > 1e-4),
        "{what}: the reference is silent"
    );
    let err = got
        .iter()
        .zip(want)
        .flat_map(|(a, b)| {
            assert_eq!(a.len(), b.len());
            a.iter().zip(b).map(|(x, y)| (x - y).abs())
        })
        .fold(0.0f32, f32::max);
    assert!(err <= TOL, "{what}: max abs error {err:e} > {TOL:e}");
}

// ---------------------------------------------------------------------------------------------
// 1-2. The extension and its no-op calls
// ---------------------------------------------------------------------------------------------

#[test]
fn plugin_advertises_thread_pool() {
    for mode in [Mode::Absent, Mode::Parallel] {
        let (_entry, mut plugin, _) = load(mode, false);
        assert!(
            plugin
                .plugin_handle()
                .get_extension::<PluginThreadPool>()
                .is_some(),
            "the plugin declares CLAP thread-pool (host {mode:?})"
        );
    }
}

#[test]
#[expect(
    clippy::unnecessary_mut_passed,
    reason = "exercise the supplied host call sites verbatim"
)]
fn exec_on_an_inactive_plugin_or_out_of_range_is_a_no_op() {
    let _max = MaxTasks::force(4);
    let want = render(Mode::Absent, 2, 16).out;

    let (_entry, mut plugin, counters) = load(Mode::Sequential, false);
    let pool = plugin
        .plugin_handle()
        .get_extension::<PluginThreadPool>()
        .unwrap();
    {
        // CLACK-API 5 (see pool_host/mod.rs)
        let mut shared = plugin.plugin_shared_handle();
        for i in [0, 1, 3, 4, 9999, u32::MAX] {
            pool.exec(&mut shared, i); // inactive: nothing to do, no panic
        }
    }

    // The plugin still activates and plays correctly afterwards, and ignores stray calls
    // between blocks (active but idle: no task pending).
    let processor = plugin
        .activate(|shared, _| PoolAudio { shared }, config())
        .unwrap();
    let mut processor = processor.start_processing().unwrap();
    let mut got = run(&mut processor, 2, 0..8);
    {
        let mut shared = plugin.plugin_shared_handle();
        for i in [0, 1, 9999, u32::MAX] {
            pool.exec(&mut shared, i);
        }
    }
    for (g, rest) in got.iter_mut().zip(run(&mut processor, 2, 8..16)) {
        g.extend(rest);
    }
    plugin.deactivate(processor.stop_processing());
    {
        let mut shared = plugin.plugin_shared_handle();
        pool.exec(&mut shared, 0); // inactive again
    }
    assert!(counters.requests() > 0, "the passage was dispatched");
    assert_close(&got, &want, "after stray exec calls");
}

// ---------------------------------------------------------------------------------------------
// 3-4. Every host behaviour matches a host without thread-pool, mono and stereo
// ---------------------------------------------------------------------------------------------

#[test]
fn every_host_behaviour_matches_a_host_without_thread_pool() {
    let _max = MaxTasks::force(4);
    let blocks = 40;
    let want = render(Mode::Absent, 2, blocks);
    assert_eq!(want.requests, 0);
    for mode in POOL_MODES {
        let got = render(mode, 2, blocks);
        assert_close(&got.out, &want.out, &format!("{mode:?} host"));
        assert!(got.requests > 0, "{mode:?}: request_exec was never called");
        assert!(
            (2..=4).contains(&got.max_task_count),
            "{mode:?}: task counts must be 2..=max_tasks (4), saw {}",
            got.max_task_count
        );
    }
}

#[test]
fn parallel_host_runs_tasks_on_its_workers() {
    let _max = MaxTasks::force(4);
    let (_entry, mut plugin, counters) = load(Mode::Parallel, false);
    let processor = plugin
        .activate(|shared, _| PoolAudio { shared }, config())
        .unwrap();
    let mut processor = processor.start_processing().unwrap();
    run(&mut processor, 2, 0..8);
    plugin.deactivate(processor.stop_processing());
    assert!(counters.requests() > 0);
    assert!(
        counters.executed() >= 2 * counters.requests(),
        "every request runs at least two tasks ({} execs for {} requests)",
        counters.executed(),
        counters.requests()
    );
}

#[test]
fn mono_and_stereo_outputs_work_with_thread_pool() {
    let _max = MaxTasks::force(4);
    for channels in [1, 2] {
        let want = render(Mode::Absent, channels, 24);
        for mode in [Mode::Parallel, Mode::Sequential, Mode::Deny] {
            let got = render(mode, channels, 24);
            assert!(
                got.requests > 0,
                "{channels} ch, {mode:?}: never dispatched"
            );
            assert_close(&got.out, &want.out, &format!("{channels} ch, {mode:?}"));
        }
    }
}

#[test]
fn without_a_forced_task_count_the_output_is_unchanged() {
    // `None`: the plugin uses available_parallelism (1 on a single-core runner, where it never
    // asks); either way the output matches the reference.
    instruments_plugin::testing::set_thread_pool_max_tasks(None);
    let want = render(Mode::Absent, 2, 24);
    let got = render(Mode::Parallel, 2, 24);
    assert_close(&got.out, &want.out, "default max_tasks");
    assert!(got.max_task_count <= 8, "never more than MAX_THREADS tasks");
}

#[test]
fn forcing_one_task_never_requests_exec() {
    let _max = MaxTasks::force(1);
    let want = render(Mode::Absent, 2, 16);
    let got = render(Mode::Sequential, 2, 16);
    assert_eq!(got.requests, 0, "one task: nothing to share");
    assert_close(&got.out, &want.out, "max_tasks 1");
}

// ---------------------------------------------------------------------------------------------
// 5. Lifecycle
// ---------------------------------------------------------------------------------------------

#[test]
fn reactivation_with_thread_pool_has_no_stale_state() {
    let _max = MaxTasks::force(4);
    for mode in [Mode::Parallel, Mode::Sequential] {
        let (_entry, mut plugin, counters) = load(mode, false);
        let mut takes = Vec::new();
        for _ in 0..2 {
            let processor = plugin
                .activate(|shared, _| PoolAudio { shared }, config())
                .unwrap();
            let mut processor = processor.start_processing().unwrap();
            takes.push(run(&mut processor, 2, 0..24));
            plugin.deactivate(processor.stop_processing());
        }
        assert_close(
            &takes[1],
            &takes[0],
            &format!("{mode:?}: second activation"),
        );
        assert!(counters.requests() > 0, "{mode:?}: never dispatched");
    }
}

// ---------------------------------------------------------------------------------------------
// 6. Physical model
// ---------------------------------------------------------------------------------------------

#[test]
fn physical_model_never_dispatches_to_the_host_pool() {
    let _physical = Physical::enable();
    let _max = MaxTasks::force(4);
    let blocks = 12;
    let want = render(Mode::Absent, 2, blocks);
    for mode in [Mode::Sequential, Mode::Parallel, Mode::Reverse, Mode::Deny] {
        let began = Instant::now();
        let got = render(mode, 2, blocks);
        assert!(
            began.elapsed() < Duration::from_secs(300),
            "{mode:?}: suspiciously slow (a stall?)"
        );
        assert_eq!(
            got.requests, 0,
            "physical, {mode:?}: T-024 D4 forbids dispatch"
        );
        assert_close(&got.out, &want.out, &format!("physical, {mode:?}"));
    }
}
