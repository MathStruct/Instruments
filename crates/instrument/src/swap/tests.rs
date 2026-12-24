use super::*;
use crate::{InstrumentInfo, ModelSource, presets::ApplyReport};
use instruments_params::{
    Class, EditLimits, ModelId, ParamDesc, ParamStore, ParamTable, Scale, Snapshot, StringRecord,
};
use std::{io, path::Path, sync::atomic::AtomicUsize, time::Instant};

fn entry(name: &str) -> ModelEntry {
    let source = if name == "a" {
        ModelSource::Embedded
    } else {
        ModelSource::UserDir(std::path::PathBuf::from(name))
    };
    ModelEntry {
        key: name.into(),
        id: ModelId {
            name: name.into(),
            version: "1".into(),
        },
        display_name: name.into(),
        kind: "test".into(),
        kind_label: "test".into(),
        license: String::new(),
        sources_summary: String::new(),
        capabilities: Default::default(),
        size_bytes: 0,
        source,
    }
}
struct Test {
    active: Mutex<ModelEntry>,
    live: Arc<AtomicUsize>,
    builds: Mutex<Vec<(String, f64)>>,
    hold: AtomicBool,
}
struct Tone {
    live: Arc<AtomicUsize>,
    name: String,
    rate: f64,
    attacks: usize,
    releases: usize,
    threads: usize,
    pedal: bool,
    installed_engaged: Option<bool>,
    /// The constant level it renders: below the slot's limiter ceiling, except model `loud`.
    level: f32,
}
impl Drop for Tone {
    fn drop(&mut self) {
        self.live.fetch_sub(1, AcqRel);
    }
}
const fn controlled(id: u32, labels: &'static [&'static str], max: f32) -> ParamDesc {
    ParamDesc {
        id,
        name: "",
        key: "",
        short: "",
        description: "",
        group: "",
        unit: "",
        labels,
        min: 0.0,
        max,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 0,
        automatable: true,
    }
}
static CONTROLLED: [ParamDesc; 2] = [controlled(1, &[], 50.0), controlled(2, &["Off", "On"], 1.0)];
impl Instrument for Test {
    const INFO: InstrumentInfo = InstrumentInfo {
        id: "test",
        name: "Test",
        description: "",
        preset_extension: "",
        factory_presets: &[],
    };
    const GAIN: usize = 0;
    const PARAMETERS: ParamTable = ParamTable::new(&CONTROLLED);
    const EXPRESSION: Option<usize> = Some(0);
    const MODULATION: Option<usize> = Some(1);
    const EDIT_LIMITS: EditLimits = EditLimits {
        first_note: 0,
        last_note: 0,
        strings_per_note: 0,
        note_records: 0,
        string_records: 0,
    };
    type Engine = Tone;
    type LoadedModel = ModelEntry;
    fn new() -> Result<Self, String> {
        Ok(Self {
            active: Mutex::new(entry("a")),
            live: Arc::default(),
            builds: Mutex::default(),
            hold: false.into(),
        })
    }
    fn with_model_directory(_: &Path) -> Result<Self, String> {
        Self::new()
    }
    fn store(&self) -> &ParamStore {
        unreachable!()
    }
    fn sync_params(&self) {}
    fn param_changed(&self, _: usize) {}
    fn snapshot(&self) -> Snapshot {
        Snapshot::default()
    }
    fn apply(&self, _: &Snapshot) -> Result<(ApplyReport, Vec<String>), String> {
        Ok(Default::default())
    }
    fn set_offline(&self, _: bool, _: Duration) {}
    fn validate_preset(_: &Snapshot) -> Result<(), String> {
        Ok(())
    }
    fn accepts_key(&self, _: u8) -> bool {
        true
    }
    fn shape_velocity(&self, v: f32) -> f32 {
        v
    }
    fn engine(&self) -> Result<Tone, String> {
        self.engine_for_model(&self.active_model())
    }
    fn active_model(&self) -> ModelEntry {
        self.active.lock().unwrap().clone()
    }
    fn load_model(&self, e: &ModelEntry) -> Result<Self::LoadedModel, String> {
        if e.key == "bad" {
            Err("invalid".into())
        } else {
            Ok(e.clone())
        }
    }
    fn set_loaded_model(&self, e: ModelEntry) {
        *self.active.lock().unwrap() = e
    }
    fn engine_for_model(&self, e: &ModelEntry) -> Result<Tone, String> {
        self.live.fetch_add(1, AcqRel);
        Ok(Tone {
            live: self.live.clone(),
            name: e.key.clone(),
            rate: 0.,
            attacks: 0,
            releases: 0,
            threads: 1,
            pedal: false,
            installed_engaged: None,
            level: if e.key == "loud" { 8. } else { 0.5 },
        })
    }
}
impl Processor for Tone {
    fn prepare(&mut self, _: f64, _: usize) {}
    fn reset(&mut self) {}
    fn event(&mut self, e: Event) {
        if matches!(e, Event::NoteOn { .. }) {
            self.attacks += 1;
        }
        if matches!(e, Event::NoteOff { .. }) {
            self.releases += 1;
        }
        if let Event::Sustain(travel) = e {
            self.pedal = travel > 0.;
        }
    }
    fn render(&mut self, l: &mut [f32], r: &mut [f32]) {
        l.fill(self.level);
        r.fill(-self.level)
    }
    fn is_active(&self) -> bool {
        true
    }
}
impl Engine for Tone {
    type Instrument = Test;
    fn activate(&mut self, i: &Test, rate: f64, _: usize) -> Result<(), String> {
        self.rate = rate;
        i.builds.lock().unwrap().push((self.name.clone(), rate));
        wait(|| !i.hold.load(Acquire));
        Ok(())
    }
    fn latency_samples(&self) -> u32 {
        if self.name == "a" { 0 } else { 40 }
    }
    fn begin_block(&mut self) {}
    fn end_block(&mut self) {}
    fn choke(&mut self, _: u8) {}
    fn set_gain(&mut self, _: f32) {}
    fn sustain_engaged(&self) -> bool {
        self.pedal
    }
    fn set_sustain(&mut self, travel: f32, engaged: bool) {
        self.pedal = travel > 0.;
        self.installed_engaged = Some(engaged);
    }
    fn release_silent(&mut self, _: u8) {
        self.releases += 1;
    }
    fn caught(&self, _: u8) -> bool {
        false
    }
    fn rings_released(&self, _: u8) -> bool {
        self.pedal
    }
    fn threads(&self) -> usize {
        self.threads
    }
    fn set_threads(&mut self, threads: usize) -> io::Result<()> {
        self.threads = threads;
        Ok(())
    }
    fn render_segment(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.render(l, r)
    }
    fn render_segment_with_external(
        &mut self,
        l: &mut [f32],
        r: &mut [f32],
        _: &ExternalPoolHandle,
        _: impl FnMut(usize) -> bool,
    ) {
        self.render(l, r)
    }
    fn initialize_params(&mut self, _: &Test) {}
    fn apply_params(&mut self, _: &Test) {}
    fn param_changed(&mut self, _: &Test, _: usize) {}
}
fn wait(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !ready() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(1))
    }
}
fn manager() -> ModelManager<Test> {
    ModelManager::new(
        Arc::new(Test::new().unwrap()),
        ModelCatalog {
            entries: ["a", "b", "c", "d", "bad", "loud"].map(entry).into(),
            warnings: vec![],
        },
    )
}
#[test]
fn stale_rate_is_rebuilt_and_offline_installs_without_render() {
    let m = manager();
    let mut slot = m.activate(48000., 2048).unwrap();
    slot.event(Event::Gain(1.));
    slot.set_offline(true);
    m.request_switch("b").unwrap();
    wait(|| !slot.incoming.is_empty());
    slot.rate = 96000.;
    slot.begin_block();
    assert_eq!(slot.installed_generation(), 0);
    wait(|| !slot.incoming.is_empty());
    slot.begin_block();
    assert_eq!(slot.engine().rate, 96000.);
    assert_eq!(slot.installed_generation(), 1);
    assert!(m.take_latency_changed());
    assert!(!m.take_latency_changed());
    assert_eq!(m.active_latency_samples(), 40);
    drop(slot);
    assert_eq!(m.active_entry().key, "b");
    assert_eq!(m.instrument().live.load(Acquire), 0);
}
#[test]
fn newest_request_wins_and_fade_splits_large_blocks() {
    let m = manager();
    let mut slot = m.activate(48000., 2048).unwrap();
    slot.event(Event::Gain(1.));
    let i = m.instrument();
    i.hold.store(true, Release);
    m.request_switch("b").unwrap();
    wait(|| i.live.load(Acquire) == 2);
    m.request_switch("c").unwrap();
    m.request_switch("d").unwrap();
    i.hold.store(false, Release);
    wait(|| !slot.incoming.is_empty());
    slot.begin_block();
    assert_eq!(m.active_entry().key, "a");
    slot.event(Event::NoteOn {
        key: 60,
        velocity: 0.8,
    });
    slot.event(Event::NoteOn {
        key: 62,
        velocity: 0.7,
    });
    slot.event(Event::NoteOff { key: 62 });
    let mut l = [0.; 2048];
    let mut r = l;
    slot.render_segment(&mut l, &mut r);
    assert_eq!(
        [l[0], l[719], l[720], l[959], l[2047]],
        [0.5, 0., 0., 0.5, 0.5]
    );
    assert!(l.windows(2).all(|p| (p[1] - p[0]).abs() < 0.0043));
    assert!(l.iter().zip(r).all(|(a, b)| *a == -b));
    assert_eq!(slot.engine().name, "d");
    assert_eq!(slot.engine().attacks, 1);
    wait(|| m.active_entry().key == "d");
    assert_eq!(i.builds.lock().unwrap().len(), 3);
    m.request_switch("bad").unwrap();
    wait(|| matches!(m.status(), ModelSwitchStatus::Failed { .. }));
    assert_eq!(m.active_entry().key, "d");
    drop(slot);
    assert_eq!(i.live.load(Acquire), 0);
}
#[test]
fn shutdown_with_both_credits_in_use() {
    let m = manager();
    m.request_switch("b").unwrap();
    wait(|| m.active_entry().key == "b");
    let slot = m.activate(48000., 128).unwrap();
    m.request_switch("c").unwrap();
    wait(|| slot.incoming.slots() == 1);
    m.request_switch("d").unwrap();
    wait(|| slot.incoming.slots() == 2);
    drop(slot);
    assert_eq!(m.instrument().live.load(Acquire), 0);
    assert_eq!(m.active_entry().key, "d");
}

