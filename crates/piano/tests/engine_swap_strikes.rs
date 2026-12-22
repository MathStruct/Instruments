//! T-118: notes played while an engine swap fades out reach the new engine as they were played:
//! held up by a pedal after their release, and at the set gain.

use instruments_dsp::{Event, Processor, db_to_gain};
use instruments_instrument::{Engine, Instrument, ModelCatalog, ModelManager};
use instruments_piano::{
    Piano, PianoEngine,
    dsp::{QualityLevel, QualityProfile, SettingsRequests},
    model_file::PianoModelV8,
    params::GAIN,
};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

const RATE: f64 = 48_000.0;
const BLOCK: usize = 240; // 5 ms
const WAIT: Duration = Duration::from_secs(60);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../models/piano")
}

/// Renders `blocks` blocks and returns both channels' samples, interleaved by block.
fn render(blocks: usize, mut block: impl FnMut(&mut [f32], &mut [f32])) -> Vec<f32> {
    let mut out = Vec::new();
    for _ in 0..blocks {
        let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
        block(&mut l, &mut r);
        out.extend_from_slice(&l);
        out.extend_from_slice(&r);
    }
    out
}

fn db(x: &[f32]) -> f64 {
    10.0 * (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len() as f64)
        .max(1e-30)
        .log10()
}

const fn on(key: u8) -> Event {
    Event::NoteOn { key, velocity: 0.8 }
}
const fn off(key: u8) -> Event {
    Event::NoteOff { key }
}

/// Level (dB) from 25 to 250 ms after the swap Ultra → Low of a note played with `events`
/// inside the fade-out, and of the same events on an engine that is at Low already.
fn across_the_fade(model: &PianoModelV8, before: &[Event], events: &[Event]) -> (f64, f64) {
    let start = |level: QualityLevel| {
        let requests = Arc::new(SettingsRequests::default());
        requests.set_quality_level(level as usize);
        let mut engine = PianoEngine::new(model).unwrap();
        engine.activate(RATE, requests.clone()).unwrap();
        engine.set_room(false, 0.0);
        for &event in before {
            engine.event(event);
        }
        (engine, requests)
    };
    let (mut engine, requests) = start(QualityLevel::Ultra);
    // something quiet must sound, or the swap needs no fade
    engine.event(Event::NoteOn {
        key: 45,
        velocity: 0.05,
    });
    render(4, |l, r| engine.render(l, r));
    requests.set_quality_level(QualityLevel::Low as usize);
    assert!(requests.refresh_sync(WAIT));
    render(1, |l, r| engine.render(l, r)); // the 20 ms fade begins
    assert_eq!(engine.effective_quality(), QualityProfile::ULTRA, "fading");
    for &event in events {
        engine.event(event);
    }
    render(3, |l, r| engine.render(l, r));
    assert_eq!(engine.effective_quality(), QualityProfile::LOW, "swapped");
    render(5, |l, r| engine.render(l, r));
    let got = db(&render(45, |l, r| engine.render(l, r)));

    let (mut settled, _requests) = start(QualityLevel::Low);
    for &event in events {
        settled.event(event);
    }
    render(5, |l, r| settled.render(l, r));
    (got, db(&render(45, |l, r| settled.render(l, r))))
}

#[test]
fn a_note_released_inside_a_quality_fade_rings_on_as_its_pedal_says() {
    for name in [
        "salamander-c5/2026-12-18",
        "salamander-c5-physical/2026-12-10",
    ] {
        let model = PianoModelV8::load(&root().join(name)).unwrap();
        for (what, before, events) in [
            ("held", &[][..], &[on(72)][..]),
            ("sustain", &[Event::Sustain(1.0)], &[on(72), off(72)]),
            ("half pedal", &[Event::Sustain(0.5)], &[on(72), off(72)]),
            ("sostenuto", &[], &[on(72), Event::Sostenuto(true), off(72)]),
            ("no damper", &[], &[on(100), off(100)]),
            (
                "velocity 0 as the release",
                &[Event::Sustain(1.0)],
                &[
                    on(72),
                    Event::NoteOn {
                        key: 72,
                        velocity: 0.0,
                    },
                ],
            ),
        ] {
            let (got, want) = across_the_fade(&model, before, events);
            eprintln!("{name}, {what}: {got:.2} dB, settled {want:.2} dB");
            assert!(want > -70.0, "{name}, {what}: the fixture is silent");
            assert!((got - want).abs() < 1.0, "{name}, {what}: {got} vs {want}");
        }
        // Nothing holds these: the damper has ended them before the swap.
        let (held, _) = across_the_fade(&model, &[], &[on(72)]);
        for (what, before, events) in [
            ("staccato", &[][..], &[on(72), off(72)][..]),
            (
                "pedal lifted",
                &[Event::Sustain(1.0)],
                &[on(72), off(72), Event::Sustain(0.0)],
            ),
            (
                "sostenuto lifted",
                &[],
                &[
                    on(72),
                    Event::Sostenuto(true),
                    off(72),
                    Event::Sostenuto(false),
                ],
            ),
        ] {
            let (got, _) = across_the_fade(&model, before, events);
            assert!(got < held - 20.0, "{name}, {what}: {got} vs {held}");
        }
    }
}

