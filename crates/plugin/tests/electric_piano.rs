//! The electric piano through clack's host side (E-013): it is in the bundle, sounds from MIDI
//! without allocating on the audio thread, changes its model by a preset while it plays, and the
//! project keeps model and settings.

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use clack_extensions::latency::PluginLatency;
use clack_extensions::params::PluginParams;
use clack_extensions::preset_discovery::{PluginPresetLoad, preset_data::Location};
use clack_extensions::state::PluginState;
use clack_host::events::event_types::{MidiEvent, ParamValueEvent};
use clack_host::prelude::*;
use instruments_electric_piano::params::{A4, GAIN, PARAMETERS};

mod common;
use common::{Host, HostAudio, load_at};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: AllocDisabler = AllocDisabler;

const BLOCK: usize = 128;
const RATE: f64 = 48_000.0;

fn load() -> (PluginEntry, PluginInstance<Host>) {
    load_at(
        5,
        "org.mathstruct.instruments.electric-piano",
        "Instruments Electric Piano",
    )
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

/// Plays `messages`, then `seconds`; returns the peak of the last quarter of the output.
fn run(
    processor: &mut StartedPluginAudioProcessor<Host>,
    messages: &[[u8; 3]],
    seconds: f64,
) -> f32 {
    let mut events = EventBuffer::with_capacity(16);
    for &message in messages {
        events.push(&MidiEvent::new(0, 0, message));
    }
    process(processor, &events, seconds)
}

fn process(
    processor: &mut StartedPluginAudioProcessor<Host>,
    events: &EventBuffer,
    seconds: f64,
) -> f32 {
    let blocks = (seconds * RATE / BLOCK as f64).ceil() as usize;
    let empty = EventBuffer::new();
    let mut ports = AudioPorts::with_capacity(2, 1);
    let mut out = [[0f32; BLOCK]; 2];
    let mut back = EventBuffer::with_capacity(64);
    let mut peak = 0f32;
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
            peak = out.iter().flatten().fold(peak, |m, x| m.max(x.abs()));
        }
    }
    peak
}

/// Loads a preset file of the user's that names the model `name`.
fn preset(plugin: &mut PluginInstance<Host>, name: &str) {
    let file = format!(
        "instruments-e013-{}-{name}.inelectricpiano",
        std::process::id()
    );
    let path = std::env::temp_dir().join(file);
    let text = format!(
        "format = \"instruments-electric-piano-preset\"\nformat_version = 1\n\n\
         [preset]\nname = \"{name}\"\ncreator = \"\"\ndescription = \"\"\n\n\
         [model]\nname = \"{name}\"\nversion = \"2026-12-26\"\n\n[params]\n"
    );
    std::fs::write(&path, text).unwrap();
    let handle = plugin.plugin_handle();
    let presets = handle.get_extension::<PluginPresetLoad>().unwrap();
    let place = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
    let loaded = presets.load_from_location(&handle, Location::File { path: &place }, None);
    std::fs::remove_file(&path).unwrap();
    loaded.unwrap();
}

fn value(plugin: &mut PluginInstance<Host>, index: usize) -> f64 {
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    let id = ClapId::new(PARAMETERS.entries()[index].id);
    params.get_value(&handle, id).unwrap()
}

fn save(plugin: &mut PluginInstance<Host>) -> Vec<u8> {
    let mut saved = Vec::new();
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    state.save(&handle, &mut saved).unwrap();
    saved
}

const LOWEST_TINE: u8 = 28;

