use instruments_dsp::Event;
use instruments_instrument::{
    Engine, Instrument, ModelCatalog, ModelManager, ModelSource, ModelSwitchStatus,
};
use instruments_piano::{Piano, dsp::NoteField, params::*};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

struct Watch;
thread_local! {static COUNT: Cell<Option<usize>>=const{Cell::new(None)};}
fn count() {
    COUNT.with(|c| c.set(c.get().map(|n| n + 1)));
}
unsafe impl GlobalAlloc for Watch {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        count();
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static WATCH: Watch = Watch;
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../models/piano")
}
fn catalog() -> ModelCatalog {
    ModelCatalog::scan::<Piano>(&[root()], &[])
}
#[test]
fn variants() {
    let catalog = catalog();
    let first = catalog.default_entry().unwrap();
    assert_eq!(catalog.find_by_id(&first.id), Some(first));
    let mut missing = first.id.clone();
    missing.version.push('x');
    assert!(catalog.find_by_id(&missing).is_none());
    let p = Piano::new().unwrap();
    for (name, label) in [
        ("salamander-c5-physical", "physical"),
        ("salamander-c5-physical-uncoupled", "physical (uncoupled)"),
        ("salamander-c5-physical-conv", "physical (conv)"),
        ("salamander-c5-physical", "physical (pulse)"),
        ("salamander-c5-student", "measured-modal (student)"),
        ("salamander-c5", "measured-modal"),
    ] {
        let e = catalog
            .entries
            .iter()
            .find(|e| e.id.name == name && e.kind_label == label)
            .unwrap_or_else(|| panic!("missing catalog fixture {name} ({label})"));
        let physical = e.kind == "physical";
        let multi = physical && !label.contains("uncoupled");
        assert_eq!(e.capabilities.per_string_edits, multi);
        assert_eq!(e.capabilities.real_una_corda, multi);
        assert_eq!(
            e.capabilities.offline_latency_samples,
            if physical { 40 } else { 0 }
        );
        assert!(e.capabilities.mechanical_noises);
        if label.contains("pulse") {
            assert!(e.key.contains("physical-pulse"));
        }
        p.set_loaded_model(p.load_model(e).unwrap());
        assert_eq!(p.active_model(), *e);
        let cells = p.store().cells();
        cells[QUALITY_LEVEL].set_from_host(0.);
        for index in PARTIAL_FMAX_HZ..=ADAPTIVE_QUALITY {
            assert_eq!(
                p.param_disabled_reason(index),
                Some("reason.quality_not_custom")
            );
        }
        cells[QUALITY_LEVEL].set_from_host(4.);
        for index in 0..PARAM_COUNT {
            let expected = match index {
                STRETCH => Some("reason.stretch_mode_required"),
                ROOT => Some("reason.equal_temperament"),
                ROOM_LEVEL | ROOM_ENGINE => Some("reason.room_off"),
                BRIGHTNESS | CONTACT if label.contains("pulse") => Some("reason.precomputed_pulse"),
                SOFT_DEPTH | SYMPATHETIC_RATE if physical => Some("reason.requires_measured_model"),
                SECOND_POLARISATION_PARTIALS | PHANTOM_MAX_KEY if !physical => {
                    Some("reason.requires_physical_model")
                }
                SEPARATE_STRING_PARTIALS if label.contains("uncoupled") => {
                    Some("reason.requires_multi_string")
                }
                _ => None,
            };
            assert_eq!(p.param_disabled_reason(index), expected, "{label} {index}");
        }
        cells[SYMPATHETIC_PARTIALS].set_from_host(0.);
        assert_eq!(
            p.param_disabled_reason(SYMPATHETIC_FMAX_HZ),
            Some("reason.sympathetic_off")
        );
        cells[SYMPATHETIC_PARTIALS].set_from_host(16.);
        p.set_offline(true, Duration::ZERO);
        assert!(p.param_disabled_reason(CONTACT).is_none());
        p.set_offline(false, Duration::ZERO);
    }
}
fn setup() -> (Arc<Piano>, ModelManager<Piano>) {
    let p = Arc::new(Piano::new().unwrap());
    let m = ModelManager::new(p.clone(), catalog());
    (p, m)
}
fn key(m: &ModelManager<Piano>, label: &str) -> String {
    m.catalog()
        .entries
        .iter()
        .find(|e| e.kind_label == label)
        .unwrap()
        .key
        .clone()
}
#[test]
fn chord_swaps() {
    let (p, m) = setup();
    p.store().cells()[A4].set_from_host(442.);
    p.store().cells()[TUNING].set_from_host(2.);
    p.params().scala.install(&p.params().recompute,Some(instruments_params::TuningFiles{
        scl_name:"12tet.scl".into(),scl:"12-TET\n12\n100.\n200.\n300.\n400.\n500.\n600.\n700.\n800.\n900.\n1000.\n1100.\n2/1\n".into(),
        kbm_name:String::new(),kbm:String::new(),
    })).unwrap();
    p.sync_params();
    let mut edits = p.params().recompute.note_edits();
    edits.set(60, NoteField::Tune, 5.);
    p.params().recompute.set_note_edits(&edits);
    let before = p.snapshot();
    let mut e = p.engine().unwrap();
    Engine::activate(&mut e, &p, 48000., 2048).unwrap();
    let mut slot = m.attach_audio(e, 48000., 2048);
    slot.event(Event::Sustain(1.));
    slot.event(Event::Sostenuto(true));
    slot.event(Event::Soft(0.25));
    let mut left = [0.; 2048];
    let mut right = left;
    for label in ["physical", "physical (uncoupled)", "measured-modal"] {
        for key in [48, 55, 60] {
            slot.event(Event::NoteOn { key, velocity: 0.6 });
        }
        slot.begin_block();
        slot.render_segment(&mut left, &mut right);
        slot.end_block();
        assert!(slot.telemetry(0.).active_voices >= 3);
        assert!(slot.telemetry(0.).active_partials > 0);
        let target = key(&m, label);
        m.request_switch(&target).unwrap();
        let end = Instant::now() + Duration::from_secs(30);
        let mut prev = left[2047];
        while m.active_entry().key != target {
            assert!(Instant::now() < end, "{:?}", m.status());
            COUNT.set(Some(0));
            slot.begin_block();
            // a staccato note under the pedal, replayed on the new engine (T-118)
            slot.event(Event::NoteOn {
                key: 64,
                velocity: 0.05,
            });
            slot.event(Event::NoteOff { key: 64 });
            slot.render_segment(&mut left, &mut right);
            slot.end_block();
            assert_eq!(COUNT.replace(None), Some(0));
            for x in left {
                assert!((prev - x).abs() < 0.25, "step {prev} to {x}");
                prev = x;
            }
        }
        assert_eq!(slot.engine().pedals().sustain, 1.);
        assert!(slot.engine().pedals().sostenuto);
        assert_eq!(slot.engine().pedals().soft, 0.25);
        assert!(before.tuning.is_some());
        assert_eq!(p.snapshot().tuning, before.tuning);
        assert_eq!(p.snapshot().notes, before.notes);
        assert_eq!(p.snapshot().params, before.params);
    }
    drop(slot);
    assert_eq!(Arc::strong_count(&p), 2);
}
#[test]
fn inactive_then_reactivate_and_coalesce() {
    let (p, m) = setup();
    let physical = key(&m, "physical");
    m.switch_sync(&physical).unwrap();
    assert_eq!(p.active_model().key, physical);
    for rate in [48000., 96000.] {
        let mut e = p.engine().unwrap();
        Engine::activate(&mut e, &p, rate, 128).unwrap();
        let mut slot = m.attach_audio(e, rate, 128);
        slot.set_offline(true);
        slot.event(Event::NoteOn {
            key: 60,
            velocity: 0.7,
        });
        for label in ["physical (pulse)", "physical (conv)", "measured-modal"] {
            m.request_switch(&key(&m, label)).unwrap();
        }
        let end = Instant::now() + Duration::from_secs(30);
        while m.status() != ModelSwitchStatus::Idle {
            assert!(Instant::now() < end);
            slot.begin_block();
            slot.end_block();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(p.active_model().source, ModelSource::Embedded);
        assert_eq!(slot.telemetry(0.).sample_rate_hz, rate as u32);
    }
}

#[test]
fn scans_are_capped_and_can_leave_out_the_user_folder() {
    use std::fs;
    let text = fs::read_to_string(root().join("salamander-c5/2026-12-18/manifest.toml")).unwrap();
    let embedded = ModelCatalog::scan_only_dirs::<Piano>(&[]);
    assert!(
        embedded
            .entries
            .iter()
            .all(|e| e.source == ModelSource::Embedded)
    );

    let many = tempfile::tempdir().unwrap();
    for i in 0..ModelCatalog::MAX_SCAN_ENTRIES + 2 {
        let path = many.path().join(format!("{i:04}"));
        fs::create_dir(&path).unwrap();
        fs::write(path.join("manifest.toml"), &text).unwrap();
        fs::write(path.join("model.safetensors"), b"invalid").unwrap();
    }
    let catalog = ModelCatalog::scan_only_dirs::<Piano>(&[many.path().to_owned()]);
    assert_eq!(
        catalog.entries.len() - embedded.entries.len(),
        ModelCatalog::MAX_SCAN_ENTRIES
    );
    assert!(
        catalog
            .warnings
            .iter()
            .any(|w| w.message.contains("Model limit"))
    );

    let wide = tempfile::tempdir().unwrap();
    for i in 0..ModelCatalog::MAX_SCAN_DIRS + 2 {
        fs::create_dir(wide.path().join(format!("{i:04}"))).unwrap();
    }
    let catalog = ModelCatalog::scan_only_dirs::<Piano>(&[wide.path().to_owned()]);
    assert!(
        catalog
            .warnings
            .iter()
            .any(|w| w.message.contains("Directory limit"))
    );
}

#[test]
fn discovery_limits_and_metadata_only() {
    use std::fs;
    let temp = tempfile::tempdir().unwrap();
    let root_dir = temp.path().canonicalize().unwrap();
    let text = fs::read_to_string(root().join("salamander-c5/2026-12-18/manifest.toml")).unwrap();
    let create = |name: &str, manifest: &str| {
        let path = root_dir.join(name);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("manifest.toml"), manifest).unwrap();
        fs::write(path.join("model.safetensors"), b"invalid").unwrap();
        path
    };
    let explicit = create("variant/one", &text);
    let regular = create("a/b/c", &text);
    create("a/b/c/d", &text);
    create(".git/skip", &text);
    let corrupt = create("bad", "invalid");
    let too_big = create("huge", &format!("{text}{}", " ".repeat(256 * 1024)));
    #[cfg(unix)]
    std::os::unix::fs::symlink(&root_dir, root_dir.join("a/loop")).unwrap();
    let c = ModelCatalog::scan::<Piano>(
        &[root_dir.clone(), root_dir.clone()],
        std::slice::from_ref(&explicit),
    );
    let entries = c
        .entries
        .iter()
        .filter(|e| match &e.source {
            ModelSource::ExplicitPath(p) | ModelSource::UserDir(p) => p.starts_with(&root_dir),
            _ => false,
        })
        .collect::<Vec<_>>();
    assert_eq!(entries.len(), 2);
    assert!(
        entries
            .iter()
            .any(|e| e.source == ModelSource::ExplicitPath(explicit.clone()))
    );
    assert!(
        entries
            .iter()
            .any(|e| e.source == ModelSource::UserDir(regular.clone()))
    );
    assert!(entries.iter().all(|e| e.size_bytes == 7));
    assert!(c.warnings.iter().any(|w| w.path == corrupt));
    assert!(
        c.warnings
            .iter()
            .any(|w| w.path == too_big && w.message.contains("256"))
    );
    let piano = Piano::new().unwrap();
    assert!(piano.load_model(entries[0]).is_err());
}
