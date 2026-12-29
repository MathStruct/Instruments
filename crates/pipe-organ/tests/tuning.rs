//! Outside tunings through the instrument, as a front end drives it (O-011).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use instruments_dsp::{Event, Processor};
use instruments_instrument::{Engine, Instrument};
use instruments_params::TuningFiles;
use instruments_pipe_organ::PipeOrgan;
use instruments_pipe_organ::params::{A4, FIRST_STOP, MTS, ROOM, SPREAD, STOPS, TEMPERAMENT};
use instruments_pipe_organ::tuning::Master;

/// Equal temperament at A4 = 432 Hz without F sharp, while connected.
#[derive(Debug, Default)]
struct Stand(AtomicBool);

impl Master for Stand {
    fn note_frequencies(&self, out: &mut [f64; 128]) -> bool {
        for (note, hz) in out.iter_mut().enumerate() {
            *hz = 432.0 * ((note as f64 - 69.0) / 12.0).exp2();
        }
        self.is_connected()
    }
    fn should_filter_note(&self, note: u8) -> bool {
        note % 12 == 6
    }
    fn is_connected(&self) -> bool {
        self.0.load(Relaxed)
    }
}

/// The white keys at A4 = 450 Hz.
fn scala() -> TuningFiles {
    TuningFiles {
        scl_name: "12.scl".into(),
        scl: "12\n12\n100.\n200.\n300.\n400.\n500.\n600.\n700.\n800.\n900.\n1000.\n1100.\n2/1\n"
            .into(),
        kbm_name: "white.kbm".into(),
        kbm: "12\n0\n127\n60\n69\n450.0\n12\n0\nx\n2\nx\n4\n5\nx\n7\nx\n9\nx\n11\n".into(),
    }
}

fn set(organ: &PipeOrgan, index: usize, value: f32) {
    organ.store().cells()[index].set_from_host(value);
}

/// The frequency of a tone by its rising zero crossings after a low-pass.
fn pitch(engine: &mut <PipeOrgan as Instrument>::Engine, organ: &PipeOrgan) -> f64 {
    let (mut left, mut right) = ([0.0; 128], [0.0; 128]);
    let (mut low, mut crossings) = ([0.0f32; 3], Vec::new());
    for block in 0..750 {
        engine.begin_block();
        engine.apply_params(organ);
        engine.render_segment(&mut left, &mut right);
        for (i, x) in left.iter().enumerate() {
            let old = low[2];
            low[0] += 0.05 * (x - low[0]);
            low[1] += 0.05 * (low[0] - low[1]);
            low[2] += 0.05 * (low[1] - low[2]);
            if block >= 375 && old < 0.0 && low[2] >= 0.0 {
                let part = f64::from(old / (old - low[2]));
                crossings.push(f64::from(block * 128 + i as i32) - 1.0 + part);
            }
        }
    }
    let periods = crossings.len() - 1;
    48_000.0 * periods as f64 / (crossings[periods] - crossings[0])
}

#[test]
fn a_master_comes_before_scala_and_scala_before_the_temperament() {
    let master = Arc::new(Stand::default());
    let organ = PipeOrgan::with_master(master.clone()).unwrap();
    for (i, stop) in STOPS.iter().enumerate() {
        set(
            &organ,
            FIRST_STOP + i,
            f32::from(u8::from(stop.rank == "great_principal_8")),
        );
    }
    set(&organ, ROOM, 0.0);
    set(&organ, SPREAD, 0.0);
    set(&organ, A4, 415.0);
    let mut engine = organ.engine().unwrap();
    Engine::activate(&mut engine, &organ, 48_000.0, 128).unwrap();
    let key = organ.route_key(0, 69, 0).unwrap();
    engine.event(Event::NoteOn { key, velocity: 0.7 });
    let mut check = |hz: f64, what: &str| {
        let cents = 1200.0 * (pitch(&mut engine, &organ) / hz).log2();
        assert!(cents.abs() < 2.0, "{what}: {cents:.2} cents from {hz}");
    };
    check(415.0, "own tuning");
    assert_eq!(organ.param_disabled_reason(A4), None);

    let mut snapshot = organ.snapshot();
    snapshot.tuning = Some(scala());
    organ.apply(&snapshot).unwrap();
    check(450.0, "Scala");
    assert_eq!(organ.snapshot().tuning, Some(scala()));
    assert!(organ.route_key(0, 61, 0).is_none() && organ.route_key(1, 66, 0).is_none());
    assert_eq!(
        organ.param_disabled_reason(TEMPERAMENT),
        Some("reason.scala_active")
    );

    master.0.store(true, Relaxed);
    check(432.0, "master");
    assert!(organ.route_key(0, 61, 0).is_some() && organ.route_key(1, 66, 0).is_none());
    assert!(!organ.accepts_key(organ.route_key(0, 65, 0).unwrap() + 1));
    assert_eq!(organ.param_disabled_reason(A4), Some("reason.mts_active"));

    set(&organ, MTS, 0.0);
    check(450.0, "master not followed");

    snapshot.tuning.as_mut().unwrap().scl = "nonsense".into();
    assert!(PipeOrgan::validate_preset(&snapshot).is_err());
    assert!(organ.apply(&snapshot).is_err());
    check(450.0, "a refused scale changes nothing");

    master.0.store(false, Relaxed);
    snapshot.tuning = None;
    organ.apply(&snapshot).unwrap();
    check(415.0, "unloaded");
}

#[test]
fn a_saved_state_and_every_preset_find_the_built_in_model() {
    use instruments_instrument::{ModelCatalog, ModelManager, ModelSwitchStatus};
    let organ = PipeOrgan::with_master(Arc::new(Stand::default())).unwrap();
    let active = organ.active_model();
    let saved = organ.snapshot();
    assert_eq!(Some(&active.id), saved.model.as_ref());
    assert!(!active.license.is_empty());
    let manager = ModelManager::new(
        Arc::new(organ),
        ModelCatalog::scan_only_dirs::<PipeOrgan>(&[]),
    );
    manager.apply_snapshot(&saved).unwrap();
    assert_eq!(manager.status(), ModelSwitchStatus::Idle);
}