#[test]
fn two_queued_engines_install_only_the_newest() {
    let m = manager();
    let mut slot = m.activate(48000., 128).unwrap();
    slot.set_offline(true);
    slot.event(Event::Gain(1.));
    m.request_switch("b").unwrap();
    wait(|| slot.incoming.slots() == 1);
    m.request_switch("c").unwrap();
    wait(|| slot.incoming.slots() == 2);
    slot.begin_block();
    assert_eq!(slot.engine().name, "c");
    wait(|| m.active_entry().key == "c" && m.instrument().live.load(Acquire) == 1);
    drop(slot);
    assert_eq!(m.instrument().live.load(Acquire), 0);
}

#[test]
fn missing_version_restores_default_and_reports_fallback() {
    let m = manager();
    m.restore_sync(&entry("b").id).unwrap();
    assert_eq!(m.active_entry().key, "b");
    let mut missing = entry("b").id;
    missing.version = "2".into();
    let generation = m.generation();
    m.restore_sync(&missing).unwrap();
    assert!(m.generation() > generation);
    assert_eq!(m.active_entry().key, "a");
    assert_eq!(
        m.status(),
        ModelSwitchStatus::Fallback {
            requested: missing,
            active_name: "a".into()
        }
    );
}

fn record() -> StringRecord {
    StringRecord {
        midi: 60,
        string: 1,
        field: 1,
        value: 4.,
    }
}
fn saved(model: ModelId) -> Snapshot {
    Snapshot {
        model: Some(model),
        strings: vec![record()],
        ..Default::default()
    }
}
fn settle(m: &ModelManager<Test>, slot: &mut AudioEngineSlot<Test>) {
    slot.set_offline(true);
    wait(|| {
        slot.begin_block();
        !m.loading()
    });
}

