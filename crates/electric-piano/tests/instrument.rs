//! The *Electric Piano* behind the interface of all instruments (E-013): two built-in models,
//! parameters, state, and the switch between the models while it sounds.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use instruments_dsp::{Event, Processor, db_to_gain};
use instruments_electric_piano::{ElectricPiano, ElectricPianoEngine, params};
use instruments_instrument::{
    AudioEngineSlot, Engine, Instrument, ModelCatalog, ModelManager, ModelSource, ModelSwitchStatus,
};
use instruments_params::{ModelId, Snapshot, TuningFiles};

#[global_allocator]
static ALLOC: AllocDisabler = AllocDisabler;

const RATE: f64 = 48_000.0;
const TINE: &str = "tine-piano-published";
const WARM: &str = "tine-piano-fitted";
const REED: &str = "reed-piano-published";

fn catalog() -> ModelCatalog {
    ModelCatalog::scan_only_dirs::<ElectricPiano>(&[])
}

fn key_of(name: &str) -> String {
    let entries = ElectricPiano::embedded_models();
    entries
        .iter()
        .find(|e| e.id.name == name)
        .unwrap()
        .key
        .clone()
}

/// An instrument that plays the built-in model `name`.
fn piano(name: &str) -> ElectricPiano {
    let piano = ElectricPiano::new().unwrap();
    let entry = catalog().find_by_key(&key_of(name)).unwrap().clone();
    piano.set_loaded_model(piano.load_model(&entry).unwrap());
    piano
}

fn start_at(piano: &ElectricPiano, rate: f64) -> ElectricPianoEngine {
    let mut engine = piano.engine().unwrap();
    engine.activate(piano, rate, 512).unwrap();
    engine.initialize_params(piano);
    engine.apply_params(piano);
    let db = piano.store().cells()[params::GAIN].value();
    engine.set_gain(db_to_gain(db));
    engine
}

fn start(piano: &ElectricPiano) -> ElectricPianoEngine {
    start_at(piano, RATE)
}

fn on(key: u8, velocity: f32) -> Event {
    Event::NoteOn { key, velocity }
}

fn run(engine: &mut ElectricPianoEngine, n: usize) -> Vec<f32> {
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    assert_no_alloc(|| engine.render_segment(&mut l, &mut r));
    assert_eq!(l, r);
    l
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, x| m.max(x.abs()))
}

/// The strongest frequency near `hz`, by the phase between two windows.
fn pitch(x: &[f32], hz: f64, rate: f64) -> f64 {
    use std::f64::consts::TAU;
    let n = x.len() / 2;
    let phase = |from: usize| {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, &y) in x[from..from + n].iter().enumerate() {
            let window = 1.0 - (TAU * i as f64 / n as f64).cos();
            let (sin, cos) = (TAU * hz * (from + i) as f64 / rate).sin_cos();
            re += window * f64::from(y) * cos;
            im -= window * f64::from(y) * sin;
        }
        im.atan2(re)
    };
    let step = n / 8;
    let turn = (phase(step) - phase(0) + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
    hz + turn / TAU * rate / step as f64
}

fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

