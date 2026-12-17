//! Spec-driven tests of T-029 (quality levels and cost settings) in the CLAP plugin, through
//! clack's host side in-process: the *Quality* parameters (ids 20..=30), their state, and the
//! CLAP `render` extension (offline rendering at Ultra).
//!
//! Written from the specification and the public API only, before the implementation exists:
//! this file has not been compiled or executed. Numerical margins the specification does not fix
//! (dB ratios, windows) are choices of this file.

use instruments_piano::params::EDIT_LIMITS;
use std::f64::consts::PI;

use clack_extensions::params::{ParamInfoBuffer, ParamInfoFlags, PluginParams};
use clack_extensions::render::{PluginRender, RenderMode};
use clack_extensions::state::PluginState;
use clack_host::events::Match;
use clack_host::events::event_types::{MidiEvent, NoteOnEvent, ParamValueEvent};
use clack_host::prelude::*;

mod common;
use common::{Host, HostAudio, load};

const BLOCK: usize = 64;

const PARAM_QUALITY: u32 = 20;
const QUALITY_IDS: std::ops::RangeInclusive<u32> = 20..=30;

const ULTRA: f64 = 0.0;
const LOW: f64 = 3.0;
const CUSTOM: f64 = 4.0;

/// C6, forte: bright, with partials well above 5 kHz at Ultra.
const BRIGHT_KEY: u16 = 84;

// ---------------------------------------------------------------------------------------------
// Host helpers (as in `host.rs`)
// ---------------------------------------------------------------------------------------------

/// Processes `blocks` blocks, sending `events` in the first one; returns left and right.
fn run(
    processor: &mut StartedPluginAudioProcessor<Host>,
    events: &EventBuffer,
    blocks: usize,
) -> (Vec<f32>, Vec<f32>) {
    let (mut left, mut right) = (Vec::new(), Vec::new());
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
        right.extend_from_slice(&out[1]);
    }
    (left, right)
}

fn config(rate: f64) -> PluginAudioConfiguration {
    PluginAudioConfiguration {
        sample_rate: rate,
        min_frames_count: 1,
        max_frames_count: BLOCK as u32,
    }
}

fn note_on(key: u16, velocity: f64) -> EventBuffer {
    let mut e = EventBuffer::with_capacity(4);
    e.push(&NoteOnEvent::new(
        0,
        Pckn::new(0u16, 0u16, key, Match::All),
        velocity,
    ));
    e
}

fn all_sound_off() -> EventBuffer {
    let mut e = EventBuffer::with_capacity(4);
    e.push(&MidiEvent::new(0, 0, [0xB0, 120, 0]));
    e
}

fn parameter(id: u32, value: f64) -> EventBuffer {
    let mut events = EventBuffer::new();
    events.push(&ParamValueEvent::new(
        0,
        ClapId::new(id),
        Pckn::match_all(),
        value,
    ));
    events
}

fn blocks(rate: f64, seconds: f64) -> usize {
    (seconds * rate / BLOCK as f64).ceil() as usize
}

/// Sets parameters on the inactive plugin through `flush`, as a host does before `activate`.
fn set_inactive(plugin: &mut PluginInstance<Host>, values: &[(u32, f64)]) {
    let params = plugin
        .plugin_handle()
        .get_extension::<PluginParams>()
        .unwrap();
    let mut inactive = plugin.inactive_plugin_handle().unwrap();
    let mut output = EventBuffer::new();
    for &(id, value) in values {
        params.flush(
            &mut inactive,
            &parameter(id, value).as_input(),
            &mut output.as_output(),
        );
    }
}

fn value(plugin: &mut PluginInstance<Host>, id: u32) -> Option<f64> {
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    params.get_value(&handle, ClapId::new(id))
}

