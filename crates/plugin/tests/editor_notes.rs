//! Notes from the editor (T-046): they reach the audio thread through the editor's own path,
//! sound like host notes, and are owned apart from host notes (D1, D2).

use std::sync::Arc;
use std::sync::atomic::Ordering;

use clack_host::events::Match;
use clack_host::events::event_types::{NoteOffEvent, NoteOnEvent, ParamValueEvent};
use clack_host::prelude::*;
use instruments_plugin::testing::EditorKeys;

mod common;
use common::{Host, HostAudio, Master, load};

const BLOCK: usize = 64;

/// Processes `blocks` blocks, calling `before(b)` ahead of block `b` for its input events.
fn run(
    processor: &mut StartedPluginAudioProcessor<Host>,
    blocks: usize,
    mut before: impl FnMut(usize) -> EventBuffer,
) -> (Vec<f32>, ProcessStatus) {
    let mut left = Vec::new();
    let mut status = ProcessStatus::Continue;
    for b in 0..blocks {
        let events = before(b);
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
        status = processor
            .process(
                &inputs,
                &mut outputs,
                &events.as_input(),
                &mut output_events.as_output(),
                None,
                None,
            )
            .unwrap();
        left.extend_from_slice(&out[0]);
    }
    (left, status)
}

/// Renders `blocks` blocks of one fresh instance, `script(b, editor)` giving block `b`'s
/// events and playing the editor before it.
fn render(
    blocks: usize,
    script: impl FnMut(usize, &EditorKeys) -> EventBuffer,
) -> (Vec<f32>, ProcessStatus) {
    render_shifted(blocks, 0, script)
}

fn render_shifted(
    blocks: usize,
    transpose: i8,
    mut script: impl FnMut(usize, &EditorKeys) -> EventBuffer,
) -> (Vec<f32>, ProcessStatus) {
    let (_entry, mut plugin) = load();
    if transpose != 0 {
        common::set_transpose(&mut plugin, transpose);
    }
    let editor = EditorKeys::of_last_instance();
    let config = PluginAudioConfiguration {
        sample_rate: 48_000.0,
        min_frames_count: 1,
        max_frames_count: BLOCK as u32,
    };
    let processor = plugin.activate(|_, _| HostAudio, config).unwrap();
    let mut processor = processor.start_processing().unwrap();
    let out = run(&mut processor, blocks, |b| script(b, &editor));
    plugin.deactivate(processor.stop_processing());
    out
}

fn events(list: &[&dyn Fn(&mut EventBuffer)]) -> EventBuffer {
    let mut buffer = EventBuffer::with_capacity(8);
    for push in list {
        push(&mut buffer);
    }
    buffer
}

fn host_on(key: u16, velocity: f64) -> impl Fn(&mut EventBuffer) {
    move |buffer| {
        buffer.push(&NoteOnEvent::new(
            0,
            Pckn::new(0u16, 0u16, key, Match::All),
            velocity,
        ))
    }
}

fn host_off(target: Pckn) -> impl Fn(&mut EventBuffer) {
    move |buffer| buffer.push(&NoteOffEvent::new(0, target, 0.0))
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, s| m.max(s.abs()))
}

#[test]
fn an_editor_note_sounds_like_a_host_note_at_the_block_start() {
    let (editor, _) = render(40, |b, editor| {
        match b {
            1 => editor.press(60, 100),
            20 => editor.release(60),
            _ => {}
        }
        EventBuffer::new()
    });
    let (host, _) = render(40, |b, _| match b {
        1 => events(&[&host_on(60, 100.0 / 127.0)]),
        20 => events(&[&host_off(Pckn::new(0u16, 0u16, 60u16, Match::All))]),
        _ => EventBuffer::new(),
    });
    assert!(peak(&editor) > 0.0, "the editor's note sounds");
    assert_eq!(
        editor, host,
        "same strike, release and timing as a host note"
    );
}

#[test]
fn a_wildcard_host_note_off_leaves_an_editor_note_held() {
    let script = |wildcard: bool| {
        move |b: usize, editor: &EditorKeys| {
            if b == 1 {
                editor.press(60, 100);
            }
            if b == 10 && wildcard {
                events(&[&host_off(Pckn::match_all())])
            } else {
                EventBuffer::new()
            }
        }
    };
    let (with_off, _) = render(400, script(true));
    let (without, _) = render(400, script(false));
    assert!(peak(&with_off[300 * BLOCK..]) > 0.0);
    assert_eq!(with_off, without, "the host's note-off does not touch it");
}

