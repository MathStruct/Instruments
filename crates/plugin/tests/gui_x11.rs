//! GUI smoke test on X11: opens the editor the way a CLAP host does — `create` for embedded X11,
//! `set_parent` with a window we own, `show` — then checks that the editor became a child of that
//! window and drew something, and that `destroy` removes it.
//!
//! Needs an X server with OpenGL, so it is ignored by default. Run it with
//! `scripts/gui-smoke-test.sh` (starts Xvfb with Mesa), or on a desktop with
//! `cargo test -p instruments-plugin --test gui_x11 -- --ignored`.
//! If `GUI_SMOKE_PPM` is set, the sounding chord is captured as a PPM image.
//! Use `GUI_SMOKE_THEME=light|dark` to select the project theme, and optionally
//! `GUI_SMOKE_SCALE=1|1.5|2` to set the CLAP scale (on Xvfb). `GUI_SMOKE_SIZE=WxH` (logical
//! points) resizes the open editor through `set_size` before the capture (T-045).
//! After the capture, a pointer press on a white key of the editor's keyboard must make the
//! plugin sound with no host notes, and the release must let it go (T-046).
//! `GUI_SMOKE_TAB=edit` opens the editor on Edit (the click then only selects: silence), and
//! `GUI_SMOKE_ZOOM=0|1|2` zooms its keyboard (all keys, four octaves, two).
//! `GUI_SMOKE_PEDALS=half` plays the chord with the sustain half down and the sostenuto and soft
//! pedals down (T-010).
//! `GUI_SMOKE_VIEW=presets` opens the editor on the Presets overlay (T-030) with two sample
//! user presets in a temporary preset directory.

#![cfg(target_os = "linux")]

mod common;

use instruments_piano::params::EDIT_LIMITS;
use std::time::{Duration, Instant};

use clack_extensions::gui::{GuiApiType, GuiConfiguration, PluginGui, Window};
use clack_extensions::state::PluginState;
use clack_host::events::event_types::{MidiEvent, NoteOffEvent, NoteOnEvent};
use clack_host::prelude::*;
use clack_host::process::StartedPluginAudioProcessor;
use common::{Host, HostAudio, load};
use instruments_params::{ParamTable, PresetMetadata, Snapshot, Theme};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    ButtonPressEvent, ButtonReleaseEvent, ConnectionExt, CreateWindowAux, EventMask, ImageFormat,
    KeyButMask, MapState, MotionNotifyEvent, WindowClass,
};

