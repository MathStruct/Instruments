//! The plugin's `process` allocates nothing (debug builds: `assert_no_alloc` aborts on any
//! allocation inside the closure), with the piano engine playing and publishing editor telemetry.

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use clack_host::events::Match;
use clack_host::events::event_types::{MidiEvent, NoteOffEvent, NoteOnEvent, ParamValueEvent};
use clack_host::prelude::*;
use instruments_piano::params::EDIT_LIMITS;

mod common;
use common::{HostAudio, Master, load};
use std::sync::Arc;
use std::sync::atomic::Ordering;

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: AllocDisabler = AllocDisabler;

const BLOCK: usize = 256;

#[test]
fn process_does_not_allocate() {
    process_without_allocating(None, false);
}

/// T-049: with an MTS-ESP master that filters a struck note and retunes while the chord rings.
#[test]
fn process_does_not_allocate_while_a_master_retunes_and_filters() {
    let master = Arc::new(Master::default());
    master.a4.store(442.0_f64.to_bits(), Ordering::Relaxed);
    master.online.store(true, Ordering::Relaxed);
    master.filtered.store(62, Ordering::Relaxed);
    instruments_plugin::testing::use_external_tuning(master.clone());
    process_without_allocating(Some(&master), false);
}

#[test]
fn string_edits_on_sounding_physical_chords_do_not_allocate() {
    struct PhysicalGuard;
    impl Drop for PhysicalGuard {
        fn drop(&mut self) {
            instruments_plugin::testing::use_physical_model(false);
        }
    }
    let _guard = PhysicalGuard;
    instruments_plugin::testing::use_physical_model(true);
    process_without_allocating(None, true);
}

/// T-030 D4: exporting and importing settings (file I/O, TOML, Scala, edits) runs on the main
/// thread while chords ring; the audio thread swaps the results in without allocating.
#[test]
fn exporting_and_importing_settings_while_chords_ring_does_not_allocate() {
    settings_io_without_allocating(false);
}

#[test]
fn exporting_and_importing_physical_settings_while_chords_ring_does_not_allocate() {
    struct PhysicalGuard;
    impl Drop for PhysicalGuard {
        fn drop(&mut self) {
            instruments_plugin::testing::use_physical_model(false);
        }
    }
    let _guard = PhysicalGuard;
    instruments_plugin::testing::use_physical_model(true);
    settings_io_without_allocating(true);
}

