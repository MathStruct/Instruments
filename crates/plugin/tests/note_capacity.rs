//! The 32-address capacity of one physical key (PR #21, found missing by review): with 32
//! distinct held addresses a new distinct strike is ignored; after one release a new one plays.

use clack_host::events::event_types::{NoteOffEvent, NoteOnEvent};
use clack_host::prelude::*;

mod common;
use common::{Host, HostAudio, load};

const BLOCK: usize = 64;
const KEY: u16 = 60;

fn run(
    processor: &mut StartedPluginAudioProcessor<Host>,
    events: &EventBuffer,
    blocks: usize,
) -> Vec<f32> {
    let mut left = Vec::new();
    let empty = EventBuffer::new();
    for b in 0..blocks {
        let mut out = [vec![0f32; BLOCK], vec![0f32; BLOCK]];
        let mut output_events = EventBuffer::with_capacity(16);
        let mut out_ports = AudioPorts::with_capacity(2, 1);
        let inputs = InputAudioBuffers::empty();
        let mut outputs = out_ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|b| b.as_mut_slice()),
            ),
            latency: 0,
        }]);
        let input_events = if b == 0 { events } else { &empty };
        processor
            .process(
                &inputs,
                &mut outputs,
                &input_events.as_input(),
                &mut output_events.as_output(),
                None,
                None,
            )
            .unwrap();
        left.extend_from_slice(&out[0]);
    }
    left
}

fn config(rate: f64) -> PluginAudioConfiguration {
    PluginAudioConfiguration {
        sample_rate: rate,
        min_frames_count: 1,
        max_frames_count: BLOCK as u32,
    }
}

fn strike_events(ids: &[u32]) -> EventBuffer {
    let mut e = EventBuffer::with_capacity(ids.len() + 4);
    for (i, id) in ids.iter().enumerate() {
        e.push(&NoteOnEvent::new(
            i as u32,
            Pckn::new(0u16, 0u16, KEY, *id),
            0.8,
        ));
    }
    e
}

/// Strikes `ids` on one key, then in a later block optionally releases `release` and strikes
/// `extra`, and renders the left channel of the second phase.
fn render(ids: &[u32], release: Option<u32>, extra: Option<u32>) -> Vec<f32> {
    let (_entry, mut plugin) = load();
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    run(&mut processor, &strike_events(ids), 2);
    let mut second = EventBuffer::new();
    if let Some(id) = release {
        second.push(&NoteOffEvent::new(0, Pckn::new(0u16, 0u16, KEY, id), 0.0));
    }
    if let Some(id) = extra {
        second.push(&NoteOnEvent::new(10, Pckn::new(0u16, 0u16, KEY, id), 0.8));
    }
    let out = run(&mut processor, &second, 8);
    plugin.deactivate(processor.stop_processing());
    out
}

fn ids(n: u32) -> Vec<u32> {
    (0..n).collect()
}

#[test]
fn thirty_third_distinct_strike_is_ignored_at_capacity() {
    let full = render(&ids(32), None, None);
    let overflow = render(&ids(32), None, Some(1000));
    assert!(
        full.iter().any(|s| *s != 0.0),
        "32 strikes on one key must sound"
    );
    assert_ne!(
        full,
        render(&ids(31), None, None),
        "the 32nd distinct strike is accepted"
    );
    assert_eq!(
        full, overflow,
        "at 32 held addresses a new distinct strike must be ignored (identical audio)"
    );
}

#[test]
fn released_address_frees_a_slot_for_a_new_distinct_strike() {
    let released = render(&ids(32), Some(0), None);
    let reused = render(&ids(32), Some(0), Some(1000));
    assert!(
        released.iter().any(|s| *s != 0.0),
        "31 held addresses still sound"
    );
    assert_ne!(
        released, reused,
        "after one release, a new distinct strike must re-trigger the key"
    );
}