#[test]
fn the_models_are_built_in_under_neutral_names() {
    let entries = catalog().entries;
    let names: Vec<_> = entries.iter().map(|e| e.display_name.as_str()).collect();
    assert_eq!(
        names,
        ["Bright Tine Piano", "Warm Tine Piano", "Reed Piano"],
        "the first is the default"
    );
    let active = ElectricPiano::new().unwrap().active_model();
    assert_eq!(active, entries[0]);
    assert_eq!(catalog().default_entry(), Some(&active));
    let expected = [
        ((28, 73), "MIT"),
        ((28, 73), "CC-BY-4.0"),
        ((33, 64), "MIT"),
    ];
    for (entry, (keys, license)) in entries.iter().zip(expected) {
        assert_eq!(entry.source, ModelSource::Embedded);
        assert_eq!(entry.license, license);
        assert_eq!(entry.capabilities.key_range, Some(keys));
        assert!(entry.capabilities.live_capable && entry.size_bytes > 5_000);
        // names of other makers' products (Spec 006, Names)
        let shown = format!("{} {} {:?}", entry.display_name, entry.kind_label, entry.id);
        for name in ["rhodes", "wurli", "200a", "stage", "suitcase"] {
            assert!(!shown.to_lowercase().contains(name), "{shown}");
        }
    }
    let text = ElectricPiano::new().unwrap().attribution().unwrap();
    assert!(text.contains("not affiliated"), "{text}");
    // The licence of the recordings asks for this.
    let text = piano(WARM).attribution().unwrap();
    for part in [
        "Jeff Learman",
        "CC BY 4.0",
        "Changes: ",
        "https://github.com/sfzinstruments/jlearman.jRhodes3d",
        "https://creativecommons.org/licenses/by/4.0/",
        "not affiliated",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
}

/// The parameters at their defaults leave the engine as it is.
#[test]
fn defaults_are_the_engines_own() {
    for name in [TINE, REED] {
        let piano = piano(name);
        let mut wrapped = start(&piano);
        let mut own = instruments_electric_piano::bars::BarEngine::new((*piano.model()).clone());
        own.prepare(RATE, 512);
        assert_eq!(wrapped.latency_samples(), own.latency_samples());
        for engine in [&mut wrapped as &mut dyn Processor, &mut own] {
            engine.event(on(60, 0.7));
            engine.event(on(64, 0.3));
        }
        let (mut l, mut r) = (vec![0.0; 9_600], vec![0.0; 9_600]);
        own.render(&mut l, &mut r);
        assert!(peak(&l) > 1e-3);
        assert_eq!(run(&mut wrapped, 9_600), l);
    }
}

#[test]
fn a4_moves_the_pitch() {
    for name in [TINE, REED] {
        for a4 in [415.0f32, 440.0, 466.0] {
            let piano = piano(name);
            piano.store().cells()[params::A4].set_from_host(a4);
            let mut engine = start(&piano);
            engine.event(on(69, 0.3));
            run(&mut engine, 4_800);
            let x = run(&mut engine, 24_000);
            let hz = pitch(&x, f64::from(a4), RATE);
            let off = cents(hz, f64::from(a4));
            assert!(off.abs() < 1.0, "{name} at {a4}: {hz} Hz, {off} cents");
        }
    }
}

/// A host may automate it while a note sounds.
#[test]
fn a4_moves_a_sounding_note_without_a_click() {
    let piano = piano(TINE);
    let mut engine = start(&piano);
    engine.event(on(69, 0.3));
    run(&mut engine, 24_000);
    let rough = |x: &[f32]| {
        x.windows(5)
            .map(|w| (w[0] - 4.0 * w[1] + 6.0 * w[2] - 4.0 * w[3] + w[4]).abs())
            .fold(0.0, f32::max)
    };
    let mut x = run(&mut engine, 4_800);
    let before = rough(&x);
    piano.store().cells()[params::A4].set_from_host(445.0);
    engine.param_changed(&piano, params::A4);
    x.extend(run(&mut engine, 4_800));
    let step = (rough(&x[4_790..5_000]) - before) / peak(&x);
    println!("step {step:.5} of the peak");
    // The combo organs' measure: a hundredth of the sound's peak.
    assert!(step < 0.01, "{step}");
    let hz = pitch(&x[4_800..], 445.0, RATE);
    assert!(cents(hz, 445.0).abs() < 3.0, "{hz}");
}

/// Each model has its own keys (Spec 006, requirement 2).
#[test]
fn keys_outside_the_model_are_silent() {
    for (name, first, last) in [(TINE, 28, 100), (REED, 33, 96)] {
        let piano = piano(name);
        let accepted: Vec<u8> = (0..128).filter(|&k| piano.accepts_key(k)).collect();
        assert_eq!(accepted, (first..=last).collect::<Vec<_>>());
        assert_eq!(piano.route_key(3, first, 0), Some(first));
        assert_eq!(piano.route_key(0, last, 1), None);
        let mut engine = start(&piano);
        for key in [0, first - 1, last + 1, 127, 255] {
            engine.event(on(key, 1.0));
            engine.choke(key);
            assert!(!engine.caught(key) && !engine.rings_released(key));
        }
        assert_eq!(engine.active_voices(), 0);
        assert_eq!(peak(&run(&mut engine, 1_000)), 0.0);
        engine.event(on(first, 0.5));
        engine.event(on(last, 0.5));
        assert_eq!(engine.active_voices(), 2);
        assert_eq!(engine.held_keys(), 1 << first | 1 << last);
    }
}

/// A note-on without velocity is a note-off, as in MIDI.
#[test]
fn held_and_sounding_keys_follow_the_playing() {
    let mut engine = start(&piano(TINE));
    engine.event(on(60, 0.5));
    engine.event(on(64, 0.0));
    assert_eq!(
        (engine.held_keys(), engine.sounding_keys()),
        (1 << 60, 1 << 60)
    );
    assert!(
        !engine.rings_released(60),
        "its damper is down without a pedal"
    );
    engine.event(Event::Sustain(1.0));
    assert!(engine.rings_released(60));
    engine.event(on(60, 0.0));
    run(&mut engine, 9_600);
    assert_eq!((engine.held_keys(), engine.sounding_keys()), (0, 1 << 60));
    engine.event(Event::Sustain(0.0));
    run(&mut engine, 48_000);
    assert_eq!(engine.sounding_keys(), 0);
    engine.event(on(60, 0.5));
    engine.event(Event::Sostenuto(true));
    engine.event(Event::NoteOff { key: 60 });
    assert!(engine.caught(60) && engine.rings_released(60));
    engine.event(Event::AllNotesOff);
    assert_eq!((engine.held_keys(), engine.sounding_keys()), (0, 0));
}

/// Choking silences one key at once; the others go on as if it had never been struck.
#[test]
fn a_choked_key_is_gone_at_once() {
    let play = |both: bool| {
        let mut engine = start(&piano(TINE));
        engine.event(on(60, 0.5));
        if both {
            engine.event(on(61, 0.8));
        }
        // short enough that the hammer may still touch
        run(&mut engine, 20);
        engine.choke(61);
        let x = run(&mut engine, 24_000);
        assert_eq!(engine.active_voices(), 1);
        x
    };
    let (with, without) = (play(true), play(false));
    // the filters after the sum still hold a little of it, for a few milliseconds
    let gap = |x: &[f32], y: &[f32]| x.iter().zip(y).fold(0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(gap(&with[2_400..], &without[2_400..]) < 1e-6);
    // alone it ends the sound, and nothing of it comes back with the next note
    let mut engine = start(&piano(TINE));
    engine.event(on(61, 1.0));
    run(&mut engine, 20);
    engine.choke(61);
    assert!(engine.is_active(), "the filters still sound");
    assert!(peak(&run(&mut engine, 64)) > 0.0);
    run(&mut engine, 48_000);
    assert!(!engine.is_active());
    assert_eq!(engine.held_keys(), 0);
    let mut fresh = start(&piano(TINE));
    engine.event(on(60, 0.5));
    fresh.event(on(60, 0.5));
    let (x, y) = (run(&mut engine, 4_800), run(&mut fresh, 4_800));
    assert!(gap(&x, &y) < 1e-6, "{}", gap(&x, &y));
}

/// Ten loud notes stay below full scale before the platform's limiter, one soft note is heard.
#[test]
fn levels_suit_the_default_gain() {
    for name in [TINE, REED] {
        let mut engine = start(&piano(name));
        engine.event(on(60, 0.3));
        let soft = peak(&run(&mut engine, 24_000));
        engine.reset();
        for key in [36, 43, 48, 52, 55, 60, 64, 67, 72, 76] {
            engine.event(on(key, 100.0 / 127.0));
        }
        let chord = peak(&run(&mut engine, 24_000));
        println!("{name}: soft {soft:.3}, chord {chord:.3}");
        assert!(soft > 0.005 && chord < 1.0, "{name}: {soft} {chord}");
    }
}

/// Hosts and validators try odd rates. The sound may be poor there, but it is the right note at
/// the right level.
#[test]
fn odd_rates_play_in_bounds() {
    for name in [TINE, REED] {
        for rate in [
            1_000.0,
            1_234.567_8,
            8_000.0,
            22_050.0,
            45_678.901,
            768_000.0,
        ] {
            let mut engine = start_at(&piano(name), rate);
            engine.event(on(48, 0.7));
            let x = run(&mut engine, (0.4 * rate) as usize);
            assert!(peak(&x) > 1e-3 && peak(&x) < 1.0, "{rate}: {}", peak(&x));
            let hz = pitch(&x[x.len() / 4..], 130.813, rate);
            assert!(cents(hz, 130.813).abs() < 10.0, "{name} {rate}: {hz}");
        }
        let piano = piano(name);
        let mut engine = piano.engine().unwrap();
        assert!(engine.activate(&piano, 0.0, 512).is_err());
        assert!(engine.activate(&piano, f64::NAN, 512).is_err());
        assert!(engine.activate(&piano, f64::INFINITY, 512).is_err());
    }
}

/// Below the engine's lowest rate the mean over each group of samples takes back a part of the
/// decimator's delay.
#[test]
fn the_latency_is_in_samples_of_the_host() {
    for (rate, samples) in [
        (96_000.0, 0),
        (48_000.0, 7),
        (22_050.0, 7),
        (6_000.0, 1),
        (1_000.0, 0),
    ] {
        let engine = start_at(&piano(TINE), rate);
        assert_eq!(engine.latency_samples(), samples, "{rate}");
    }
}

/// The audio thread installs an engine before the control thread hears of it. From then on the
/// new keys play; an engine that only waits changes nothing.
#[test]
fn the_keys_change_with_the_engine_that_sounds() {
    let piano = piano(REED);
    let tines = &ElectricPiano::embedded_models()[0];
    let loaded = piano.load_model(tines).unwrap();
    let mut engine = piano.engine_for_model(&loaded).unwrap();
    engine.activate(&piano, RATE, 64).unwrap();
    engine.initialize_params(&piano);
    engine.apply_params(&piano);
    assert!(!piano.accepts_key(28));
    engine.begin_block();
    assert_eq!(piano.active_model().id.name, REED);
    assert!(piano.accepts_key(28) && piano.accepts_key(100));
    let mut reeds = piano.engine().unwrap();
    reeds.activate(&piano, RATE, 64).unwrap();
    run(&mut reeds, 64);
    assert!(!piano.accepts_key(28));
}

#[test]
fn the_state_keeps_model_and_parameters() {
    let one = piano(REED);
    one.store().cells()[params::GAIN].set_from_host(-9.0);
    one.store().cells()[params::A4].set_from_host(442.0);
    let snapshot = one.snapshot();
    assert_eq!(snapshot.model.as_ref().unwrap().name, REED);

    let manager = ModelManager::new(Arc::new(ElectricPiano::new().unwrap()), catalog());
    let (_, warnings) = manager.apply_snapshot(&snapshot).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let two = manager.instrument();
    assert_eq!(two.active_model(), one.active_model());
    assert!(!two.accepts_key(28), "the reeds' keys");
    for (a, b) in one.store().cells().iter().zip(two.store().cells()) {
        assert_eq!(a.value(), b.value(), "{}", a.desc().name);
    }
    // a version that is not there keeps its name in the project and says so
    let mut missing = snapshot;
    missing.model = Some(ModelId {
        name: REED.into(),
        version: "1999-01-01".into(),
    });
    let (report, warnings) = manager.apply_snapshot(&missing).unwrap();
    assert!(report.model_mismatch.is_some() && !warnings.is_empty());
    assert_eq!(manager.snapshot().model, missing.model);
}

#[test]
fn scala_files_are_refused_by_name() {
    let one = ElectricPiano::new().unwrap();
    let mut snapshot = one.snapshot();
    snapshot.tuning = Some(TuningFiles {
        scl_name: "a.scl".into(),
        scl: "x\n1\n2/1\n".into(),
        kbm_name: String::new(),
        kbm: String::new(),
    });
    assert!(ElectricPiano::validate_preset(&snapshot).is_err());
    assert!(one.apply(&snapshot).is_err());
}

/// *Default* keeps the player's choice of model, the others bring the one they are named after.
#[test]
fn factory_presets_load_on_every_model() {
    let mut chosen = Vec::new();
    for (name, text) in ElectricPiano::INFO.factory_presets {
        let (snapshot, metadata) = Snapshot::from_preset(
            ElectricPiano::INFO.preset_format(),
            ElectricPiano::EDIT_LIMITS,
            text,
            ElectricPiano::NOTE_FIELDS,
            ElectricPiano::STRING_FIELDS,
        )
        .unwrap_or_else(|e| panic!("{name:?}: {e}"));
        // named by a version that is not built in, it would fall back to another model
        let brings = snapshot.model.as_ref().map(|id| {
            let entry = catalog().find_by_id(id).expect("built in").clone();
            assert_eq!(entry.display_name, metadata.name);
            entry.id.name
        });
        chosen.push(brings.clone());
        for model in [TINE, WARM, REED] {
            let manager = ModelManager::new(Arc::new(piano(model)), catalog());
            manager.instrument().store().cells()[params::A4].set_from_host(450.0);
            let (report, warnings) = manager.apply_preset_snapshot(&snapshot).unwrap();
            assert!(warnings.is_empty(), "{name:?}: {warnings:?}");
            assert!(report.model_mismatch.is_none());
            assert_eq!(manager.status(), ModelSwitchStatus::Idle);
            let expected = brings.as_deref().unwrap_or(model);
            assert_eq!(manager.active_entry().id.name, expected);
            assert_eq!(
                manager.instrument().store().cells()[params::A4].value(),
                440.0
            );
        }
    }
    assert_eq!(chosen, [None, Some(TINE.into()), Some(WARM.into())]);
}

fn block(slot: &mut AudioEngineSlot<ElectricPiano>, out: &mut Vec<f32>) {
    let (mut l, mut r) = ([0.0; 64], [0.0; 64]);
    assert_no_alloc(|| {
        slot.begin_block();
        slot.render_segment(&mut l, &mut r);
        slot.end_block();
    });
    out.extend(l);
}

/// The other model comes while keys are down: no allocation on the audio thread, no click, and
/// no note that hangs. The key range and the pitch follow.
#[test]
fn the_model_switches_while_it_sounds() {
    let piano = Arc::new(ElectricPiano::new().unwrap());
    piano.store().cells()[params::A4].set_from_host(442.0);
    let manager = ModelManager::new(piano.clone(), catalog());
    let mut slot = manager.activate(RATE, 64).unwrap();
    let mut out = Vec::new();
    slot.event(Event::Sustain(1.0));
    for key in [28, 60, 64] {
        slot.event(on(key, 0.6));
    }
    slot.event(Event::NoteOff { key: 64 });
    for _ in 0..200 {
        block(&mut slot, &mut out);
    }
    let loud = peak(&out);
    manager.request_switch(&key_of(REED)).unwrap();
    let from = out.len();
    let until = Instant::now() + Duration::from_secs(20);
    while piano.active_model().id.name != REED {
        assert!(Instant::now() < until, "{:?}", manager.status());
        block(&mut slot, &mut out);
        std::thread::sleep(Duration::from_micros(200));
    }
    let steps = |x: &[f32]| x.windows(2).fold(0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(steps(&out[from..]) <= 1.5 * steps(&out[..from]), "no click");
    // the keys that were down do not go on, though pedal and fingers still are
    let mut after = Vec::new();
    for _ in 0..50 {
        block(&mut slot, &mut after);
    }
    assert!(peak(&after) < 1e-4 * loud, "{}", peak(&after));
    for key in [28, 60, 64] {
        slot.event(Event::NoteOff { key });
    }
    assert!(!piano.accepts_key(28) && piano.accepts_key(33));
    slot.event(on(69, 0.3));
    after.clear();
    for _ in 0..600 {
        block(&mut slot, &mut after);
    }
    let hz = pitch(&after[9_600..33_600], 442.0, RATE);
    assert!(cents(hz, 442.0).abs() < 1.0, "the tuning goes over: {hz}");
    slot.event(Event::NoteOff { key: 69 });
    for _ in 0..200 {
        block(&mut slot, &mut after);
    }
    assert!(slot.engine().is_active(), "the pedal is still down");
    slot.event(Event::Sustain(0.0));
    for _ in 0..1_500 {
        block(&mut slot, &mut after);
    }
    assert!(!slot.engine().is_active());
}

/// Model files from a folder of the user's are found by their manifest and load.
#[test]
fn models_from_a_folder_load() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/electric-piano");
    let catalog = ModelCatalog::scan_only_dirs::<ElectricPiano>(std::slice::from_ref(&root));
    assert!(catalog.warnings.is_empty(), "{:?}", catalog.warnings);
    assert_eq!(catalog.entries.len(), 8); // three built in, five in the folder
    let piano = ElectricPiano::new().unwrap();
    for entry in &catalog.entries[3..] {
        assert!(matches!(entry.source, ModelSource::UserDir(_)));
        assert!(entry.display_name.ends_with(&entry.id.version));
        piano.set_loaded_model(piano.load_model(entry).unwrap());
        assert_eq!(piano.active_model(), *entry);
    }
    let dir = root.join("reed-piano-published/2026-12-26");
    let own = ElectricPiano::with_model_directory(&dir).unwrap();
    assert!(matches!(
        own.active_model().source,
        ModelSource::ExplicitPath(_)
    ));
    assert!(!own.accepts_key(28));
    // one that changed on disk after the scan is not what the player chose
    let mut other = catalog.entries[3].clone();
    other.id.version = "2".into();
    assert!(piano.load_model(&other).is_err());
    let strings = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/synthetic-strings");
    let refused = ElectricPiano::with_model_directory(&strings).err().unwrap();
    assert!(refused.contains("bar-pickup"), "{refused}");
}

/// A folder whose manifest has `change` applied to it.
fn altered(name: &str, change: impl Fn(&str) -> String) -> std::path::PathBuf {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/electric-piano/tine-piano-published/2026-12-26");
    let to = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&to).unwrap();
    for file in std::fs::read_dir(from).unwrap() {
        let file = file.unwrap();
        std::fs::copy(file.path(), to.join(file.file_name())).unwrap();
    }
    let manifest = to.join("manifest.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    let new = change(&text);
    assert_ne!(new, text);
    std::fs::write(manifest, new).unwrap();
    to
}

#[test]
fn a_folder_with_an_impossible_model_is_a_warning() {
    let long = "x".repeat(1_025);
    let changes = [
        ("count = 73", format!("count = {}", i64::MAX)),
        (
            "name = \"tine-piano-published\"",
            format!("name = \"{long}\""),
        ),
        (
            "model_version = \"2026-12-26\"",
            format!("model_version = \"{long}\""),
        ),
    ];
    for (i, (from, to)) in changes.into_iter().enumerate() {
        let dir = altered(&format!("impossible-{i}"), |text| {
            text.replacen(from, &to, 1)
        });
        let found = ModelCatalog::scan_only_dirs::<ElectricPiano>(&[dir]);
        assert_eq!(
            (found.entries.len(), found.warnings.len()),
            (3, 1),
            "{from}"
        );
    }
}