#[test]
fn a_pending_switch_is_what_gets_saved() {
    let m = manager();
    let mut slot = m.activate(48000., 128).unwrap();
    slot.event(Event::Gain(1.));
    m.instrument().hold.store(true, Release);
    m.apply_snapshot(&saved(entry("b").id)).unwrap();
    let pending = m.snapshot();
    assert_eq!(pending.model, Some(entry("b").id));
    assert_eq!(pending.strings, [record()]);
    m.instrument().hold.store(false, Release);
    settle(&m, &mut slot);
    // A restore is not a change the player made.
    assert!(!m.take_switch_committed());
    m.request_switch("c").unwrap();
    assert_eq!(m.snapshot().model, Some(entry("c").id));
    settle(&m, &mut slot);
    assert!(m.take_switch_committed());
}

#[test]
fn an_unloadable_model_falls_back_before_and_during_audio() {
    let bad = entry("bad").id;
    let fallback = ModelSwitchStatus::Fallback {
        requested: bad.clone(),
        active_name: "a".into(),
    };
    for start in ["a", "b"] {
        let m = manager();
        m.switch_sync(start).unwrap();
        m.apply_snapshot(&saved(bad.clone())).unwrap();
        assert_eq!(m.active_entry().key, "a");
        assert_eq!(m.status(), fallback);
        assert_eq!(m.snapshot().model, Some(bad.clone()));
        assert_eq!(m.snapshot().strings, [record()]);

        let m = manager();
        m.switch_sync(start).unwrap();
        let mut slot = m.activate(48000., 128).unwrap();
        slot.event(Event::Gain(1.));
        m.apply_snapshot(&saved(bad.clone())).unwrap();
        slot.set_offline(true);
        wait(|| {
            slot.begin_block();
            !m.loading() && m.active_entry().key == "a"
        });
        assert_eq!(slot.engine().name, "a");
        assert_eq!(m.status(), fallback);
        assert_eq!(m.snapshot().model, Some(bad.clone()));
        assert_eq!(m.snapshot().strings, [record()]);
    }
}

