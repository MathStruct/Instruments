//! T-010: continuous sustain with a half-pedal zone, sostenuto, soft pedal.

use super::*;

/// The key's decay rate (1/s) over one block, from its first and last sample's amplitude.
fn rate(samples: &[[f32; 512]; 2]) -> f64 {
    let amp = |i: usize| amplitude([samples[0][i], samples[1][i]]);
    (amp(0) / amp(511)).ln() * RATE / 511.0
}

/// A struck C4, past its hammer contact, then released.
fn released() -> PianoEngine {
    let mut engine = partial(C4);
    engine.event(STRIKE);
    block(&mut engine);
    engine.event(Event::NoteOff { key: 60 });
    engine
}

fn events_and_block(engine: &mut PianoEngine, events: &[Event]) -> [[f32; 512]; 2] {
    let (mut l, mut r) = ([0.0; 512], [0.0; 512]);
    assert_no_alloc(|| {
        for &e in events {
            engine.event(e);
        }
        engine.render(&mut l, &mut r);
    });
    [l, r]
}

#[test]
fn the_ends_of_the_travel_are_today_s_on_and_off() {
    // fully down: a released key rings exactly like a held one
    let mut held = partial(C4);
    held.event(STRIKE);
    block(&mut held);
    let mut pedalled = released();
    pedalled.event(Event::Sustain(1.0));
    for _ in 0..3 {
        assert_eq!(block(&mut pedalled), block(&mut held));
    }
    // fully up: the damped rate
    let mut up = released();
    up.event(Event::Sustain(0.0));
    let r = rate(&block(&mut up));
    assert!((r / (2.0 * DECAY) - 1.0).abs() < 1e-4, "{r}");
    assert!((rate(&block(&mut held)) / DECAY - 1.0).abs() < 1e-4);
}

#[test]
fn half_pedal_blends_the_free_and_damped_rates() {
    let settings = PedalSettings::default();
    for travel in [0.40, 0.50, 0.60] {
        let mut engine = released();
        let w = f64::from(settings.rest(travel));
        let r = rate(&events_and_block(&mut engine, &[Event::Sustain(travel)]));
        let expected = DECAY + w * DECAY;
        eprintln!("travel {travel}: rate {r:.4}, blend {expected:.4}");
        assert!((r / expected - 1.0).abs() < 0.05);
        assert!(w > 0.0 && w < 1.0);
    }
    // below and above the zone
    assert_eq!(settings.rest(0.2), 1.0);
    assert_eq!(settings.rest(0.9), 0.0);
    // a zone given in reverse counts from its lower end
    let reversed = PedalSettings {
        half_start: 0.65,
        half_end: 0.35,
        ..settings
    };
    assert_eq!(reversed.rest(0.5), settings.rest(0.5));
}

#[test]
fn a_pedal_jump_settles_within_one_block() {
    let mut engine = released();
    events_and_block(&mut engine, &[Event::Sustain(0.5)]);
    let r = rate(&events_and_block(&mut engine, &[Event::Sustain(1.0)]));
    assert!((r / DECAY - 1.0).abs() < 1e-4, "{r}");
    let r = rate(&events_and_block(&mut engine, &[Event::Sustain(0.0)]));
    assert!((r / (2.0 * DECAY) - 1.0).abs() < 1e-4, "{r}");
}

#[test]
fn keys_without_dampers_ignore_the_sustain_pedal() {
    let mut engine = partial(C4);
    let mut model = (*engine.core.measured().model).clone();
    model.keys[39].has_damper = false;
    engine.core.measured_mut().model = Arc::new(model);
    engine.event(STRIKE);
    block(&mut engine);
    engine.event(Event::NoteOff { key: 60 });
    for travel in [0.0, 0.5] {
        let r = rate(&events_and_block(&mut engine, &[Event::Sustain(travel)]));
        assert!((r / DECAY - 1.0).abs() < 1e-4, "{r}");
    }
}

#[test]
fn sostenuto_holds_the_keys_that_were_down() {
    let mut engine = partial(C4);
    engine.event(STRIKE);
    block(&mut engine);
    events_and_block(&mut engine, &[Event::Sostenuto(true)]);
    // key up: still free while the sostenuto is down
    let r = rate(&events_and_block(
        &mut engine,
        &[Event::NoteOff { key: 60 }],
    ));
    assert!((r / DECAY - 1.0).abs() < 1e-4, "{r}");
    assert!(engine.key_states().nth(39).unwrap().undamped);
    // pedal up: damped
    let r = rate(&events_and_block(&mut engine, &[Event::Sostenuto(false)]));
    assert!((r / (2.0 * DECAY) - 1.0).abs() < 1e-4, "{r}");
    assert!(!engine.pedals().sostenuto);
}