fn settings_io_without_allocating(physical: bool) {
    use instruments_params::{
        NoteRecord, ParamTable, PresetMetadata, Snapshot, StringRecord, TuningFiles,
    };
    use instruments_plugin::testing;

    struct TempDir(std::path::PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let dir = TempDir(std::env::temp_dir().join(format!(
        "instruments-t030-no-alloc-{}-{physical}-{:?}",
        std::process::id(),
        std::thread::current().id()
    )));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(&dir.0).unwrap();
    let exported = dir.0.join("exported.inpiano");
    let imported = dir.0.join("imported.inpiano");
    let metadata = PresetMetadata {
        name: "No alloc".into(),
        creator: "Spec".into(),
        description: String::new(),
    };
    // A preset that changes parameters, Scala tuning, note edits and (physical) string edits.
    let text = Snapshot {
        params: vec![(1, -3.0), (3, 415.0), (5, 2.0), (11, 2.0)],
        tuning: Some(TuningFiles {
            scl_name: "12tet.scl".into(),
            scl: "! 12tet.scl\n12-TET\n12\n100.\n200.\n300.\n400.\n500.\n600.\n700.\n800.\n900.\n1000.\n1100.\n2/1\n".into(),
            kbm_name: String::new(),
            kbm: String::new(),
        }),
        notes: vec![NoteRecord {
            midi: 64,
            field: 2,
            value: -4.0,
        }],
        strings: if physical {
            vec![StringRecord {
                midi: 60,
                string: 0,
                field: 1,
                value: 8.0,
            }]
        } else {
            Vec::new()
        },
        ..Snapshot::default()
    }
    .to_preset(
        instruments_piano::PRESET_FORMAT, EDIT_LIMITS,
        &metadata,
        ParamTable::new(&[]),
        testing::NOTE_FIELDS,
        testing::STRING_FIELDS,
    )
    .unwrap();
    std::fs::write(&imported, text).unwrap();

    let (_entry, mut plugin) = load();
    testing::edit_note_of_last_instance(60, instruments_piano::dsp::NoteField::Tune, 12.0);
    if physical {
        testing::edit_string_of_last_instance(
            60,
            1,
            instruments_piano::dsp::StringField::Detune,
            5.0,
        );
    }
    let config = PluginAudioConfiguration {
        sample_rate: 48_000.0,
        min_frames_count: 1,
        max_frames_count: BLOCK as u32,
    };
    let processor = plugin.activate(|_, _| HostAudio, config).unwrap();
    let mut processor = processor.start_processing().unwrap();

    let mut chord = EventBuffer::with_capacity(8);
    chord.push(&MidiEvent::new(0, 0, [0xB0, 64, 127]));
    for (i, key) in [36u16, 48, 60, 64, 67, 72].into_iter().enumerate() {
        chord.push(&NoteOnEvent::new(
            1 + i as u32 * 30,
            Pckn::new(0u16, 0u16, key, Match::All),
            0.7,
        ));
    }
    let empty = EventBuffer::new();
    let mut out = [vec![0f32; BLOCK], vec![0f32; BLOCK]];
    let mut output_events = EventBuffer::with_capacity(16);
    let mut out_ports = AudioPorts::with_capacity(2, 1);
    let inputs = InputAudioBuffers::empty();
    for b in 0..24 {
        // Off the audio thread, between blocks.
        match b {
            2 => testing::export_last_instance(&exported, &metadata).unwrap(),
            4 | 10 => {
                let path = if b == 4 { &imported } else { &exported };
                if b == 10 {
                    // re-export the imported settings and import them again
                    testing::export_last_instance(&exported, &metadata).unwrap();
                }
                testing::queue_import_last_instance(path).unwrap();
                plugin.call_on_main_thread_callback();
                let report = testing::take_last_import_report()
                    .expect("a report after on_main_thread")
                    .unwrap();
                assert_eq!(report.dropped_note_edits, 0);
                assert_eq!(report.dropped_string_edits, 0);
                // let the worker build the new set; the next blocks swap it in
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            _ => {}
        }
        let mut outputs = out_ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|b| b.as_mut_slice()),
            ),
            latency: 0,
        }]);
        let input = if b == 0 { &chord } else { &empty }.as_input();
        let mut output = output_events.as_output();
        assert_no_alloc(|| {
            processor
                .process(&inputs, &mut outputs, &input, &mut output, None, None)
                .unwrap();
        });
    }
    for channel in &out {
        assert!(channel.iter().any(|s| *s != 0.0), "the chord still sounds");
    }
    plugin.deactivate(processor.stop_processing());

    // The import reached the instance: the last export carries the imported settings.
    let (snapshot, _) = testing::read_preset_file(&exported).unwrap();
    assert!(
        snapshot.params.contains(&(3, 415.0)),
        "{:?}",
        snapshot.params
    );
    assert!(snapshot.tuning.is_some());
    assert_eq!(
        snapshot.notes,
        [NoteRecord {
            midi: 64,
            field: 2,
            value: -4.0
        }]
    );
}