#[test]
fn a_missing_model_is_saved_until_another_is_chosen() {
    let mut missing = entry("b").id;
    missing.version = "2".into();
    for choice in ["a", "c"] {
        let m = manager();
        m.apply_snapshot(&saved(missing.clone())).unwrap();
        assert_eq!(m.snapshot().model, Some(missing.clone()));
        assert_eq!(m.snapshot().strings, [record()]);
        m.switch_sync(choice).unwrap();
        assert_eq!(m.status(), ModelSwitchStatus::Idle);
        assert_eq!(m.snapshot().model, None);
        assert!(m.snapshot().strings.is_empty());
    }
}

#[test]
fn a_pending_fallback_report_names_the_fallback() {
    let m = manager();
    m.switch_sync("b").unwrap();
    let mut slot = m.activate(48000., 128).unwrap();
    slot.event(Event::Gain(1.));
    m.instrument().hold.store(true, Release);
    let mut missing = entry("c").id;
    missing.version = "2".into();
    let (report, warnings) = m.apply_snapshot(&saved(missing.clone())).unwrap();
    assert_eq!(report.model_mismatch, Some((missing, entry("a").id)));
    assert_eq!(report.kept_string_edits, 0);
    assert_eq!(report.dropped_string_edits, 1);
    assert!(
        warnings.iter().all(|w| !w.contains("\"b\"")),
        "{warnings:?}"
    );
    m.instrument().hold.store(false, Release);
    settle(&m, &mut slot);
}