#[test]
fn it_plays_with_the_pedal_and_reports_its_latency() {
    let (_entry, mut plugin) = load();
    let mut processor = start(&mut plugin);
    let handle = plugin.plugin_handle();
    let latency = handle.get_extension::<PluginLatency>().unwrap();
    assert_eq!(latency.get(&handle), 7);
    assert_eq!(run(&mut processor, &[], 0.1), 0.0);
    let sound = run(&mut processor, &[[0x90, 60, 100]], 0.4);
    assert!(sound > 1e-2, "{sound}");
    // the pedal holds the note, and lets it go
    let held = run(&mut processor, &[[0xb0, 64, 127], [0x80, 60, 0]], 0.4);
    assert!(held > 0.3 * sound, "{held} of {sound}");
    let released = run(&mut processor, &[[0xb0, 64, 0]], 1.0);
    assert!(released < 1e-3 * sound, "{released} of {sound}");
    plugin.deactivate(processor.stop_processing());
}

/// Loading a preset of the user's changes the model while the plugin runs; a project keeps it.
#[test]
fn presets_change_the_model_and_the_project_keeps_it() {
    let (_entry, mut plugin) = load();
    let mut processor = start(&mut plugin);
    let low = [[0x90, LOWEST_TINE, 100]];
    assert!(run(&mut processor, &low, 0.3) > 1e-3, "the tines have it");
    preset(&mut plugin, "reed-piano-published");
    // The model is prepared off the audio thread and faded in.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while run(&mut processor, &low, 0.1) > 1e-6 {
        assert!(std::time::Instant::now() < until, "the reeds do not come");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(run(&mut processor, &[[0x90, 60, 100]], 0.3) > 1e-3);

    let mut events = EventBuffer::with_capacity(4);
    for (index, value) in [(GAIN, -7.0), (A4, 442.0)] {
        let id = ClapId::new(PARAMETERS.entries()[index].id);
        events.push(&ParamValueEvent::new(0, id, Pckn::match_all(), value));
    }
    process(&mut processor, &events, 0.05);
    plugin.deactivate(processor.stop_processing());

    let saved = save(&mut plugin);
    let (_other_entry, mut other) = load();
    let handle = other.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    state.load(&handle, &mut saved.as_slice()).unwrap();
    assert_eq!(
        (value(&mut other, GAIN), value(&mut other, A4)),
        (-7.0, 442.0)
    );
    let mut processor = start(&mut other);
    assert_eq!(run(&mut processor, &low, 0.3), 0.0, "the reeds lack it");
    assert!(run(&mut processor, &[[0x90, 60, 100]], 0.3) > 1e-3);
    other.deactivate(processor.stop_processing());
    assert_eq!(save(&mut other), saved);

    preset(&mut other, "tine-piano-published");
    let mut processor = start(&mut other);
    assert!(run(&mut processor, &low, 0.3) > 1e-3, "back to the tines");
    other.deactivate(processor.stop_processing());
}

/// The factory presets named after a piano bring it, unlike those of the other instruments;
/// *Default* leaves the one that plays. The project keeps the choice.
#[test]
fn factory_presets_choose_between_the_tine_pianos() {
    let (_entry, mut plugin) = load();
    let model = |plugin: &mut PluginInstance<Host>| {
        let saved = String::from_utf8_lossy(&save(plugin)).into_owned();
        let known = [
            "tine-piano-published",
            "tine-piano-fitted",
            "reed-piano-published",
        ];
        let found: Vec<_> = known.into_iter().filter(|n| saved.contains(n)).collect();
        assert_eq!(found.len(), 1, "{found:?}");
        found[0]
    };
    preset(&mut plugin, "reed-piano-published");
    for (key, expected) in [
        (c"default", "reed-piano-published"),
        (c"warm-tine-piano", "tine-piano-fitted"),
        (c"default", "tine-piano-fitted"),
        (c"bright-tine-piano", "tine-piano-published"),
    ] {
        let handle = plugin.plugin_handle();
        let presets = handle.get_extension::<PluginPresetLoad>().unwrap();
        presets
            .load_from_location(&handle, Location::Plugin, Some(key))
            .unwrap();
        assert_eq!(model(&mut plugin), expected, "{key:?}");
    }
    let mut processor = start(&mut plugin);
    assert!(run(&mut processor, &[[0x90, LOWEST_TINE, 100]], 0.3) > 1e-3);
    plugin.deactivate(processor.stop_processing());
}