#[test]
fn the_editor_releasing_a_key_the_host_holds_leaves_it_held() {
    let script = |release: bool| {
        move |b: usize, editor: &EditorKeys| {
            match b {
                2 => editor.press(60, 100),
                10 if release => editor.release(60),
                _ => {}
            }
            if b == 1 {
                events(&[&host_on(60, 0.8)])
            } else {
                EventBuffer::new()
            }
        }
    };
    assert_eq!(render(400, script(true)).0, render(400, script(false)).0);
}

#[test]
fn an_editor_strike_wakes_a_sleeping_processor() {
    // Without notes the processor asks to sleep; the editor asks the host for a `process`
    // (`request_process`), which picks the strike up.
    assert_eq!(render(1, |_, _| EventBuffer::new()).1, ProcessStatus::Sleep);
    let (left, status) = render(4, |b, editor| {
        if b == 2 {
            editor.press(60, 100);
        }
        EventBuffer::new()
    });
    assert_eq!(peak(&left[..2 * BLOCK]), 0.0);
    assert!(peak(&left[2 * BLOCK..]) > 0.0);
    assert_eq!(status, ProcessStatus::Continue);
}

#[test]
fn a_key_the_master_filters_ignores_the_editor_too() {
    let master = Arc::new(Master::default());
    master.a4.store(440.0_f64.to_bits(), Ordering::Relaxed);
    master.online.store(true, Ordering::Relaxed);
    master.filtered.store(62, Ordering::Relaxed);
    instruments_plugin::testing::use_external_tuning(master);
    let played = |key: u8| {
        render(20, |b, editor| {
            if b == 2 {
                editor.press(key, 100);
            }
            if b == 0 {
                let mut e = EventBuffer::with_capacity(1);
                // MTS-ESP on (id 10).
                e.push(&ParamValueEvent::new(
                    0,
                    ClapId::new(10),
                    Pckn::match_all(),
                    1.0,
                ));
                e
            } else {
                EventBuffer::new()
            }
        })
        .0
    };
    assert_eq!(peak(&played(62)), 0.0);
    assert!(peak(&played(64)) > 0.0, "an unfiltered key sounds");
}

#[test]
fn transposed_pedalled_notes_match_playing_the_sounding_key() {
    use clack_host::events::event_types::MidiEvent;
    for pedal in [64, 66] {
        let phrase = |shift, played: u16, lift| {
            render_shifted(400, shift, |b, _| {
                let mut e = EventBuffer::new();
                match b {
                    1 => host_on(played, 0.8)(&mut e),
                    2 => e.push(&MidiEvent::new(0, 0, [0xb0, pedal, 127])),
                    3 => host_off(Pckn::new(0u16, 0u16, played, Match::All))(&mut e),
                    30 if lift => e.push(&MidiEvent::new(0, 0, [0xb0, pedal, 0])),
                    _ => {}
                }
                e
            })
            .0
        };
        let shifted = phrase(2, 60, true);
        assert!(peak(&shifted[4 * BLOCK..30 * BLOCK]) > 0.0);
        assert_eq!(shifted, phrase(0, 62, true));
        assert_ne!(shifted, phrase(0, 62, false));
    }
}

#[test]
fn shifted_notes_outside_midi_or_filtered_by_the_master_are_silent() {
    let master = Arc::new(Master::default());
    master.a4.store(440.0_f64.to_bits(), Ordering::Relaxed);
    master.online.store(true, Ordering::Relaxed);
    master.filtered.store(62, Ordering::Relaxed);
    instruments_plugin::testing::use_external_tuning(master);
    for (shift, key, silent) in [
        (48, 100, true),
        (-48, 30, true),
        (2, 60, true),
        (2, 62, false),
    ] {
        let (audio, _) = render_shifted(20, shift, |b, _| match b {
            0 => events(&[&|e| {
                e.push(&ParamValueEvent::new(
                    0,
                    ClapId::new(10),
                    Pckn::match_all(),
                    1.0,
                ))
            }]),
            2 => events(&[&host_on(key, 0.8)]),
            _ => EventBuffer::new(),
        });
        assert_eq!(peak(&audio) == 0.0, silent);
    }
}