#[test]
#[ignore = "needs an X server with OpenGL; run scripts/gui-smoke-test.sh"]
fn editor_embeds_in_a_parent_window_and_draws() {
    let theme = match std::env::var("GUI_SMOKE_THEME").as_deref() {
        Ok("light") => Theme::Light,
        Ok("dark") => Theme::Dark,
        Ok("system") | Err(std::env::VarError::NotPresent) => Theme::System,
        _ => panic!("GUI_SMOKE_THEME must be system, light or dark"),
    };
    let scale = match std::env::var("GUI_SMOKE_SCALE").as_deref() {
        Ok("1") | Err(std::env::VarError::NotPresent) => 1.0,
        Ok("1.5") => 1.5,
        Ok("2") => 2.0,
        _ => panic!("GUI_SMOKE_SCALE must be 1, 1.5 or 2"),
    };
    let logical = match std::env::var("GUI_SMOKE_SIZE") {
        Err(std::env::VarError::NotPresent) => None,
        Ok(text) => {
            let (width, height) = text.split_once('x').expect("GUI_SMOKE_SIZE must be WxH");
            Some((
                width.parse::<f64>().expect("width"),
                height.parse::<f64>().expect("height"),
            ))
        }
        Err(error) => panic!("GUI_SMOKE_SIZE: {error}"),
    };
    let physical = |(width, height): (f64, f64)| ((width * scale) as u16, (height * scale) as u16);
    let initial_size = physical((720.0, 400.0));
    let expected_size = logical.map_or(initial_size, physical);
    let (conn, screen_num) = x11rb::connect(None).expect("X server (DISPLAY)");
    let screen = &conn.setup().roots[screen_num];
    let parent = conn.generate_id().unwrap();
    conn.create_window(
        screen.root_depth,
        parent,
        screen.root,
        0,
        0,
        expected_size.0.max(initial_size.0),
        expected_size.1.max(initial_size.1),
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().background_pixel(screen.black_pixel),
    )
    .unwrap();
    conn.map_window(parent).unwrap();
    conn.flush().unwrap();

    let edit = match std::env::var("GUI_SMOKE_TAB").as_deref() {
        Err(_) | Ok("play") => false,
        Ok("edit") => true,
        _ => panic!("GUI_SMOKE_TAB must be play or edit"),
    };
    let zoom = std::env::var("GUI_SMOKE_ZOOM").map_or(0, |zoom| {
        zoom.parse::<u8>()
            .ok()
            .filter(|zoom| *zoom <= 2)
            .expect("GUI_SMOKE_ZOOM must be 0, 1 or 2")
    });
    instruments_plugin::testing::open_editor_on(edit, zoom);
    // T-030: the Presets overlay with two sample user presets in a temporary directory.
    let _presets_view_guard = match std::env::var("GUI_SMOKE_VIEW").as_deref() {
        Err(std::env::VarError::NotPresent) => None,
        Ok("presets") => {
            let dir = std::env::temp_dir()
                .join(format!("instruments-gui-presets-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            for (name, a4) in [("Concert Grand", 440.0), ("Baroque Soft", 415.0)] {
                let text = Snapshot {
                    params: vec![(3, a4)],
                    ..Snapshot::default()
                }
                .to_preset(
                    instruments_piano::PRESET_FORMAT,
                    EDIT_LIMITS,
                    &PresetMetadata {
                        name: name.into(),
                        creator: "GUI smoke test".into(),
                        description: String::new(),
                    },
                    ParamTable::new(&[]),
                    instruments_plugin::testing::NOTE_FIELDS,
                    instruments_plugin::testing::STRING_FIELDS,
                )
                .unwrap();
                std::fs::write(
                    dir.join(format!("{}.inpiano", name.to_lowercase().replace(' ', "-"))),
                    text,
                )
                .unwrap();
            }
            instruments_plugin::testing::use_preset_dir(Some(dir.clone()));
            instruments_plugin::testing::open_editor_presets(true);
            Some(PresetsViewGuard(dir))
        }
        _ => panic!("GUI_SMOKE_VIEW must be presets"),
    };
    let physical_model = match std::env::var("GUI_SMOKE_MODEL").as_deref() {
        Err(_) | Ok("measured") => false,
        Ok("physical") => true,
        _ => panic!("GUI_SMOKE_MODEL must be measured or physical"),
    };
    let scope = match std::env::var("GUI_SMOKE_SCOPE").as_deref() {
        Err(_) | Ok("note") => 1,
        Ok("instrument") => 0,
        Ok("string") => 2,
        _ => panic!("GUI_SMOKE_SCOPE must be instrument, note or string"),
    };
    struct PhysicalGuard;
    impl Drop for PhysicalGuard {
        fn drop(&mut self) {
            instruments_plugin::testing::use_physical_model(false);
            instruments_plugin::testing::open_editor_scope(1);
        }
    }
    let _guard = PhysicalGuard;
    instruments_plugin::testing::use_physical_model(physical_model);
    instruments_plugin::testing::open_editor_scope(scope);
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let state = handle
        .get_extension::<PluginState>()
        .expect("state extension");
    let bytes = Snapshot {
        transpose: 0,
        midi: None,
        params: Vec::new(),
        model: None,
        theme,
        editor_size: None,
        tuning: None,
        // T-047: on Edit, C4 (selected) and E4 carry note edits for the captures
        strings: if physical_model && scope == 2 {
            [(60, 0, 1, 2.0), (60, 1, 4, 1.3), (29, 1, 2, 1.5)]
                .map(
                    |(midi, string, field, value)| instruments_params::StringRecord {
                        midi,
                        string,
                        field,
                        value,
                    },
                )
                .to_vec()
        } else {
            Vec::new()
        },
        notes: if edit {
            [(60, 1, 4.0), (60, 2, -3.0), (60, 3, 1.5), (64, 5, 2.0)]
                .map(|(midi, field, value)| instruments_params::NoteRecord { midi, field, value })
                .to_vec()
        } else {
            Vec::new()
        },
    }
    .to_state(EDIT_LIMITS)
    .unwrap();
    state
        .load(&handle, &mut bytes.as_slice())
        .expect("load editor theme");
    let gui = handle.get_extension::<PluginGui>().expect("gui extension");
    let config = GuiConfiguration {
        api_type: GuiApiType::X11,
        is_floating: false,
    };
    assert!(gui.is_api_supported(&handle, config));
    assert!(!gui.is_api_supported(
        &handle,
        GuiConfiguration {
            api_type: GuiApiType::X11,
            is_floating: true
        }
    ));
    gui.create(&handle, config).expect("create");
    gui.set_scale(&handle, scale).expect("set scale");
    let size = gui.get_size(&handle).expect("size");
    assert_eq!(
        (size.width, size.height),
        (u32::from(initial_size.0), u32::from(initial_size.1))
    );
    assert!(gui.can_resize(&handle));

    // SAFETY: `parent` is a live X11 window we created and keep alive until after `destroy`.
    unsafe { gui.set_parent(&handle, Window::from_x11_handle(parent as _)) }.expect("set_parent");
    gui.show(&handle).expect("show");

    let child = wait_for(Duration::from_secs(5), || {
        let tree = conn.query_tree(parent).ok()?.reply().ok()?;
        tree.children.first().copied()
    })
    .expect("the editor window must become a child of the host's window");

    if expected_size != initial_size {
        // Resize the open editor as a host does after the user dragged its frame.
        let size = clack_extensions::gui::GuiSize {
            width: u32::from(expected_size.0),
            height: u32::from(expected_size.1),
        };
        let adjusted = gui.adjust_size(&handle, size).expect("adjust_size");
        assert_eq!((adjusted.width, adjusted.height), (size.width, size.height));
        gui.set_size(&handle, adjusted).expect("set_size");
        let resized = wait_for(Duration::from_secs(5), || {
            let geometry = conn.get_geometry(child).ok()?.reply().ok()?;
            ((geometry.width, geometry.height) == expected_size).then_some(())
        });
        assert!(resized.is_some(), "set_size must resize the editor window");
        let size = gui.get_size(&handle).expect("size");
        assert_eq!(
            (size.width, size.height),
            (u32::from(expected_size.0), u32::from(expected_size.1))
        );
    }

    // Check that the editor is drawable while the host is processing a chord.
    let resized_at = Instant::now();
    let processor = play_chord(&mut plugin);
    // After a resize the first frame at the new size can come late (debug build, software
    // OpenGL on Xvfb: ~0.5 s): wait until the right edge, outside the old size, is drawn.
    let drawn = wait_for(Duration::from_secs(5), || {
        let (width, height) = expected_size;
        let pixel = conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                child,
                width as i16 - 4,
                height as i16 / 2,
                1,
                1,
                !0,
            )
            .ok()?
            .reply()
            .ok()?;
        (pixel.data[..3] != [0, 0, 0]).then_some(())
    });
    assert!(drawn.is_some(), "the editor must draw at its new size");
    // The keyboard's white keys must be drawn (software OpenGL at scale 2 draws a frame in a
    // few hundred milliseconds): a pure white pixel low in the window, near the middle.
    let keys_drawn = wait_for(Duration::from_secs(5), || {
        let (width, height) = expected_size;
        let row = conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                child,
                0,
                height as i16 - (60.0 * scale) as i16,
                width,
                1,
                !0,
            )
            .ok()?
            .reply()
            .ok()?;
        row.data
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[..3] == [0xff; 3])
            .then_some(())
    });
    assert!(keys_drawn.is_some(), "the keyboard is drawn");
    if std::env::var_os("GUI_SMOKE_PPM").is_some() {
        // Let later frames (meters, marks, a zoomed keyboard's scroll) reach the capture.
        std::thread::sleep(Duration::from_secs(1));
    }
    if expected_size != initial_size {
        eprintln!(
            "first frame at the new size within {:?}",
            resized_at.elapsed()
        );
    }
    let geometry = conn.get_geometry(child).unwrap().reply().unwrap();
    assert_eq!((geometry.width, geometry.height), expected_size);
    let image = conn
        .get_image(
            ImageFormat::Z_PIXMAP,
            child,
            0,
            0,
            geometry.width,
            geometry.height,
            !0,
        )
        .unwrap()
        .reply()
        .unwrap();
    let pixels: Vec<[u8; 3]> = image
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| [p[2], p[1], p[0]])
        .collect();
    if let Ok(path) = std::env::var("GUI_SMOKE_PPM") {
        let mut ppm = format!("P6\n{} {}\n255\n", geometry.width, geometry.height).into_bytes();
        ppm.extend(pixels.iter().flatten());
        std::fs::write(path, ppm).unwrap();
    }
    let surface = match theme {
        Theme::System => None,
        Theme::Light => Some([0xfa, 0xfa, 0xf9]),
        Theme::Dark => Some([0x0a, 0x0a, 0x0a]),
    };
    if let Some(surface) = surface {
        assert!(
            pixels.iter().filter(|pixel| **pixel == surface).count() > pixels.len() / 4,
            "the editor should draw the surface colour for {theme:?}"
        );
    }
    let mut distinct: Vec<[u8; 3]> = pixels.clone();
    distinct.sort_unstable();
    distinct.dedup();
    assert!(
        distinct.len() > 8,
        "the editor should draw text and a slider, found {} distinct colours",
        distinct.len()
    );

    plugin.deactivate(processor.stop_processing());

    // T-046: press a white key of the editor's keyboard: the lowest run of pure white pixels in
    // a column, at least 40 points tall (the keys are 66), searching outward from the middle.
    let (width, height) = (geometry.width as usize, geometry.height as usize);
    let run = |column: usize| {
        let white = |y: usize| pixels[y * width + column] == [0xff; 3];
        let bottom = (0..height).rev().find(|&y| white(y))?;
        let top = (0..=bottom).rev().find(|&y| !white(y)).map_or(0, |y| y + 1);
        ((bottom - top) as f64 >= 40.0 * scale).then_some((column, top, bottom))
    };
    let (column, top, bottom) = (width / 2..width - 8)
        .chain((8..width / 2).rev())
        .find_map(run)
        .expect("a white key of the editor's keyboard");
    let at = (column as i16, (bottom - (bottom - top) / 4) as i16);
    let mut processor = plugin
        .activate(|_, _| HostAudio, chord_config())
        .unwrap()
        .start_processing()
        .unwrap();
    assert_eq!(process(&mut processor, 10), 0.0, "silent before the click");
    pointer(&conn, child, at, Some(true));
    let sounding = process(&mut processor, 30);
    pointer(&conn, child, at, Some(false));
    process(&mut processor, 30);
    let released = process(&mut processor, 100);
    let tail = process(&mut processor, 10);
    eprintln!("editor click: peak {sounding}, after release {released}, tail {tail}");
    if edit {
        assert_eq!(sounding, 0.0, "in Edit a click selects without sound");
    } else {
        assert!(sounding > 0.001, "a click on a key sounds");
        assert!(
            tail < 0.1 * sounding,
            "the release damps the note (peak {sounding}, tail {tail})"
        );
    }
    plugin.deactivate(processor.stop_processing());

    let handle = plugin.plugin_handle();
    gui.hide(&handle).expect("hide");
    let visibility = |state| {
        wait_for(Duration::from_secs(5), || {
            let attrs = conn.get_window_attributes(child).ok()?.reply().ok()?;
            (attrs.map_state == state).then_some(())
        })
    };
    assert!(
        visibility(MapState::UNMAPPED).is_some(),
        "hide must unmap the child"
    );
    gui.show(&handle).expect("show again");
    assert!(
        visibility(MapState::VIEWABLE).is_some(),
        "show must remap the child"
    );

    gui.destroy(&handle);
    let gone = wait_for(Duration::from_secs(5), || {
        let tree = conn.query_tree(parent).ok()?.reply().ok()?;
        tree.children.is_empty().then_some(())
    });
    assert!(gone.is_some(), "destroy must remove the editor window");
}