/// The one place that calls `PluginRender::set` (main thread).
fn set_mode(plugin: &mut PluginInstance<Host>, mode: RenderMode) {
    let handle = plugin.plugin_handle();
    let render = handle
        .get_extension::<PluginRender>()
        .expect("the plugin declares CLAP render");
    render
        .set(&handle, mode)
        .expect("the plugin accepts the render mode");
}

// ---------------------------------------------------------------------------------------------
// Measurements
// ---------------------------------------------------------------------------------------------

fn finite(x: &[f32]) -> bool {
    x.iter().all(|v| v.is_finite())
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, s| m.max(s.abs()))
}

fn db(ratio: f64) -> f64 {
    10.0 * ratio.log10()
}

/// In-place radix-2 FFT; the length is a power of two.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    assert!(n.is_power_of_two());
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * PI / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (ang * k as f64).sin_cos();
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

/// Energy of the Hann-windowed spectrum of 8192 samples from 20 ms on, between `lo` and `hi` Hz.
fn band_energy(x: &[f32], rate: f64, lo: f64, hi: f64) -> f64 {
    const N: usize = 8192;
    let a = (0.02 * rate) as usize;
    let mut re: Vec<f64> = x[a..a + N]
        .iter()
        .enumerate()
        .map(|(i, &v)| f64::from(v) * (0.5 - 0.5 * (2.0 * PI * i as f64 / N as f64).cos()))
        .collect();
    let mut im = vec![0.0; N];
    fft(&mut re, &mut im);
    (0..N / 2)
        .filter(|&bin| {
            let hz = bin as f64 * rate / N as f64;
            hz >= lo && hz < hi
        })
        .map(|bin| re[bin] * re[bin] + im[bin] * im[bin])
        .sum()
}

fn hf(x: &[f32], rate: f64) -> f64 {
    band_energy(x, rate, 5000.0, rate / 2.0)
}

/// A fresh plugin at `quality`, in `mode` (set before `activate` when given), striking the bright
/// key; returns the left channel.
fn bright_note(quality: f64, mode: Option<RenderMode>) -> Vec<f32> {
    let (_entry, mut plugin) = load();
    set_inactive(&mut plugin, &[(PARAM_QUALITY, quality)]);
    if let Some(mode) = mode {
        set_mode(&mut plugin, mode);
    }
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    let (left, _) = run(
        &mut processor,
        &note_on(BRIGHT_KEY, 1.0),
        blocks(48_000.0, 0.3),
    );
    plugin.deactivate(processor.stop_processing());
    assert_eq!(value(&mut plugin, PARAM_QUALITY), Some(quality));
    left
}

// ---------------------------------------------------------------------------------------------
// 1. Parameter descriptors and text
// ---------------------------------------------------------------------------------------------

#[test]
fn quality_parameters_have_stable_metadata() {
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    assert_eq!(params.count(&handle), 32);
    let mut info = ParamInfoBuffer::new();
    // (id, name, min, max, default, enum)
    for (id, name, min, max, default, is_enum) in [
        (20, b"Quality".as_slice(), 0.0, 4.0, 0.0, true),
        (
            21,
            b"Partial cap".as_slice(),
            2000.0,
            20000.0,
            20000.0,
            false,
        ),
        (
            22,
            b"Cull threshold".as_slice(),
            -100.0,
            -60.0,
            -100.0,
            false,
        ),
        (23, b"Separate strings".as_slice(), 0.0, 64.0, 64.0, false),
        (
            24,
            b"Second polarisation".as_slice(),
            0.0,
            64.0,
            64.0,
            false,
        ),
        (
            25,
            b"Sympathetic partials".as_slice(),
            0.0,
            16.0,
            16.0,
            false,
        ),
        (
            26,
            b"Sympathetic cap".as_slice(),
            500.0,
            4000.0,
            4000.0,
            false,
        ),
        (27, b"Sympathetic rate".as_slice(), 0.0, 1.0, 0.0, true),
        (28, b"Phantom max key".as_slice(), 0.0, 3.0, 3.0, true),
        (29, b"Engine rate cap".as_slice(), 0.0, 2.0, 0.0, true),
        (30, b"Adaptive quality".as_slice(), 0.0, 1.0, 0.0, true),
    ] {
        let info = params
            .get_info(&handle, id - 1, &mut info)
            .unwrap_or_else(|| panic!("no parameter at index {}", id - 1));
        assert_eq!(info.id, ClapId::new(id));
        assert_eq!(info.name, name, "id {id}");
        assert_eq!(info.module, b"Quality", "id {id}");
        assert!(
            info.flags.contains(ParamInfoFlags::IS_AUTOMATABLE),
            "id {id}"
        );
        assert_eq!(
            (info.min_value, info.max_value, info.default_value),
            (min, max, default),
            "id {id}"
        );
        if is_enum {
            assert!(
                info.flags
                    .contains(ParamInfoFlags::IS_STEPPED | ParamInfoFlags::IS_ENUM),
                "id {id}"
            );
        }
        if matches!(id, 23..=25) {
            assert!(info.flags.contains(ParamInfoFlags::IS_STEPPED), "id {id}");
        }
        assert_eq!(params.get_value(&handle, ClapId::new(id)), Some(default));
    }
}