/// Level (dB) from 10 to 110 ms after a switch to `target`, of C5 played with `events` in every
/// block until the switch, and of the same events on a settled engine of that model.
fn across_a_switch(target: &str, gain_db: f32, before: &[Event], events: &[Event]) -> (f64, f64) {
    let piano = Arc::new(Piano::new().unwrap());
    piano.store().cells()[GAIN].set_from_host(gain_db);
    let manager = ModelManager::new(piano.clone(), ModelCatalog::scan::<Piano>(&[root()], &[]));
    let gain = Event::Gain(db_to_gain(gain_db));
    let mut engine = piano.engine().unwrap();
    Engine::activate(&mut engine, &piano, RATE, BLOCK).unwrap();
    let mut slot = manager.attach_audio(engine, RATE, BLOCK);
    slot.event(gain);
    slot.reset();
    for &event in before {
        slot.event(event);
    }
    let key = manager
        .catalog()
        .entries
        .iter()
        .find(|e| e.kind_label == target)
        .unwrap()
        .key
        .clone();
    manager.request_switch(&key).unwrap();
    let end = Instant::now() + WAIT;
    while slot.installed_generation() == 0 {
        assert!(Instant::now() < end, "{:?}", manager.status());
        render(1, |l, r| {
            slot.begin_block();
            // the pedal as before each time, so that every block plays the same
            for &event in before.iter().chain(events) {
                slot.event(event);
            }
            slot.render_segment(l, r);
            slot.end_block();
        });
        std::thread::sleep(Duration::from_millis(1));
    }
    let mut run = |blocks| {
        render(blocks, |l, r| {
            slot.begin_block();
            slot.render_segment(l, r);
            slot.end_block();
        })
    };
    run(2);
    let got = db(&run(20));
    while manager.active_entry().key != key {
        assert!(Instant::now() < end, "{:?}", manager.status());
        std::thread::sleep(Duration::from_millis(1));
    }

    let mut settled = piano.engine().unwrap();
    Engine::activate(&mut settled, &piano, RATE, BLOCK).unwrap();
    settled.event(gain);
    for &event in before {
        settled.event(event);
    }
    render(400, |l, r| settled.render(l, r));
    for &event in events {
        settled.event(event);
    }
    render(2, |l, r| settled.render(l, r));
    (got, db(&render(20, |l, r| settled.render(l, r))))
}

#[test]
fn a_strike_across_a_model_switch_sounds_at_the_set_gain() {
    for target in ["measured-modal (student)", "physical"] {
        for gain_db in [-6.0, -40.0] {
            let (got, want) = across_a_switch(target, gain_db, &[], &[on(72)]);
            eprintln!("{target}, gain {gain_db}: {got:.2} dB, settled {want:.2} dB");
            assert!(
                (got - want).abs() < 0.5,
                "{target}, gain {gain_db}: {got} vs {want}"
            );
        }
    }
}

#[test]
fn a_note_released_inside_a_model_switch_rings_on_as_its_pedal_says() {
    for (what, before, events) in [
        (
            "sustain",
            &[Event::Sustain(1.0)][..],
            &[on(72), off(72)][..],
        ),
        ("half pedal", &[Event::Sustain(0.45)], &[on(72), off(72)]),
        (
            "sostenuto",
            &[Event::Sostenuto(false)],
            &[on(72), Event::Sostenuto(true), off(72)],
        ),
        ("no damper", &[], &[on(100), off(100)]),
        (
            "soft pedal at the strike",
            &[],
            &[Event::Soft(1.0), on(72), Event::Soft(0.0)],
        ),
    ] {
        let (got, want) = across_a_switch("physical", -6.0, before, events);
        eprintln!("{what}: {got:.2} dB, settled {want:.2} dB");
        assert!((got - want).abs() < 0.5, "{what}: {got} vs {want}");
    }
}
