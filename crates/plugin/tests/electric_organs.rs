//! The tonewheel organ and the combo organs through clack's host side (T-133): each is in the
//! bundle, sounds from MIDI without allocating on the audio thread, follows the modulation wheel
//! and the expression pedal, falls silent and keeps its settings with the project.

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use clack_extensions::params::PluginParams;
use clack_extensions::state::PluginState;
use clack_host::events::event_types::{MidiEvent, ParamValueEvent};
use clack_host::prelude::*;
use instruments_combo_organ::instrument::{DrawbarCombo, TabCombo};
use instruments_instrument::Instrument;
use instruments_tonewheel_organ::Tonewheel;

mod common;
use common::{Host, HostAudio, load_at};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: AllocDisabler = AllocDisabler;

const BLOCK: usize = 128;
const RATE: f64 = 48_000.0;

fn start(plugin: &mut PluginInstance<Host>) -> StartedPluginAudioProcessor<Host> {
    let config = PluginAudioConfiguration {
        sample_rate: RATE,
        min_frames_count: 1,
        max_frames_count: BLOCK as u32,
    };
    let processor = plugin.activate(|_, _| HostAudio, config).unwrap();
    processor.start_processing().unwrap()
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
    let mut back = EventBuffer::with_capacity(256);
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
        assert!(
            out.iter()
                .flatten()
                .all(|x| x.is_finite() && x.abs() <= 1.0)
        );
        if block >= blocks * 3 / 4 {
            sum += out.iter().flatten().map(|x| f64::from(x * x)).sum::<f64>();
            count += 2 * BLOCK;
        }
    }
    (sum / count as f64).sqrt()
}

fn midi(message: [u8; 3]) -> EventBuffer {
    let mut events = EventBuffer::with_capacity(4);
    events.push(&MidiEvent::new(0, 0, message));
    events
}

fn check<I: Instrument>(index: u32) {
    let id = format!("org.mathstruct.instruments.{}", I::INFO.id);
    let name = format!("Instruments {}", I::INFO.name);
    let load = || load_at(index, &id, &name);
    let (_entry, mut plugin) = load();
    let mut processor = start(&mut plugin);
    let quiet = run(&mut processor, &EventBuffer::new(), 0.5);
    let loud = run(&mut processor, &midi([0x90, 60, 100]), 0.5);
    assert!(
        loud > 1e-3 && loud > 10.0 * quiet,
        "{name}: {loud} over {quiet}"
    );
    let expression = I::EXPRESSION.expect("an expression pedal");
    let soft = run(&mut processor, &midi([0xb0, 11, 0]), 0.5);
    assert!(soft < 0.7 * loud, "{name}, pedal closed: {soft} of {loud}");
    run(&mut processor, &midi([0xb0, 11, 127]), 0.2);
    if I::MODULATION.is_some() {
        run(&mut processor, &midi([0xb0, 1, 127]), 0.1);
    }
    run(&mut processor, &midi([0x80, 60, 0]), 4.0);
    let after = run(&mut processor, &EventBuffer::new(), 0.5);
    assert!(after < 0.05 * loud, "{name}, released: {after} of {loud}");
    // the project keeps a moved parameter
    let gain = ClapId::new(I::PARAMETERS.entries()[I::GAIN].id);
    let mut events = EventBuffer::with_capacity(4);
    events.push(&ParamValueEvent::new(0, gain, Pckn::match_all(), -7.0));
    run(&mut processor, &events, 0.05);
    plugin.deactivate(processor.stop_processing());

    let value = |plugin: &mut PluginInstance<Host>, index: usize| {
        let handle = plugin.plugin_handle();
        let params = handle.get_extension::<PluginParams>().unwrap();
        let entry = &I::PARAMETERS.entries()[index];
        let value = params.get_value(&handle, ClapId::new(entry.id)).unwrap();
        (value, params)
    };
    if let Some(modulation) = I::MODULATION {
        let (moved, _) = value(&mut plugin, modulation);
        let (_fresh_entry, mut fresh) = load();
        assert_ne!(moved, value(&mut fresh, modulation).0, "{name}: wheel");
    }
    let mut saved = Vec::new();
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    state.save(&handle, &mut saved).unwrap();
    let (_entry, mut other) = load();
    let handle = other.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    state.load(&handle, &mut saved.as_slice()).unwrap();
    for index in [I::GAIN, expression] {
        assert_eq!(value(&mut plugin, index).0, value(&mut other, index).0);
    }
    assert_eq!(value(&mut other, I::GAIN).0, -7.0);
}

#[test]
fn tonewheel_organ() {
    check::<Tonewheel>(2);
}

#[test]
fn drawbar_combo_organ() {
    check::<DrawbarCombo>(3);
}

#[test]
fn tab_combo_organ() {
    check::<TabCombo>(4);
}