/// The parameter's text for `value`, as UTF-8.
fn text(plugin: &mut PluginInstance<Host>, id: u32, value: f64) -> String {
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    let mut buffer = [0; 64];
    let bytes = params
        .value_to_text(&handle, ClapId::new(id), value, &mut buffer)
        .unwrap_or_else(|_| panic!("id {id}: no text for {value}"));
    String::from_utf8(bytes.to_vec()).expect("parameter text is UTF-8")
}

/// The parameter's value for `text`.
fn parse(plugin: &mut PluginInstance<Host>, id: u32, text: &std::ffi::CStr) -> Option<f64> {
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    params.text_to_value(&handle, ClapId::new(id), text)
}

#[test]
fn enum_labels_round_trip() {
    let (_entry, mut plugin) = load();
    let labels: [(u32, &[&str]); 5] = [
        (20, &["Ultra", "High", "Medium", "Low", "Custom"]),
        (27, &["Full", "¼ rate"]),
        (28, &["Off", "A1", "C3", "C4"]),
        (29, &["Off", "96 kHz", "48 kHz"]),
        (30, &["Off", "On"]),
    ];
    for (id, names) in labels {
        for (i, &name) in names.iter().enumerate() {
            let shown = text(&mut plugin, id, i as f64);
            assert_eq!(shown, name, "id {id}, index {i}");
            assert!(
                shown.chars().all(|c| u32::from(c) <= 0xFF),
                "{shown:?} not Latin-1"
            );
            let c = std::ffi::CString::new(name).unwrap();
            assert_eq!(
                parse(&mut plugin, id, &c),
                Some(i as f64),
                "id {id}: {name:?}"
            );
        }
        // the top label for a value just below the top index (host rounding)
        let top = (names.len() - 1) as f64;
        assert_eq!(text(&mut plugin, id, top - 0.25), names[names.len() - 1]);
        assert_eq!(parse(&mut plugin, id, c"NaN"), None);
    }
}

#[test]
fn numeric_text_round_trips_and_is_latin1() {
    let (_entry, mut plugin) = load();
    // (id, value, precision of the round trip)
    for (id, value, tolerance) in [
        (21, 4000.0, 0.5),
        (21, 20000.0, 0.5),
        (22, -75.0, 0.05),
        (22, -100.0, 0.05),
        (23, 12.0, 0.0),
        (24, 0.0, 0.0),
        (25, 16.0, 0.0),
        (26, 1000.0, 0.5),
    ] {
        let shown = text(&mut plugin, id, value);
        assert!(!shown.is_empty(), "id {id}: empty text");
        assert!(
            shown.chars().all(|c| u32::from(c) <= 0xFF),
            "id {id}: {shown:?} not Latin-1"
        );
        let c = std::ffi::CString::new(shown.clone()).unwrap();
        let back = parse(&mut plugin, id, &c)
            .unwrap_or_else(|| panic!("id {id}: {shown:?} does not parse"));
        assert!(
            (back - value).abs() <= tolerance,
            "id {id}: {value} -> {shown:?} -> {back}"
        );
        assert_eq!(parse(&mut plugin, id, c"NaN"), None);
    }
    // out-of-range text clamps into the range (as ids 1..=3 do)
    assert_eq!(parse(&mut plugin, 21, c"50000 Hz"), Some(20000.0));
    assert_eq!(parse(&mut plugin, 22, c"-200 dB"), Some(-100.0));
}