/// The organs' editors (O-006, T-133): each draws in a host window, and a press on its middle
/// keyboard sounds until the release. `GUI_SMOKE_ORGAN_PPM` captures the pipe organ with a chord
/// held, the others beside it with their id in the name; `GUI_SMOKE_TAB=edit` on Edit.
#[test]
#[ignore = "needs an X server with OpenGL; run scripts/gui-smoke-test.sh"]
fn organ_editors_draw_and_their_keyboards_sound() {
    organ_editor(1, "pipe-organ", "Pipe Organ", 58);
    organ_editor(2, "tonewheel-organ", "Tonewheel Organ", 58);
    organ_editor(3, "drawbar-combo-organ", "Drawbar Combo Organ", 20);
    organ_editor(4, "tab-combo-organ", "Tab Combo Organ", 20);
}

/// The electric piano's editor the same way (E-013).
#[test]
#[ignore = "needs an X server with OpenGL; run scripts/gui-smoke-test.sh"]
fn electric_piano_editor_draws_and_its_keyboard_sounds() {
    organ_editor(5, "electric-piano", "Electric Piano", 20);
}

/// `key`: a white key's front in the middle of the window, in pixels above its lower edge.
fn organ_editor(index: u32, id: &str, name: &str, key: i16) {
    const SIZE: (u16, u16) = (720, 400);
    let (conn, screen_num) = x11rb::connect(None).expect("X server (DISPLAY)");
    let screen = &conn.setup().roots[screen_num];
    let parent = conn.generate_id().unwrap();
    conn.create_window(
        screen.root_depth,
        parent,
        screen.root,
        0,
        0,
        SIZE.0,
        SIZE.1,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().background_pixel(screen.black_pixel),
    )
    .unwrap();
    conn.map_window(parent).unwrap();
    conn.flush().unwrap();
    let edit = std::env::var("GUI_SMOKE_TAB").as_deref() == Ok("edit");
    instruments_plugin::testing::open_editor_on(edit, 0);
    let (_entry, mut plugin) = common::load_at(
        index,
        &format!("org.mathstruct.instruments.{id}"),
        &format!("Instruments {name}"),
    );
    let handle = plugin.plugin_handle();
    let gui = handle.get_extension::<PluginGui>().expect("gui extension");
    let config = GuiConfiguration {
        api_type: GuiApiType::X11,
        is_floating: false,
    };
    gui.create(&handle, config).expect("create");
    // SAFETY: `parent` is a live X11 window we created and keep alive until after `destroy`.
    unsafe { gui.set_parent(&handle, Window::from_x11_handle(parent as _)) }.expect("set_parent");
    gui.show(&handle).expect("show");
    let child = wait_for(Duration::from_secs(5), || {
        let tree = conn.query_tree(parent).ok()?.reply().ok()?;
        tree.children.first().copied()
    })
    .expect("the editor window must become a child of the host's window");
    let capture = || {
        let image = conn
            .get_image(ImageFormat::Z_PIXMAP, child, 0, 0, SIZE.0, SIZE.1, !0)
            .ok()?
            .reply()
            .ok()?;
        let pixels = image.data.as_chunks::<4>().0.iter();
        Some(pixels.map(|p| [p[2], p[1], p[0]]).collect::<Vec<_>>())
    };
    let drawn = wait_for(Duration::from_secs(5), || {
        let mut colours = capture()?;
        colours.sort_unstable();
        colours.dedup();
        (colours.len() > 8).then_some(())
    });
    assert!(drawn.is_some(), "the editor draws text and keys");
    let processor = play_chord(&mut plugin);
    if let Ok(path) = std::env::var("GUI_SMOKE_ORGAN_PPM") {
        std::thread::sleep(Duration::from_secs(1));
        let mut ppm = format!("P6\n{} {}\n255\n", SIZE.0, SIZE.1).into_bytes();
        ppm.extend(capture().unwrap().iter().flatten());
        let path = match index {
            1 => path,
            _ => path.replace(".ppm", &format!("-{id}.ppm")),
        };
        std::fs::write(path, ppm).unwrap();
    }
    plugin.deactivate(processor.stop_processing());

    let mut processor = plugin
        .activate(|_, _| HostAudio, chord_config())
        .unwrap()
        .start_processing()
        .unwrap();
    // The tonewheel organ's generator is never quite silent.
    let idle = process(&mut processor, 10);
    let at = (SIZE.0 as i16 / 2, SIZE.1 as i16 - key);
    pointer(&conn, child, at, Some(true));
    process(&mut processor, 30);
    let sounding = process(&mut processor, 30);
    pointer(&conn, child, at, Some(false));
    process(&mut processor, 300);
    let tail = process(&mut processor, 10);
    eprintln!("{id} click: peak {sounding} over {idle}, three seconds after release {tail}");
    assert!(sounding > 0.001_f32.max(10.0 * idle), "a held key sounds");
    assert!(tail < 0.1 * sounding, "the release ends the note");
    plugin.deactivate(processor.stop_processing());
    gui.destroy(&plugin.plugin_handle());
    let gone = wait_for(Duration::from_secs(5), || {
        let tree = conn.query_tree(parent).ok()?.reply().ok()?;
        tree.children.is_empty().then_some(())
    });
    assert!(gone.is_some(), "destroy must remove the editor window");
}