fn process_without_allocating(master: Option<&Master>, physical: bool) {
    let (_entry, mut plugin) = load();
    let config = PluginAudioConfiguration {
        sample_rate: 96_000.0,
        min_frames_count: 1,
        max_frames_count: BLOCK as u32,
    };
    let processor = plugin.activate(|_, _| HostAudio, config).unwrap();
    let mut processor = processor.start_processing().unwrap();
    // T-046: notes from the editor, struck and released between blocks.
    let editor = instruments_plugin::testing::EditorKeys::of_last_instance();

    let mut events = EventBuffer::with_capacity(16);
    events.push(&MidiEvent::new(0, 0, [0xB0, 64, 127]));
    for (i, key) in [36u16, 48, 60, 64, 67, 72, 96].into_iter().enumerate() {
        events.push(&NoteOnEvent::new(
            1 + i as u32 * 30,
            Pckn::new(0u16, 0u16, key, Match::All),
            0.7,
        ));
    }
    // T-010: sostenuto and soft pedal down, sustain to half, then a strike under them
    events.push(&MidiEvent::new(195, 0, [0xB0, 66, 127]));
    events.push(&MidiEvent::new(196, 0, [0xB0, 67, 100]));
    events.push(&MidiEvent::new(197, 0, [0xB0, 64, 70]));
    events.push(&MidiEvent::new(200, 0, [0x90, 84, 90]));
    events.push(&ParamValueEvent::new(
        210,
        ClapId::new(1),
        Pckn::match_all(),
        -6.0,
    ));
    // Edit the velocity curve and tuning while the chord rings.
    for (id, value) in [
        (2, 2.0),
        (3, 445.0),
        (4, 100.0),
        (5, 1.0),
        (7, 3.0),
        (11, 2.0),
        (12, 0.5),
        (13, 1.5),
        (14, 40.0),
        (15, 60.0),
        (16, 6.0),
        (17, 200.0),
        (18, 175.0),
        (19, 50.0),
        (20, 4.),
        (29, 2.),
        (30, 1.),
    ] {
        events.push(&ParamValueEvent::new(
            215,
            ClapId::new(id),
            Pckn::match_all(),
            value,
        ));
    }
    events.push(&NoteOffEvent::new(
        220,
        Pckn::new(0u16, 0u16, 60u16, Match::All),
        0.0,
    ));
    events.push(&NoteOnEvent::new(
        230,
        Pckn::new(0u16, 0u16, 62u16, Match::All),
        0.3,
    ));
    let mut pedal_up = EventBuffer::with_capacity(2);
    pedal_up.push(&MidiEvent::new(0, 0, [0xB0, 64, 0]));
    pedal_up.push(&MidiEvent::new(1, 0, [0xB0, 121, 0]));
    let mut sweep = EventBuffer::with_capacity(3);
    for (sample, travel) in [(16, 25), (32, 55), (48, 36)] {
        sweep.push(&MidiEvent::new(sample, 0, [0xB0, 64, travel]));
    }
    let empty = EventBuffer::new();

    let mut out = [vec![0f32; BLOCK], vec![0f32; BLOCK]];
    let mut output_events = EventBuffer::with_capacity(16);
    let mut out_ports = AudioPorts::with_capacity(2, 1);
    let inputs = InputAudioBuffers::empty();
    for b in 0..30 {
        let mut outputs = out_ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|b| b.as_mut_slice()),
            ),
            latency: 0,
        }]);
        // T-047: note edits change while the chord rings; the worker rebuilds, the audio thread
        // swaps.
        if b == 1 || b == 8 {
            if physical {
                instruments_plugin::testing::edit_string_of_last_instance(
                    64,
                    1,
                    instruments_piano::dsp::StringField::Detune,
                    b as f32,
                );
            }
            use instruments_piano::dsp::NoteField;
            instruments_plugin::testing::edit_note_of_last_instance(60, NoteField::Tune, b as f32);
            instruments_plugin::testing::edit_note_of_last_instance(64, NoteField::Contact, 1.5);
        }
        if b == 1 || b == 8 || (master.is_some() && b % 5 == 0) {
            if let Some(master) = master {
                let a4 = 430.0 + b as f64;
                master.a4.store(a4.to_bits(), Ordering::Relaxed);
            }
            // Outside the checked region: give the worker time to build the new set, so the
            // next blocks swap it in under `assert_no_alloc`.
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        if matches!(b, 10 | 16) {
            use clack_extensions::render::{PluginRender, RenderMode};
            let handle = plugin.plugin_handle();
            let extension = handle.get_extension::<PluginRender>().unwrap();
            extension
                .set(
                    &handle,
                    if b == 10 {
                        RenderMode::Offline
                    } else {
                        RenderMode::Realtime
                    },
                )
                .unwrap();
        }
        if b == 5 {
            common::set_transpose(&mut plugin, 2);
        }
        // Publish the chord with the pedal down in the first block and up in the second.
        let input = match b {
            0 | 5 => &events,
            1 => &pedal_up,
            12 => &sweep,
            _ => &empty,
        };
        match b {
            0 => editor.press(60, 100), // also held by the host
            2 => {
                editor.press(50, 80);
                editor.press(62, 90); // filtered by the master, if any
            }
            3 => editor.release(60),
            4 => {
                editor.press(55, 70);
                editor.release(55); // a tap within one block
            }
            6 => editor.release(50),
            28 => editor.press(57, 100), // re-strike after the final layout fade
            _ => {}
        }
        let input = input.as_input();
        let mut output = output_events.as_output();
        assert_no_alloc(|| {
            processor
                .process(&inputs, &mut outputs, &input, &mut output, None, None)
                .unwrap();
        });
    }
    for channel in out {
        assert!(
            channel.iter().any(|s| *s != 0.0),
            "both metered channels sound"
        );
    }
    plugin.deactivate(processor.stop_processing());
}

