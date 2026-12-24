//! T-118: notes played while an engine swap fades out reach the new engine as they were played:
//! held up by a pedal after their release, and at the set gain.

use instruments_dsp::{Event, Processor, db_to_gain};
use instruments_instrument::{Engine, Instrument, ModelCatalog, ModelManager};
use instruments_piano::{
    Piano, PianoEngine,
    dsp::{QualityLevel, QualityProfile, SettingsRequests},
    model_file::PianoModelV8,
    params::{GAIN, STRIKE_VARIATION},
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
    // The two engines have played different numbers of strikes, so their draws would differ (T-130).
    piano.store().cells()[STRIKE_VARIATION].set_from_host(0.0);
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

/// Review M2: a note struck and released under the sustain pedal during a fade already fired its
/// key-release noise during the fade-out, and the sustain pedal was already down. Replaying the
/// ringing note on the new layout or switched engine must not emit a duplicate release thud or a
/// phantom pedal-down thump/breath.
#[test]
fn replaying_a_released_note_across_a_swap_adds_no_release_or_pedal_noise() {
    // 1. Internal quality swap on both cores.
    for name in [
        "salamander-c5/2026-12-18",
        "salamander-c5-physical/2026-12-10",
    ] {
        let model = PianoModelV8::load(&root().join(name)).unwrap();
        let run = |noise: f32| {
            let requests = Arc::new(SettingsRequests::default());
            requests.set_quality_level(QualityLevel::Ultra as usize);
            let mut engine = PianoEngine::new(&model).unwrap();
            engine.activate(RATE, requests.clone()).unwrap();
            engine.set_room(false, 0.0);
            engine.set_release_noise_amount(noise);
            engine.set_pedal_noise_amount(noise);
            engine.event(Event::Sustain(1.0));
            engine.event(Event::NoteOn {
                key: 45,
                velocity: 0.05,
            });
            render(4, |l, r| engine.render(l, r));
            requests.set_quality_level(QualityLevel::Low as usize);
            assert!(requests.refresh_sync(WAIT));
            render(1, |l, r| engine.render(l, r));
            assert_eq!(engine.effective_quality(), QualityProfile::ULTRA);
            engine.event(on(72));
            engine.event(off(72));
            render(3, |l, r| engine.render(l, r));
            assert_eq!(engine.effective_quality(), QualityProfile::LOW);
            render(20, |l, r| engine.render(l, r))
        };
        let with_noise = run(1.0);
        let silent_noise = run(0.0);
        let diff = with_noise
            .iter()
            .zip(&silent_noise)
            .fold(0f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(
            diff < 1e-6,
            "{name}: quality swap replay emitted spurious release/pedal noise (max diff {diff:e})"
        );
    }

    // 2. Outer model switch via AudioEngineSlot while sustain is already down.
    let run_switch = |noise: f32| {
        let piano = Arc::new(Piano::new().unwrap());
        let manager = ModelManager::new(piano.clone(), ModelCatalog::scan::<Piano>(&[root()], &[]));
        let mut engine = piano.engine().unwrap();
        Engine::activate(&mut engine, &piano, RATE, BLOCK).unwrap();
        let mut slot = manager.attach_audio(engine, RATE, BLOCK);
        slot.reset();
        slot.engine_mut().set_room(false, 0.0);
        slot.engine_mut().set_release_noise_amount(noise);
        slot.engine_mut().set_pedal_noise_amount(noise);
        // Set noise parameters on the shared store (in percent) so the switched-in engine receives them too.
        for (id, value) in [
            (instruments_piano::params::RELEASE_NOISE, noise * 100.0),
            (instruments_piano::params::PEDAL_NOISE, noise * 100.0),
        ] {
            piano.store().cells()[id].set_from_host(value);
        }
        slot.event(Event::Sustain(1.0));
        // Let any initial pedal-down sound finish, leaving a quiet note ringing so the switch fades.
        render(40, |l, r| {
            slot.begin_block();
            slot.render_segment(l, r);
            slot.end_block();
        });
        slot.event(Event::NoteOn {
            key: 45,
            velocity: 0.05,
        });
        let key = manager
            .catalog()
            .entries
            .iter()
            .find(|e| e.kind_label == "measured-modal (student)")
            .unwrap()
            .key
            .clone();
        manager.request_switch(&key).unwrap();
        let end = Instant::now() + WAIT;
        // Strike and release on every block until the swap installs (just like `across_a_switch`)
        // so the released note is guaranteed to land inside `Fade::Out` and be replayed.
        while slot.installed_generation() == 0 {
            assert!(Instant::now() < end, "{:?}", manager.status());
            render(1, |l, r| {
                slot.begin_block();
                slot.event(on(72));
                slot.event(off(72));
                slot.render_segment(l, r);
                slot.end_block();
            });
            std::thread::sleep(Duration::from_millis(1));
        }
        render(20, |l, r| {
            slot.begin_block();
            slot.render_segment(l, r);
            slot.end_block();
        })
    };
    let with_noise = run_switch(1.0);
    let silent_noise = run_switch(0.0);
    assert!(
        db(&silent_noise) > -60.0,
        "fixture: replayed note must be audible after the switch ({:.2} dB)",
        db(&silent_noise)
    );
    let diff = with_noise
        .iter()
        .zip(&silent_noise)
        .fold(0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(
        diff < 1e-6,
        "model switch emitted spurious release or pedal-down noise (max diff {diff:e})"
    );
}

/// Review M2 follow-up: `set_sustain` preserves the pedal-noise hysteresis state inside the
/// `(up, down)` band (0.30..0.40 by default) across a model switch in both directions.
#[test]
fn set_sustain_preserves_hysteresis_band_state() {
    let model = PianoModelV8::load(&root().join("salamander-c5/2026-12-18")).unwrap();
    let mut from_down = PianoEngine::new(&model).unwrap();
    from_down.prepare(RATE, BLOCK);
    from_down.set_sustain(0.35, true);
    assert!(
        from_down.sustain_engaged(),
        "eased from full down into hysteresis band stays engaged"
    );
    let mut from_up = PianoEngine::new(&model).unwrap();
    from_up.prepare(RATE, BLOCK);
    from_up.set_sustain(0.35, false);
    assert!(
        !from_up.sustain_engaged(),
        "pressed from up into hysteresis band stays disengaged"
    );
    // Outside the band, thresholds still win regardless of the carried hint.
    from_down.set_sustain(0.20, true);
    assert!(!from_down.sustain_engaged());
    from_up.set_sustain(0.50, false);
    assert!(from_up.sustain_engaged());
}