const BLOCK: usize = 480;

/// Cleans the Presets smoke view's temporary preset directory and testing hooks (T-030).
struct PresetsViewGuard(std::path::PathBuf);

impl Drop for PresetsViewGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
        instruments_plugin::testing::use_preset_dir(None);
        instruments_plugin::testing::open_editor_presets(false);
    }
}

fn chord_config() -> PluginAudioConfiguration {
    PluginAudioConfiguration {
        sample_rate: 48_000.0,
        min_frames_count: 1,
        max_frames_count: BLOCK as u32,
    }
}

/// Sends a pointer move to `at` and, with `press`, a press or release of the first button to
/// the editor's window (as the X server would, through `SendEvent`).
fn pointer(conn: &impl Connection, window: u32, at: (i16, i16), press: Option<bool>) {
    let (x, y) = at;
    conn.send_event(
        false,
        window,
        EventMask::POINTER_MOTION,
        MotionNotifyEvent {
            response_type: x11rb::protocol::xproto::MOTION_NOTIFY_EVENT,
            detail: x11rb::protocol::xproto::Motion::NORMAL,
            sequence: 0,
            time: 0,
            root: 0,
            event: window,
            child: 0,
            root_x: x,
            root_y: y,
            event_x: x,
            event_y: y,
            state: KeyButMask::default(),
            same_screen: true,
        },
    )
    .unwrap();
    conn.flush().unwrap();
    std::thread::sleep(Duration::from_millis(100));
    if let Some(pressed) = press {
        let event = ButtonPressEvent {
            response_type: if pressed {
                x11rb::protocol::xproto::BUTTON_PRESS_EVENT
            } else {
                x11rb::protocol::xproto::BUTTON_RELEASE_EVENT
            },
            detail: 1,
            sequence: 0,
            time: 0,
            root: 0,
            event: window,
            child: 0,
            root_x: x,
            root_y: y,
            event_x: x,
            event_y: y,
            state: if pressed {
                KeyButMask::default()
            } else {
                KeyButMask::BUTTON1
            },
            same_screen: true,
        };
        if pressed {
            conn.send_event(false, window, EventMask::BUTTON_PRESS, event)
        } else {
            conn.send_event(
                false,
                window,
                EventMask::BUTTON_RELEASE,
                ButtonReleaseEvent::from(event),
            )
        }
        .unwrap();
        conn.flush().unwrap();
    }
}