// ---------------------------------------------------------------------------------------------
// 2. State
// ---------------------------------------------------------------------------------------------

const CUSTOM_VALUES: [(u32, f64); 11] = [
    (20, CUSTOM),
    (21, 5000.0),
    (22, -80.0),
    (23, 10.0),
    (24, 6.0),
    (25, 3.0),
    (26, 1500.0),
    (27, 1.0),
    (28, 1.0),
    (29, 2.0),
    (30, 1.0),
];

#[test]
fn quality_parameters_round_trip_through_state() {
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    let mut defaults = Vec::new();
    state.save(&handle, &mut defaults).unwrap();

    set_inactive(&mut plugin, &CUSTOM_VALUES);
    let handle = plugin.plugin_handle();
    let mut saved = Vec::new();
    state.save(&handle, &mut saved).unwrap();
    for (id, want) in CUSTOM_VALUES {
        assert_eq!(value(&mut plugin, id), Some(want), "id {id} before save");
    }

    // into a fresh instance
    let (_entry2, mut fresh) = load();
    let handle = fresh.plugin_handle();
    let fresh_state = handle.get_extension::<PluginState>().unwrap();
    fresh_state.load(&handle, &mut saved.as_slice()).unwrap();
    for (id, want) in CUSTOM_VALUES {
        assert_eq!(value(&mut fresh, id), Some(want), "id {id} after load");
    }

    // a state saved before T-029 (no ids 20..=30) loads with every Quality default, Ultra first
    let mut legacy =
        instruments_params::Snapshot::from_state(EDIT_LIMITS, common::piano_payload(&saved), &[])
            .unwrap();
    legacy.params.retain(|&(id, _)| !QUALITY_IDS.contains(&id));
    let handle = fresh.plugin_handle();
    fresh_state
        .load(
            &handle,
            &mut legacy.to_state(EDIT_LIMITS).unwrap().as_slice(),
        )
        .unwrap();
    assert_eq!(value(&mut fresh, PARAM_QUALITY), Some(ULTRA));
    for (id, want) in [
        (21, 20000.0),
        (22, -100.0),
        (23, 64.0),
        (24, 64.0),
        (25, 16.0),
        (26, 4000.0),
        (27, 0.0),
        (28, 3.0),
        (29, 0.0),
        (30, 0.0),
    ] {
        assert_eq!(value(&mut fresh, id), Some(want), "legacy id {id}");
    }

    // the defaults' state also round-trips
    let handle = fresh.plugin_handle();
    fresh_state.load(&handle, &mut defaults.as_slice()).unwrap();
    assert_eq!(value(&mut fresh, PARAM_QUALITY), Some(ULTRA));
}

// ---------------------------------------------------------------------------------------------
// 3. CLAP render
// ---------------------------------------------------------------------------------------------