#[test]
fn sostenuto_does_not_catch_later_keys_or_pedalled_ones() {
    // a key pressed after the sostenuto went down damps at its key-up
    let mut engine = partial(C4);
    events_and_block(&mut engine, &[Event::Sostenuto(true)]);
    events_and_block(&mut engine, &[STRIKE]);
    let r = rate(&events_and_block(
        &mut engine,
        &[Event::NoteOff { key: 60 }],
    ));
    assert!((r / (2.0 * DECAY) - 1.0).abs() < 1e-4, "{r}");

    // D3: a key held up only by the sustain pedal is not caught
    let mut engine = released();
    events_and_block(&mut engine, &[Event::Sustain(1.0)]);
    events_and_block(&mut engine, &[Event::Sostenuto(true)]);
    let r = rate(&events_and_block(&mut engine, &[Event::Sustain(0.0)]));
    assert!((r / (2.0 * DECAY) - 1.0).abs() < 1e-4, "{r}");

    // a repeated sostenuto-down does not catch keys pressed meanwhile
    let mut engine = partial(C4);
    events_and_block(&mut engine, &[Event::Sostenuto(true), STRIKE]);
    let r = rate(&events_and_block(
        &mut engine,
        &[Event::Sostenuto(true), Event::NoteOff { key: 60 }],
    ));
    assert!((r / (2.0 * DECAY) - 1.0).abs() < 1e-4, "{r}");
}

#[test]
fn caught_keys_stay_caught_across_choke_and_silence_clears_the_pedals() {
    let mut engine = partial(C4);
    engine.event(STRIKE);
    engine.event(Event::Sostenuto(true));
    engine.choke(60);
    engine.event(STRIKE);
    block(&mut engine);
    let r = rate(&events_and_block(
        &mut engine,
        &[Event::NoteOff { key: 60 }],
    ));
    assert!((r / DECAY - 1.0).abs() < 1e-4, "{r}");
    engine.event(Event::Sustain(0.7));
    engine.event(Event::Soft(0.3));
    engine.event(Event::AllNotesOff);
    assert_eq!(engine.pedals(), Pedals::default());
}

#[test]
fn pedal_values_are_clamped_and_nan_is_up() {
    let mut engine = partial(C4);
    engine.event(Event::Sustain(2.0));
    engine.event(Event::Soft(-1.0));
    assert_eq!((engine.pedals().sustain, engine.pedals().soft), (1.0, 0.0));
    engine.event(Event::Sustain(f32::NAN));
    engine.event(Event::Soft(f32::NAN));
    assert_eq!(engine.pedals(), Pedals::default());
}

/// A strike's output level (dB, both channels) over its first 4096 samples.
fn strike_level(engine: &mut PianoEngine, key: u8, velocity: f32) -> f64 {
    engine.event(Event::NoteOn { key, velocity });
    let mut power = 0.0;
    for _ in 0..8 {
        let [l, r] = block(engine);
        power += l
            .iter()
            .chain(&r)
            .map(|&x| f64::from(x).powi(2))
            .sum::<f64>();
    }
    10.0 * power.log10()
}

#[test]
fn soft_strike_is_the_softer_strike_of_the_level_table() {
    let tilt = [-0.05, 0.1, 0.2, 0.3];
    for vel in [127.0f32, 70.0, 30.0] {
        let velocity = vel / 127.0;
        let mut soft = tilted(tilt);
        soft.event(Event::Soft(1.0));
        let v = soft.soft_velocity(39, f64::from(vel));
        // the table inverts: the level at the softer velocity is 3 dB lower
        let drop = soft.core.measured().set.level_at(39, f64::from(vel))
            - soft.core.measured().set.level_at(39, v);
        assert!((drop - 3.0).abs() < 1e-9, "{vel}: {drop}");
        assert!(v < f64::from(vel));
        // the soft strike sounds exactly like a strike at that velocity: level and tilt
        let mut plain = tilted(tilt);
        plain.event(Event::NoteOn {
            key: 60,
            velocity: (v / 127.0) as f32,
        });
        soft.event(Event::NoteOn { key: 60, velocity });
        for _ in 0..3 {
            let (a, b) = (block(&mut soft), block(&mut plain));
            for (x, y) in a.iter().flatten().zip(b.iter().flatten()) {
                // the plain strike's velocity went through `f32`
                assert!((x - y).abs() <= 1e-5 * (1.0 + x.abs()), "{x} vs {y}");
            }
        }
        // and the rendered level is 3 dB lower than without the pedal
        let mut up = tilted(tilt);
        let mut down = tilted(tilt);
        down.event(Event::Soft(1.0));
        let d = strike_level(&mut up, 60, velocity) - strike_level(&mut down, 60, velocity);
        eprintln!("velocity {vel}: soft velocity {v:.2}, rendered drop {d:.3} dB");
        assert!((d - 3.0).abs() < 0.5);
    }
}

