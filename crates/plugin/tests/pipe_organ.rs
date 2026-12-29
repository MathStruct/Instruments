//! The organ through clack's host side: three keyboards on three MIDI channels, the expression
//! pedal and the project state, with an audio thread that never allocates.

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use clack_extensions::params::PluginParams;
use clack_extensions::state::PluginState;
use clack_host::events::event_types::{MidiEvent, ParamValueEvent};
use clack_host::prelude::*;
use instruments_params::midi_map::{Mapping, Source};
use instruments_pipe_organ::params::{EXPRESSION, FIRST_STOP, PARAMETERS, ROOM, STOPS};
use instruments_plugin::testing::MidiControls;

mod common;
use common::{Host, HostAudio, load_at};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: AllocDisabler = AllocDisabler;

const BLOCK: usize = 128;
const RATE: f64 = 48_000.0;

fn load() -> (PluginEntry, PluginInstance<Host>) {
    load_at(
        1,
        "org.mathstruct.instruments.pipe-organ",
        "Instruments Pipe Organ",
    )
}

fn id(index: usize) -> ClapId {
    ClapId::new(PARAMETERS.entries()[index].id)
}

/// Only these stops, without the room.
fn registration(stops: &[&str]) -> EventBuffer {
    let mut events = EventBuffer::with_capacity(64);
    let mut set = |index, on: bool| {
        events.push(&ParamValueEvent::new(
            0,
            id(index),
            Pckn::match_all(),
            f64::from(u8::from(on)),
        ));
    };
    for (i, stop) in STOPS.iter().enumerate() {
        set(FIRST_STOP + i, stops.contains(&stop.rank));
    }
    set(ROOM, false);
    events
}

fn midi(messages: &[[u8; 3]]) -> EventBuffer {
    let mut events = EventBuffer::with_capacity(8);
    for &message in messages {
        events.push(&MidiEvent::new(0, 0, message));
    }
    events
}

/// Plays `events`, then `seconds`; returns the RMS level of the last quarter of the output.
fn run(
    processor: &mut StartedPluginAudioProcessor<Host>,
    events: &EventBuffer,
    seconds: f64,
) -> f64 {
    let blocks = (seconds * RATE / BLOCK as f64).ceil() as usize;
    let empty = EventBuffer::new();
    let mut ports = AudioPorts::with_capacity(2, 1);
    let mut out = [[0f32; BLOCK]; 2];
    let mut back = EventBuffer::with_capacity(64);
    let (mut sum, mut count) = (0.0, 0);
    for block in 0..blocks {
        let mut outputs = ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(out.iter_mut().map(|b| &mut b[..])),
            latency: 0,
        }]);
        back.clear();
        let input = if block == 0 { events } else { &empty };
        assert_no_alloc(|| {
            processor
                .process(
                    &InputAudioBuffers::empty(),
                    &mut outputs,
                    &input.as_input(),
                    &mut back.as_output(),
                    None,
                    None,
                )
                .unwrap();
        });
        if block >= blocks * 3 / 4 {
            sum += out.iter().flatten().map(|x| f64::from(x * x)).sum::<f64>();
            count += 2 * BLOCK;
        }
    }
    (sum / count as f64).sqrt()
}

fn start(plugin: &mut PluginInstance<Host>) -> StartedPluginAudioProcessor<Host> {
    let config = PluginAudioConfiguration {
        sample_rate: RATE,
        min_frames_count: 1,
        max_frames_count: BLOCK as u32,
    };
    let processor = plugin.activate(|_, _| HostAudio, config).unwrap();
    processor.start_processing().unwrap()
}

/// Channel 1 plays the Great, 2 the Swell, 3 the Pedal and any other the Great: with one stop
/// drawn, only its keyboard speaks. The same key on two channels ends separately.
#[test]
fn midi_channels_play_the_three_keyboards() {
    for (stop, speaking) in [
        ("great_principal_8", [true, false, false, true]),
        ("swell_flute_8", [false, true, false, false]),
        ("pedal_octave_8", [false, false, true, false]),
    ] {
        let (_entry, mut plugin) = load();
        let mut processor = start(&mut plugin);
        run(&mut processor, &registration(&[stop]), 0.05);
        for (channel, speaks) in [0u8, 1, 2, 9].into_iter().zip(speaking) {
            let level = run(&mut processor, &midi(&[[0x90 | channel, 60, 100]]), 0.8);
            assert_eq!(level > 1e-3, speaks, "{stop}, channel {channel}: {level}");
            let other = if channel == 0 { 1 } else { 0 };
            let level = run(&mut processor, &midi(&[[0x80 | other, 60, 0]]), 0.2);
            assert_eq!(level > 1e-3, speaks, "{stop}, channel {channel}: {level}");
            run(&mut processor, &midi(&[[0x80 | channel, 60, 0]]), 1.5);
        }
        plugin.deactivate(processor.stop_processing());
    }
}

/// MIDI controller 11 moves the swell box on any channel, until the player maps it elsewhere.
#[test]
fn the_expression_pedal_moves_the_swell_box_unless_mapped() {
    let (_entry, mut plugin) = load();
    let controls = MidiControls::of_last_instance();
    controls.set_project_override(true);
    let mut processor = start(&mut plugin);
    run(&mut processor, &registration(&["swell_flute_8"]), 0.05);
    let open = run(
        &mut processor,
        &midi(&[[0xb4, 11, 127], [0x91, 60, 100]]),
        1.0,
    );
    let closed = run(&mut processor, &midi(&[[0xb0, 11, 0]]), 1.0);
    assert!(closed < 0.6 * open, "{closed} {open}");

    let gain = PARAMETERS.entries()[0].id;
    controls.set(gain, Mapping::new(Source::Cc(11), 0));
    plugin.call_on_main_thread_callback();
    run(&mut processor, &midi(&[[0xb0, 11, 127]]), 0.1);
    plugin.deactivate(processor.stop_processing());
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    let value = |index| params.get_value(&handle, id(index)).unwrap();
    assert_eq!(value(0), 6.0);
    assert_eq!(value(EXPRESSION), 0.0);
}

#[test]
fn the_registration_is_saved_with_the_project() {
    let (_entry, mut plugin) = load();
    let mut processor = start(&mut plugin);
    run(&mut processor, &registration(&["swell_oboe_8"]), 0.05);
    plugin.deactivate(processor.stop_processing());
    let mut saved = Vec::new();
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    state.save(&handle, &mut saved).unwrap();

    let (_entry, mut other) = load();
    let handle = other.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    state.load(&handle, &mut saved.as_slice()).unwrap();
    let handle = other.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    for (i, stop) in STOPS.iter().enumerate() {
        let on = params.get_value(&handle, id(FIRST_STOP + i)).unwrap();
        assert_eq!(on == 1.0, stop.rank == "swell_oboe_8", "{}", stop.rank);
    }
}