#[test]
fn render_extension_is_declared_and_not_hard_realtime() {
    let (_entry, mut plugin) = load();
    {
        let handle = plugin.plugin_handle();
        let render = handle
            .get_extension::<PluginRender>()
            .expect("the plugin declares CLAP render");
        assert!(!render.has_realtime_requirement(&handle));
    }
    // both modes are accepted before activate...
    set_mode(&mut plugin, RenderMode::Offline);
    set_mode(&mut plugin, RenderMode::Realtime);
    set_mode(&mut plugin, RenderMode::Offline);
    // ... and while active
    let processor = plugin.activate(|_, _| HostAudio, config(48_000.0)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    set_mode(&mut plugin, RenderMode::Realtime);
    let (left, right) = run(&mut processor, &note_on(60, 0.8), 10);
    set_mode(&mut plugin, RenderMode::Offline);
    let (l2, r2) = run(&mut processor, &EventBuffer::new(), 10);
    assert!(finite(&left) && finite(&right) && finite(&l2) && finite(&r2));
    plugin.deactivate(processor.stop_processing());
    // and after deactivate
    set_mode(&mut plugin, RenderMode::Realtime);
}

#[test]
fn offline_before_activate_renders_at_ultra_and_keeps_the_parameter() {
    let rate = 48_000.0;
    let ultra = bright_note(ULTRA, None);
    let low = bright_note(LOW, None);
    let offline = bright_note(LOW, Some(RenderMode::Offline));
    assert!(finite(&offline));
    let (hf_ultra, hf_low, hf_offline) = (hf(&ultra, rate), hf(&low, rate), hf(&offline, rate));
    eprintln!(
        "> 5 kHz: Low {:.1} dB, offline {:.1} dB, both against Ultra",
        db(hf_low / hf_ultra),
        db(hf_offline / hf_ultra)
    );
    assert!(
        db(hf_offline / hf_low) > 6.0,
        "offline Low is not brighter than real-time Low"
    );
    assert!(
        db(hf_offline / hf_ultra).abs() < 1.0,
        "offline Low does not match real-time Ultra ({:.2} dB)",
        db(hf_offline / hf_ultra)
    );
    // `bright_note` checked that the Quality parameter stayed Low (3.0) throughout.
}

#[test]
fn offline_while_active_applies_at_once_and_realtime_restores_the_level() {
    let rate = 48_000.0;
    let len = blocks(rate, 0.3);
    let ultra = bright_note(ULTRA, None);
    let low = bright_note(LOW, None);
    let (hf_ultra, hf_low) = (hf(&ultra, rate), hf(&low, rate));
    assert!(
        db(hf_ultra / hf_low) > 6.0,
        "Ultra must be brighter than Low"
    );

    let (_entry, mut plugin) = load();
    set_inactive(&mut plugin, &[(PARAM_QUALITY, LOW)]);
    set_mode(&mut plugin, RenderMode::Realtime);
    let processor = plugin.activate(|_, _| HostAudio, config(rate)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    run(&mut processor, &EventBuffer::new(), 4);

    // no sleep: the next block renders offline at Ultra
    set_mode(&mut plugin, RenderMode::Offline);
    let (offline, _) = run(&mut processor, &note_on(BRIGHT_KEY, 1.0), len);
    assert!(finite(&offline));
    assert!(
        db(hf(&offline, rate) / hf_ultra).abs() < 1.0,
        "offline while active is not Ultra ({:.2} dB)",
        db(hf(&offline, rate) / hf_ultra)
    );
    assert_eq!(value(&mut plugin, PARAM_QUALITY), Some(LOW));

    // back to real time: Low again (the worker may take a few ms)
    set_mode(&mut plugin, RenderMode::Realtime);
    run(&mut processor, &all_sound_off(), 2);
    std::thread::sleep(std::time::Duration::from_millis(30));
    run(&mut processor, &EventBuffer::new(), 2);
    let (realtime, _) = run(&mut processor, &note_on(BRIGHT_KEY, 1.0), len);
    assert!(finite(&realtime));
    assert!(
        db(hf(&realtime, rate) / hf_low).abs() < 1.0,
        "real time after offline is not Low ({:.2} dB)",
        db(hf(&realtime, rate) / hf_low)
    );
    assert_eq!(value(&mut plugin, PARAM_QUALITY), Some(LOW));
    plugin.deactivate(processor.stop_processing());
}

#[test]
fn offline_toggles_with_the_rate_cap_at_96_khz() {
    let rate = 96_000.0;
    let (_entry, mut plugin) = load();
    // Low caps the engine at 48 kHz
    set_inactive(&mut plugin, &[(PARAM_QUALITY, LOW)]);
    let processor = plugin.activate(|_, _| HostAudio, config(rate)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    let (a, _) = run(&mut processor, &note_on(60, 0.8), blocks(rate, 0.1));
    set_mode(&mut plugin, RenderMode::Offline);
    let (b, _) = run(&mut processor, &note_on(64, 0.8), blocks(rate, 0.1));
    set_mode(&mut plugin, RenderMode::Realtime);
    let (c, _) = run(&mut processor, &note_on(67, 0.8), blocks(rate, 0.1));
    std::thread::sleep(std::time::Duration::from_millis(30));
    let (d, d_right) = run(&mut processor, &note_on(72, 0.8), blocks(rate, 0.1));
    for (what, x) in [
        ("realtime", &a),
        ("offline", &b),
        ("back", &c),
        ("later", &d),
    ] {
        assert!(finite(x), "{what}: non-finite");
        assert!(peak(x) > 0.0, "{what}: silent");
        assert!(peak(x) < 10.0, "{what}: unbounded");
    }
    assert!(finite(&d_right));
    assert_eq!(value(&mut plugin, PARAM_QUALITY), Some(LOW));
    plugin.deactivate(processor.stop_processing());

    // reactivating after the toggles works at both rates
    for rate in [48_000.0, 96_000.0] {
        let processor = plugin.activate(|_, _| HostAudio, config(rate)).unwrap();
        let mut processor = processor.start_processing().unwrap();
        let (x, _) = run(&mut processor, &note_on(60, 0.8), blocks(rate, 0.05));
        assert!(finite(&x) && peak(&x) > 0.0, "reactivated at {rate} Hz");
        plugin.deactivate(processor.stop_processing());
    }
}

// -------------------------------------------------------------------------------------------------
// T-093: the offline Reference tier on the physical model
// -------------------------------------------------------------------------------------------------

/// Loads the physical model for this thread and always resets it, even on panic, so the
/// parallel tests of one process never see another test's model (as `string_edits_spec.rs`).
struct PhysicalGuard;

impl PhysicalGuard {
    fn new() -> Self {
        instruments_plugin::testing::use_physical_model(true);
        Self
    }
}

impl Drop for PhysicalGuard {
    fn drop(&mut self) {
        instruments_plugin::testing::use_physical_model(false);
    }
}

/// The live Quality parameter (id 20) never exposes Reference: min 0.0, max 4.0.
#[test]
fn quality_parameter_never_exposes_reference() {
    let (_entry, mut plugin) = load();
    let handle = plugin.plugin_handle();
    let params = handle.get_extension::<PluginParams>().unwrap();
    let mut info = ParamInfoBuffer::new();
    let info = params
        .get_info(&handle, PARAM_QUALITY - 1, &mut info)
        .expect("the Quality parameter exists");
    assert_eq!(info.id, ClapId::new(PARAM_QUALITY));
    assert_eq!((info.min_value, info.max_value), (0.0, 4.0));
}

/// `RenderMode::Offline` upgrades the physical plugin from Low to the Reference tier —
/// finite, and above 5 kHz more than 6 dB brighter than real-time Low — without touching
/// the Quality parameter. (The 6 dB margin is the one the measured-model offline test uses.)
#[test]
fn offline_reference_on_the_physical_model_is_bright_and_keeps_the_parameter() {
    let _physical = PhysicalGuard::new();
    let rate = 48_000.0;
    let low = bright_note(LOW, None);
    let offline = bright_note(LOW, Some(RenderMode::Offline));
    assert!(finite(&offline));
    let ratio = db(hf(&offline, rate) / hf(&low, rate));
    eprintln!("> 5 kHz: physical Low {ratio:.1} dB brighter offline than in real time");
    assert!(
        ratio > 6.0,
        "offline is not brighter than real-time Low above 5 kHz ({ratio:.2} dB)"
    );
    // `bright_note` checked that the Quality parameter stayed Low (3.0) throughout.
}

/// While active, the offline upgrade applies at once and `RenderMode::Realtime` restores the
/// user's live Low on the physical model.
#[test]
fn offline_reference_on_the_physical_model_restores_low_on_realtime() {
    let _physical = PhysicalGuard::new();
    let rate = 48_000.0;
    let low = bright_note(LOW, None);

    let (_entry, mut plugin) = load();
    set_inactive(&mut plugin, &[(PARAM_QUALITY, LOW)]);
    set_mode(&mut plugin, RenderMode::Realtime);
    let processor = plugin.activate(|_, _| HostAudio, config(rate)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    run(&mut processor, &EventBuffer::new(), 4);

    // offline: the Reference tier, at once, without touching the parameter
    set_mode(&mut plugin, RenderMode::Offline);
    let (offline, _) = run(&mut processor, &note_on(BRIGHT_KEY, 1.0), blocks(rate, 0.3));
    assert!(finite(&offline));
    assert!(peak(&offline) > 0.0, "offline is silent");
    assert!(peak(&offline) < 10.0, "offline is unbounded");
    let ratio = db(hf(&offline, rate) / hf(&low, rate));
    assert!(
        ratio > 6.0,
        "offline is not brighter than real-time Low above 5 kHz ({ratio:.2} dB)"
    );
    assert_eq!(value(&mut plugin, PARAM_QUALITY), Some(LOW));

    // back to real time: Low again (the worker may take a few ms)
    set_mode(&mut plugin, RenderMode::Realtime);
    run(&mut processor, &all_sound_off(), 2);
    std::thread::sleep(std::time::Duration::from_millis(30));
    run(&mut processor, &EventBuffer::new(), 2);
    let (realtime, _) = run(&mut processor, &note_on(BRIGHT_KEY, 1.0), blocks(rate, 0.3));
    assert!(finite(&realtime));
    assert!(
        db(hf(&realtime, rate) / hf(&low, rate)).abs() < 1.0,
        "real time after offline is not Low ({:.2} dB)",
        db(hf(&realtime, rate) / hf(&low, rate))
    );
    assert_eq!(value(&mut plugin, PARAM_QUALITY), Some(LOW));
    plugin.deactivate(processor.stop_processing());
}

#[test]
fn latency_is_stable_until_restart_and_notified_during_activation() {
    use clack_extensions::latency::PluginLatency;
    let _physical = PhysicalGuard::new();
    let (_entry, mut plugin) = load();
    let latency = plugin
        .plugin_handle()
        .get_extension::<PluginLatency>()
        .unwrap();
    assert_eq!(latency.get(&plugin.plugin_handle()), 0);
    set_inactive(&mut plugin, &[(PARAM_QUALITY, LOW)]);
    let processor = plugin.activate(|_, _| HostAudio, config(48000.)).unwrap();
    let mut processor = processor.start_processing().unwrap();
    set_mode(&mut plugin, RenderMode::Offline);
    run(&mut processor, &EventBuffer::new(), 8);
    plugin.call_on_main_thread_callback();
    assert_eq!(latency.get(&plugin.plugin_handle()), 0);
    plugin.access_shared_handler(|h| {
        assert!(h.restarts.load(std::sync::atomic::Ordering::Relaxed) > 0)
    });
    plugin.deactivate(processor.stop_processing());
    let processor = plugin.activate(|_, _| HostAudio, config(48000.)).unwrap();
    assert_eq!(latency.get(&plugin.plugin_handle()), 40);
    plugin.access_handler(|h| assert_eq!(h.latency_changes.get(), 1));
    plugin.deactivate(processor);
}