#[test]
fn soft_depth_and_amount_scale_the_drop() {
    let mut engine = tilted([0.0; 4]);
    assert_eq!(engine.soft_velocity(39, 90.0), 90.0);
    engine.event(Event::Soft(0.5));
    engine.set_pedal_settings(PedalSettings {
        soft_depth_db: 6.0,
        ..PedalSettings::default()
    });
    let v = engine.soft_velocity(39, 90.0);
    let drop =
        engine.core.measured().set.level_at(39, 90.0) - engine.core.measured().set.level_at(39, v);
    assert!((drop - 3.0).abs() < 1e-9, "{drop}");
    // deeper than the table reaches: velocity 0
    engine.set_pedal_settings(PedalSettings {
        soft_depth_db: 200.0,
        ..PedalSettings::default()
    });
    assert_eq!(engine.soft_velocity(39, 90.0), 0.0);
    // a key without modes strikes unchanged
    assert_eq!(engine.soft_velocity(0, 90.0), 90.0);
}

#[test]
fn the_soft_pedal_leaves_ringing_notes_alone() {
    let mut a = partial(C4);
    let mut b = partial(C4);
    for e in [&mut a, &mut b] {
        e.event(STRIKE);
        block(e);
    }
    a.event(Event::Soft(1.0));
    for _ in 0..3 {
        assert_eq!(block(&mut a), block(&mut b));
    }
}

#[test]
fn no_allocation_while_all_pedals_move() {
    let mut engine = tilted([0.1; 4]);
    for i in 0..40 {
        let x = (i % 7) as f32 / 6.0;
        events_and_block(
            &mut engine,
            &[
                Event::Sustain(x),
                Event::Sostenuto(i % 3 == 0),
                Event::Soft(1.0 - x),
                if i % 2 == 0 {
                    Event::NoteOn {
                        key: 60,
                        velocity: 0.3 + 0.1 * x,
                    }
                } else {
                    Event::NoteOff { key: 60 }
                },
            ],
        );
    }
}

/// On the shipped model, the level table's interpolation stays within 0.1 dB of the exact
/// strike level between its points, and a rebuild with it stays fast.
#[test]
fn level_table_follows_the_exact_level_on_the_model() {
    let model = PianoModel::new(
        &PianoModelV8::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../models/piano/salamander-c5/2026-12-18"),
        )
        .unwrap(),
    )
    .unwrap();
    let t = Instant::now();
    let set = CoeffSet::build(&model, RATE, &Settings::default(), None, None);
    let build = t.elapsed();
    let t = Instant::now();
    let (vs, _) = set.levels(&model);
    eprintln!(
        "build with the level table: {build:?}, the table alone {:?} ({} velocity knots)",
        t.elapsed(),
        vs.len()
    );
    // Sweep all 88 keys across a dense fractional velocity grid (including A7's steep fast-mode
    // knee around velocity 28.6–29.0) and verify both finiteness and < 0.1 dB interpolation error.
    let mut worst: f64 = 0.0;
    let mut worst_at = (0usize, 0.0f64);
    let vels: Vec<f64> = (1..=496)
        .map(|i| f64::from(i) * 0.25)
        .chain([28.640625, 28.8])
        .collect();
    for k in 0..KEYS {
        for &vel in &vels {
            let exact = set.exact_level_db(&model, k, vel);
            let interp = set.level_at(k, vel);
            assert!(
                exact.is_finite() && interp.is_finite(),
                "non-finite level at key {} vel {vel}: exact={exact}, interp={interp}",
                k + 21
            );
            let e = (exact - interp).abs();
            if e > worst {
                worst = e;
                worst_at = (k + 21, vel);
            }
        }
    }
    eprintln!(
        "worst interpolation error: {worst:.3} dB at MIDI {} vel {}",
        worst_at.0, worst_at.1
    );
    assert!(
        worst < 0.1,
        "worst interpolation error {worst:.3} dB at MIDI {} vel {}",
        worst_at.0,
        worst_at.1
    );

    // Independent non-circular check: compare the table's relative velocity drops against live
    // rendered 0.1 s modal energy on shipped keys (no shared coherent-kernel math).
    let mut modes_only = model.clone();
    modes_only.attack = None;
    modes_only.noises = None;
    let mut engine = PianoEngine::from_model(modes_only);
    engine.prepare(RATE, 512);
    let render_01s_db = |e: &mut PianoEngine, key: u8, vel: f64| {
        e.reset();
        e.event(Event::NoteOn {
            key,
            velocity: (vel / 127.0) as f32,
        });
        let mut power = 0.0;
        // Exact 0.1 s at RATE = 44_100 Hz (4,410 samples).
        let (mut l, mut r) = ([0.0f32; 441], [0.0f32; 441]);
        for _ in 0..10 {
            e.render(&mut l, &mut r);
            power += l
                .iter()
                .chain(&r)
                .map(|&x| f64::from(x).powi(2))
                .sum::<f64>();
        }
        10.0 * power.log10()
    };
    for midi in [60u8, 84, 96, 105, 108] {
        let k = usize::from(midi - 21);
        let rendered_drop =
            render_01s_db(&mut engine, midi, 110.0) - render_01s_db(&mut engine, midi, 30.0);
        let table_drop = set.level_at(k, 110.0) - set.level_at(k, 30.0);
        assert!(
            (rendered_drop - table_drop).abs() < 0.3,
            "MIDI {midi}: rendered 110->30 drop {rendered_drop:.2} dB vs table {table_drop:.2} dB"
        );
    }
}