/// Processes `blocks` empty blocks in real time (10 ms each); returns the peak of both channels.
fn process(processor: &mut StartedPluginAudioProcessor<Host>, blocks: u64) -> f32 {
    let mut out = [[0.0f32; BLOCK]; 2];
    let mut ports = AudioPorts::with_capacity(2, 1);
    let mut output_events = EventBuffer::with_capacity(8);
    let inputs = InputAudioBuffers::empty();
    let empty = EventBuffer::new();
    let start = Instant::now();
    let mut peak = 0.0f32;
    for block in 0..blocks {
        let mut outputs = ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|b| b.as_mut_slice()),
            ),
            latency: 0,
        }]);
        processor
            .process(
                &inputs,
                &mut outputs,
                &empty.as_input(),
                &mut output_events.as_output(),
                None,
                None,
            )
            .unwrap();
        peak = out.iter().flatten().fold(peak, |peak, s| peak.max(s.abs()));
        let next = start + Duration::from_millis((block + 1) * 10);
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    peak
}

fn play_chord(plugin: &mut PluginInstance<Host>) -> StartedPluginAudioProcessor<Host> {
    let mut processor = plugin
        .activate(|_, _| HostAudio, chord_config())
        .unwrap()
        .start_processing()
        .unwrap();

    let mut chord = EventBuffer::with_capacity(12);
    // T-010: `GUI_SMOKE_PEDALS=half` holds the sustain half down and the sostenuto and soft
    // pedals down for the capture
    if std::env::var("GUI_SMOKE_PEDALS").as_deref() == Ok("half") {
        chord.push(&MidiEvent::new(0, 0, [0xB0, 64, 64]));
        chord.push(&MidiEvent::new(0, 0, [0xB0, 67, 127]));
    } else {
        chord.push(&MidiEvent::new(0, 0, [0xB0, 64, 127]));
    }
    for key in [36u16, 48, 60, 64, 67, 72] {
        chord.push(&NoteOnEvent::new(0, Pckn::new(0u16, 0u16, key, 0u32), 0.8));
    }
    if std::env::var("GUI_SMOKE_PEDALS").as_deref() == Ok("half") {
        chord.push(&MidiEvent::new(1, 0, [0xB0, 66, 127]));
    }
    let mut release = EventBuffer::with_capacity(2);
    for key in [48u16, 64] {
        release.push(&NoteOffEvent::new(0, Pckn::new(0u16, 0u16, key, 0u32), 0.0));
    }
    let empty = EventBuffer::new();
    let mut out = [[0.0f32; BLOCK]; 2];
    let mut ports = AudioPorts::with_capacity(2, 1);
    let mut output_events = EventBuffer::with_capacity(8);
    let inputs = InputAudioBuffers::empty();
    let start = Instant::now();
    for block in 0..40 {
        let input = match block {
            0 => &chord,
            20 => &release,
            _ => &empty,
        };
        let mut outputs = ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|b| b.as_mut_slice()),
            ),
            latency: 0,
        }]);
        processor
            .process(
                &inputs,
                &mut outputs,
                &input.as_input(),
                &mut output_events.as_output(),
                None,
                None,
            )
            .unwrap();
        let next = start + Duration::from_millis((block + 1) * 10);
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    assert!(
        out.iter()
            .all(|ch| ch.iter().any(|sample| sample.abs() > 0.001))
    );
    processor
}

fn wait_for<T>(timeout: Duration, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if let Some(v) = f() {
            return Some(v);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}