#[test]
fn the_thread_hook_surrounds_worker_creation() {
    let m = manager();
    let inside = Arc::new(AtomicUsize::new(0));
    let count = inside.clone();
    m.set_thread_hook(Some(Arc::new(move |create: &mut dyn FnMut()| {
        create();
        count.fetch_add(1, AcqRel);
    })));
    let mut engine = m.instrument().engine().unwrap();
    engine.set_threads(3).unwrap();
    let mut slot = m.attach_audio(engine, 48000., 128);
    slot.event(Event::Gain(1.));
    m.request_switch("b").unwrap();
    settle(&m, &mut slot);
    assert_eq!(slot.engine().threads, 3);
    assert_eq!(inside.load(Acquire), 1);
}

#[test]
fn a_failed_newer_request_cancels_the_prepared_engine() {
    for fading in [false, true] {
        let m = manager();
        let mut slot = m.activate(48000., 2048).unwrap();
        slot.event(Event::Gain(1.));
        m.request_switch("b").unwrap();
        wait(|| slot.incoming.slots() == 1);
        let mut l = [0.; 256];
        let mut r = l;
        let mut level = 0.5;
        if fading {
            slot.begin_block();
            slot.render_segment(&mut l, &mut r);
            level = l[255];
        }
        m.request_switch("bad").unwrap();
        wait(|| matches!(m.status(), ModelSwitchStatus::Failed { .. }));
        slot.begin_block();
        let mut after = [0.; 2048];
        let mut other = after;
        slot.render_segment(&mut after, &mut other);
        assert!((after[0] - level).abs() < 0.01, "{} {level}", after[0]);
        assert_eq!(after[2047], 0.5);
        assert_eq!(slot.engine().name, "a");
        assert_eq!(m.active_entry().key, "a");
        wait(|| m.instrument().live.load(Acquire) == 1);
    }
}

#[test]
fn a_pedalled_staccato_note_inside_the_fade_reaches_the_new_engine() {
    for (pedal, lift, expected) in [(1., false, 1), (0., false, 0), (1., true, 0)] {
        let m = manager();
        let mut slot = m.activate(48000., 2048).unwrap();
        slot.event(Event::Gain(1.));
        slot.event(Event::Sustain(pedal));
        m.request_switch("b").unwrap();
        wait(|| slot.incoming.slots() == 1);
        slot.begin_block();
        slot.event(Event::NoteOn {
            key: 60,
            velocity: 0.8,
        });
        slot.event(Event::NoteOff { key: 60 });
        if lift {
            slot.event(Event::Sustain(0.));
        }
        let mut l = [0.; 2048];
        let mut r = l;
        slot.render_segment(&mut l, &mut r);
        assert_eq!(slot.engine().name, "b");
        assert_eq!(
            (slot.engine().attacks, slot.engine().releases),
            (expected, expected)
        );
    }
}

#[test]
fn ab_toggle_follows_the_latest_request() {
    let m = manager();
    let mut slot = m.activate(48000., 128).unwrap();
    slot.event(Event::Gain(1.));
    m.set_ab_slots(Some("a".into()), Some("b".into()));
    m.instrument().hold.store(true, Release);
    m.toggle_ab().unwrap();
    assert_eq!(m.target_key(), "b");
    m.toggle_ab().unwrap();
    assert_eq!(m.target_key(), "a");
    m.instrument().hold.store(false, Release);
    settle(&m, &mut slot);
    assert_eq!(m.active_entry().key, "a");

    m.set_ab_slots(Some("a".into()), Some("a".into()));
    let (generation, installed) = (m.generation(), slot.installed_generation());
    m.toggle_ab().unwrap();
    m.request_switch("a").unwrap();
    assert!(!m.loading());
    assert_eq!(m.generation(), generation);
    slot.begin_block();
    assert_eq!(slot.installed_generation(), installed);
}

#[test]
fn an_idle_loader_sleeps() {
    let m = manager();
    let slot = m.activate(48000., 128).unwrap();
    let passes = || m.shared.loader_passes.load(Acquire);
    wait(|| passes() > 0);
    thread::sleep(Duration::from_millis(20));
    let before = passes();
    thread::sleep(Duration::from_millis(100));
    // Spurious wakeups are allowed; polling would make about a hundred.
    assert!(passes() - before < 5);
    drop(slot);
}

