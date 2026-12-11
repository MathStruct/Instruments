//! T-024: with a host that offers `thread-pool`, the plugin's `process` allocates nothing on the
//! audio thread, and its `PluginThreadPool::exec` allocates nothing on the host's worker
//! threads (debug builds: `assert_no_alloc` aborts on any allocation inside its closure; the
//! `Parallel` host of `pool_host/mod.rs` wraps every task on its pre-spawned workers in it when
//! loaded with `check_alloc`).
//!
//! Written from the specification and the public API contract only, before the implementation
//! exists: this file has not been compiled or executed. `no_alloc.rs` stays as it is (its host
//! offers no `thread-pool`).

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use clack_host::events::Match;
use clack_host::events::event_types::{MidiEvent, NoteOffEvent, NoteOnEvent};
use clack_host::prelude::*;

mod pool_host;
use pool_host::{MaxTasks, Mode, Physical, PoolAudio, load};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: AllocDisabler = AllocDisabler;

const BLOCK: usize = 256;

fn key(k: u16) -> Pckn {
    Pckn::new(0u16, 0u16, k, Match::All)
}

#[test]
fn measured_process_and_pool_tasks_do_not_allocate() {
    for mode in [
        Mode::Parallel,
        Mode::Sequential,
        Mode::PartialSkip,
        // Not `Deny`: clack-host logs the refusal on the audio thread, which allocates under
        // libtest's output capture. `parallel_spec.rs` covers refusals.
    ] {
        process_without_allocating(mode, true);
    }
}

#[test]
fn physical_process_and_pool_tasks_do_not_allocate() {
    let _physical = Physical::enable();
    // The host pool is offered but stays unused (T-024 D4).
    for mode in [Mode::Parallel, Mode::Sequential] {
        process_without_allocating(mode, false);
    }
}

fn process_without_allocating(mode: Mode, dispatches: bool) {
    let _max = MaxTasks::force(4);
    let (_entry, mut plugin, counters) = load(mode, true);
    let config = PluginAudioConfiguration {
        sample_rate: 48_000.0,
        min_frames_count: 1,
        max_frames_count: BLOCK as u32,
    };
    let processor = plugin
        .activate(|shared, _| PoolAudio { shared }, config)
        .unwrap();
    let mut processor = processor.start_processing().unwrap();

    // A dense chord with bass (phantoms on the physical core) over the attack blocks, then
    // sostenuto, una corda, a half-pedal sweep, releases and a re-strike.
    let mut chord = EventBuffer::with_capacity(48);
    chord.push(&MidiEvent::new(0, 0, [0xB0, 64, 127]));
    for (i, k) in (21u16..61).enumerate() {
        chord.push(&NoteOnEvent::new(((i * 37) % BLOCK) as u32, key(k), 0.75));
    }
    let mut pedals = EventBuffer::with_capacity(8);
    pedals.push(&MidiEvent::new(0, 0, [0xB0, 66, 127]));
    pedals.push(&MidiEvent::new(5, 0, [0xB0, 67, 100]));
    for (sample, travel) in [(16, 25), (64, 55), (128, 36), (200, 90)] {
        pedals.push(&MidiEvent::new(sample, 0, [0xB0, 64, travel]));
    }
    let mut release = EventBuffer::with_capacity(8);
    for k in [21u16, 33, 45, 57] {
        release.push(&NoteOffEvent::new(0, key(k), 0.0));
    }
    release.push(&NoteOnEvent::new(50, key(84), 0.9));
    release.push(&MidiEvent::new(100, 0, [0xB0, 64, 0]));
    let empty = EventBuffer::new();

    let mut out = [vec![0f32; BLOCK], vec![0f32; BLOCK]];
    let mut output_events = EventBuffer::with_capacity(16);
    let mut out_ports = AudioPorts::with_capacity(2, 1);
    let inputs = InputAudioBuffers::empty();
    let mut sounded = false;
    for b in 0..24 {
        let mut outputs = out_ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|c| c.as_mut_slice()),
            ),
            latency: 0,
        }]);
        let input = match b {
            0 => &chord,
            4 => &pedals,
            10 => &release,
            _ => &empty,
        }
        .as_input();
        let mut output = output_events.as_output();
        assert_no_alloc(|| {
            processor
                .process(&inputs, &mut outputs, &input, &mut output, None, None)
                .unwrap();
        });
        sounded |= out.iter().flatten().any(|s| *s != 0.0);
        assert!(out.iter().flatten().all(|s| s.is_finite()), "{mode:?}");
    }
    assert!(sounded, "{mode:?}: the chord sounds");
    assert_eq!(
        counters.requests() > 0,
        dispatches,
        "{mode:?}: request_exec"
    );
    if dispatches && mode == Mode::Parallel {
        assert!(counters.executed() > 0, "the workers ran tasks");
    }
    plugin.deactivate(processor.stop_processing());
}