#[test]
fn mapped_midi_learn_and_table_swap_do_not_allocate() {
    use clack_host::events::spaces::CoreEventSpace;
    use instruments_params::midi_map::{Mapping, Source};
    use instruments_plugin::testing::MidiControls;

    let (_entry, mut plugin) = load();
    let controls = MidiControls::of_last_instance();
    controls.set_project_override(true);
    controls.set(1, Mapping::new(Source::Cc(11), 0));
    let config = PluginAudioConfiguration {
        sample_rate: 48_000.0,
        min_frames_count: 1,
        max_frames_count: BLOCK as u32,
    };
    let processor = plugin.activate(|_, _| HostAudio, config).unwrap();
    let mut processor = processor.start_processing().unwrap();
    let mut out_ports = AudioPorts::with_capacity(2, 1);
    let mut out = [[0f32; BLOCK]; 2];
    let mut events = EventBuffer::with_capacity(4);
    let mut output = EventBuffer::with_capacity(4);
    for (number, expected) in [(11, 6.0), (13, -60.0), (12, -60.0)] {
        if number == 13 {
            controls.learn(1);
            // More writes than the swap ring can hold before the next process block.
            for cc in [10, 13, 12] {
                controls.set(1, Mapping::new(Source::Cc(cc), 0));
                plugin.call_on_main_thread_callback();
            }
        } else if number == 12 {
            // Retire the earlier tables and publish the deferred last edit.
            plugin.call_on_main_thread_callback();
        }
        let mut buffers = out_ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(out.iter_mut().map(|b| &mut b[..])),
            latency: 0,
        }]);
        events.clear();
        output.clear();
        events.push(&MidiEvent::new(
            0,
            0,
            [0xb0, number, if number == 11 { 127 } else { 0 }],
        ));
        assert_no_alloc(|| {
            processor
                .process(
                    &InputAudioBuffers::empty(),
                    &mut buffers,
                    &events.as_input(),
                    &mut output.as_output(),
                    None,
                    None,
                )
                .unwrap();
        });
        let Some(CoreEventSpace::ParamValue(event)) = output.get(0).unwrap().as_core_event() else {
            panic!("expected mapped gain");
        };
        assert_eq!(event.value(), expected);
    }
    assert_eq!(controls.poll_learn(), Some((Source::Cc(13), 0)));
    plugin.deactivate(processor.stop_processing());
}

#[test]
fn live_model_install_and_timed_blocks_do_not_allocate() {
    let (_entry, mut plugin) = load();
    let target = common::install_physical();
    let manager = instruments_plugin::testing::last_manager();
    let processor = plugin
        .activate(
            |_, _| HostAudio,
            PluginAudioConfiguration {
                sample_rate: 48000.,
                min_frames_count: 1,
                max_frames_count: BLOCK as u32,
            },
        )
        .unwrap();
    let mut processor = processor.start_processing().unwrap();
    let mut chord = EventBuffer::with_capacity(2);
    chord.push(&MidiEvent::new(0, 0, [0x90, 60, 100]));
    let empty = EventBuffer::new();
    let mut out = [[0f32; BLOCK]; 2];
    let mut events = EventBuffer::with_capacity(16);
    let mut ports = AudioPorts::with_capacity(2, 1);
    let inputs = InputAudioBuffers::empty();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    for i in 0.. {
        if i == 1 {
            manager.request_switch(&target.key).unwrap();
        }
        let mut outputs = ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|b| b.as_mut_slice()),
            ),
            latency: 0,
        }]);
        let input = if i == 0 { &chord } else { &empty }.as_input();
        let mut output = events.as_output();
        assert_no_alloc(|| {
            processor
                .process(&inputs, &mut outputs, &input, &mut output, None, None)
                .unwrap();
        });
        if manager.active_entry().key == target.key {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{:?}",
            manager.status()
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    plugin.deactivate(processor.stop_processing());
}