#[test]
fn waiting_for_a_pending_switch_readies_the_first_offline_block() {
    let m = manager();
    let mut slot = m.activate(48000., 128).unwrap();
    slot.event(Event::Gain(1.));
    m.instrument().hold.store(true, Release);
    m.request_switch("b").unwrap();
    assert!(!m.wait_pending(Duration::from_millis(10)));
    let instrument = m.instrument().clone();
    let release = thread::spawn(move || {
        thread::sleep(Duration::from_millis(30));
        instrument.hold.store(false, Release);
    });
    assert!(m.wait_pending(Duration::from_secs(5)));
    slot.set_offline(true);
    slot.begin_block();
    assert_eq!(slot.engine().name, "b");
    release.join().unwrap();
}

#[test]
fn rescans_run_in_the_background_one_at_a_time() {
    let m = manager();
    let (send, receive) = std::sync::mpsc::channel::<()>();
    let generation = m.generation();
    assert!(m.rescan_in_background(move || {
        receive.recv().unwrap();
        ModelCatalog {
            entries: vec![entry("a"), entry("c")],
            warnings: vec![],
        }
    }));
    assert_eq!(m.generation(), generation);
    assert!(!m.rescan_in_background(ModelCatalog::default));
    send.send(()).unwrap();
    wait(|| m.generation() > generation);
    assert_eq!(m.ab_slots(), (Some("a".into()), Some("c".into())));
}

/// T-111 D3: whatever the engine renders, the slot's output stays at or below the limiter's
/// ceiling, and a model below the ceiling passes bit-exact (the tests above).
#[test]
fn the_slot_limits_an_engine_far_above_full_scale() {
    let m = manager();
    let mut slot = m.activate(48000., 2048).unwrap();
    slot.event(Event::Gain(1.));
    slot.set_offline(true);
    m.request_switch("loud").unwrap();
    wait(|| !slot.incoming.is_empty());
    slot.begin_block();
    assert_eq!(slot.engine().name, "loud");
    let ceiling = instruments_dsp::limiter::CEILING;
    for _ in 0..4 {
        let mut l = [0.; 2048];
        let mut r = l;
        slot.render_segment(&mut l, &mut r);
        assert!(l.iter().chain(&r).all(|x| x.abs() <= ceiling), "{}", l[0]);
        assert!((l[2047] - ceiling).abs() < 1e-6 && r[2047] == -l[2047]);
    }
}

#[test]
fn install_carries_sustain_engaged_from_old_engine() {
    for engaged in [false, true] {
        let m = manager();
        let mut slot = m.activate(48000., 128).unwrap();
        slot.event(Event::Gain(1.));
        slot.set_offline(true);
        slot.event(Event::Sustain(if engaged { 0.5 } else { 0.0 }));
        m.request_switch("b").unwrap();
        wait(|| !slot.incoming.is_empty());
        slot.begin_block();
        assert_eq!(slot.engine().name, "b");
        assert_eq!(slot.engine().installed_engaged, Some(engaged));
    }
}

/// The expression pedal and the modulation wheel move the parameters the instrument names; a
/// switch flips at the middle of the wheel's way.
#[test]
fn expression_and_modulation_reach_the_named_parameters() {
    use instruments_params::midi_map::{Message, Source};
    let ask = |source, value| {
        crate::expression::<Test>(Message {
            source,
            channel: 0,
            value,
        })
    };
    assert_eq!(ask(Source::Cc(11), 127), Some((0, 50.0)));
    assert_eq!(ask(Source::Cc(11), 0), Some((0, 0.0)));
    assert_eq!(ask(Source::Cc(1), 63), Some((1, 0.0)));
    assert_eq!(ask(Source::Cc(1), 64), Some((1, 1.0)));
    assert_eq!(ask(Source::Cc(2), 64), None);
}
