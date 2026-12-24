// Spec-driven tests for T-056 (sympathetic resonance), written from the specification by
// Claude Sonnet independently of Codex's implementation.
#![allow(clippy::float_cmp, clippy::too_many_lines)]

use super::*;
use crate::dsp::NoteField;
use crate::dsp::model::{KeyModel, Mode, PianoModel};
use assert_no_alloc::assert_no_alloc;

// ───────────────────────────── ADAPTERS ─────────────────────────────

fn engine_for(model: PianoModel) -> PianoEngine {
    let mut engine = PianoEngine::from_model(model);
    engine.prepare(RATE, 512);
    engine
}

fn send(engine: &mut PianoEngine, event: Event) {
    engine.event(event);
}

fn sounding(engine: &PianoEngine, midi: u8) -> bool {
    engine
        .key_states()
        .nth(usize::from(midi - FIRST_MIDI))
        .unwrap()
        .sounding
}

fn choke(engine: &mut PianoEngine, midi: u8) {
    engine.choke(midi);
}

fn install(engine: &mut PianoEngine, settings: Settings) {
    let (audio, mut incoming, _retired) = AudioExchange::new();
    engine.core.measured_mut().exchange = Some(audio);
    incoming.push(set(engine, settings)).unwrap();
    engine.begin_block();
    engine.core.measured_mut().exchange = None;
}

fn settings_with(sustain: f32, a4_hz: f32) -> Settings {
    Settings {
        sustain,
        a4_hz,
        ..Settings::default()
    }
}

// ───────────────────────────── helpers ─────────────────────────────

const A: u8 = 60; // MIDI, key index 39
const B: u8 = 61; // MIDI, key index 40
const KA: usize = 39;
const KB: usize = 40;
const TINY: f32 = 1.0e-3; // "silent" strike velocity
const SYMP_FREQ: f64 = 440.0;
const SAMPLES_PER_BLOCK: usize = 1024; // L then R, 512 each

fn strike(key: u8, velocity: f32) -> Event {
    Event::NoteOn { key, velocity }
}
fn off(key: u8) -> Event {
    Event::NoteOff { key }
}

fn mode_with(freq: f64, bridge_decay: f64) -> Mode {
    Mode {
        freq,
        decay: 8.0,
        damped: 16.0,
        bridge_decay,
        gain: [1.0, 0.0, 0.0, -1.0],
    }
}

fn key_with(freq: f64, bridge_decay: f64, partial: &[u16], has_damper: bool) -> KeyModel {
    KeyModel {
        has_damper,
        modes: vec![mode_with(freq, bridge_decay)],
        excite_db: vec![0.0],
        tilt_db_per_velocity: vec![0.0],
        contact_s: vec![0.0],
        component: vec![],
        polarisation: vec![],
        partial: partial.to_vec(),
        breath_excite_db: Vec::new(),
    }
}

fn model_with(specified: Vec<(usize, KeyModel)>) -> PianoModel {
    let mut keys: Vec<KeyModel> = (0..KEYS).map(|_| KeyModel::default()).collect();
    for (index, key) in specified {
        keys[index] = key;
    }
    PianoModel {
        keys,
        log10_b: None,
        layers: vec![127.0],
        below_first_db_per_velocity: 0.5,
        attack: None,
        noises: None,
    }
}

/// Two keys (C4 = 39, C4# = 40) sharing one partial frequency.
fn pair(freq: f64, bridge: f64, partial: &[u16], damper_b: bool) -> PianoEngine {
    engine_for(model_with(vec![
        (KA, key_with(freq, bridge, partial, true)),
        (KB, key_with(freq, bridge, partial, damper_b)),
    ]))
}

fn standard_pair() -> PianoEngine {
    pair(SYMP_FREQ, 4.0, &[1], true)
}

fn rendered(engine: &mut PianoEngine, blocks: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(blocks * SAMPLES_PER_BLOCK);
    for _ in 0..blocks {
        let b = block(engine);
        out.extend_from_slice(&b[0]);
        out.extend_from_slice(&b[1]);
    }
    out
}

fn energy_of(x: &[f32]) -> f64 {
    x.iter().map(|v| f64::from(*v).powi(2)).sum()
}
fn peak_of(x: &[f32]) -> f32 {
    x.iter().fold(0.0_f32, |m, v| m.max(v.abs()))
}
fn max_diff(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .fold(0.0_f32, |m, (x, y)| m.max((x - y).abs()))
}
fn all_finite(x: &[f32]) -> bool {
    x.iter().all(|v| v.is_finite())
}
fn span(x: &[f32], from_block: usize, to_block: usize) -> &[f32] {
    &x[from_block * SAMPLES_PER_BLOCK..to_block * SAMPLES_PER_BLOCK]
}

fn play(mut engine: PianoEngine, amount: f32, events: &[Event], blocks: usize) -> Vec<f32> {
    engine.set_sympathetic_amount(amount);
    for event in events {
        send(&mut engine, *event);
    }
    rendered(&mut engine, blocks)
}

fn render_until_inactive(engine: &mut PianoEngine, max_blocks: usize) -> usize {
    let mut n = 0;
    while engine.is_active() && n < max_blocks {
        let b = rendered(engine, 1);
        assert!(all_finite(&b));
        n += 1;
    }
    n
}

// ───────────────────────────── API surface ─────────────────────────────

#[test]
fn constants_match_spec() {
    assert_eq!(PianoEngine::SYMPATHETIC_MIN, 0.0_f32);
    assert_eq!(PianoEngine::SYMPATHETIC_MAX, 2.0_f32);
    assert_eq!(PianoEngine::SYMPATHETIC_DEFAULT, 1.0_f32);
}

#[test]
fn default_amount_is_one() {
    let engine = standard_pair();
    assert_eq!(engine.sympathetic_amount(), 1.0);
}

#[test]
fn amount_is_clamped_and_nan_counts_as_zero() {
    let mut engine = standard_pair();
    let cases = [
        (f32::NAN, 0.0),
        (-1.0, 0.0),
        (-0.0, 0.0),
        (0.0, 0.0),
        (0.5, 0.5),
        (1.0, 1.0),
        (1.5, 1.5),
        (2.0, 2.0),
        (100.0, 2.0),
        (f32::INFINITY, 2.0),
        (f32::NEG_INFINITY, 0.0),
        (f32::MIN_POSITIVE, f32::MIN_POSITIVE),
        (f32::MAX, 2.0),
        (f32::MIN, 0.0),
    ];
    for (input, expected) in cases {
        engine.set_sympathetic_amount(input);
        let got = engine.sympathetic_amount();
        assert_eq!(got, expected, "input {input:?} gave {got:?}");
        assert!(got.is_finite());
    }
}

#[test]
fn amount_survives_reset_and_all_notes_off() {
    let mut engine = standard_pair();
    engine.set_sympathetic_amount(1.5);
    send(&mut engine, Event::Sustain(1.0));
    send(&mut engine, strike(A, 1.0));
    let _ = rendered(&mut engine, 5);
    send(&mut engine, Event::AllNotesOff);
    assert_eq!(engine.sympathetic_amount(), 1.5);
    engine.reset();
    assert_eq!(engine.sympathetic_amount(), 1.5);
    engine.set_sympathetic_amount(0.0);
    engine.reset();
    assert_eq!(engine.sympathetic_amount(), 0.0);
}

#[test]
fn setting_amount_and_rendering_does_not_allocate() {
    let mut engine = standard_pair();
    send(&mut engine, Event::Sustain(1.0));
    send(&mut engine, strike(A, 1.0));
    assert_no_alloc(|| {
        engine.set_sympathetic_amount(1.5);
        engine.set_sympathetic_amount(f32::NAN);
        engine.set_sympathetic_amount(2.0);
        let _ = engine.sympathetic_amount();
    });
    let out = rendered(&mut engine, 20);
    assert!(all_finite(&out));
    assert!(peak_of(&out) > 0.0);
}

// ───────────────────────────── coupling on / off ─────────────────────────────

#[test]
fn nan_amount_equals_zero_and_infinity_equals_two() {
    let events = [Event::Sustain(1.0), strike(A, 1.0)];
    let zero = play(standard_pair(), 0.0, &events, 25);
    let nan = play(standard_pair(), f32::NAN, &events, 25);
    let neg = play(standard_pair(), f32::NEG_INFINITY, &events, 25);
    let two = play(standard_pair(), 2.0, &events, 25);
    let inf = play(standard_pair(), f32::INFINITY, &events, 25);
    let big = play(standard_pair(), 100.0, &events, 25);
    let scale = peak_of(&zero);
    assert!(scale > 0.0);
    assert!(max_diff(&zero, &nan) <= 1e-6 * scale);
    assert!(max_diff(&zero, &neg) <= 1e-6 * scale);
    assert!(max_diff(&two, &inf) <= 1e-6 * scale);
    assert!(max_diff(&two, &big) <= 1e-6 * scale);
    assert!(
        max_diff(&zero, &two) > 1e-4 * scale,
        "amount 2 must differ from amount 0"
    );
}

#[test]
fn single_key_with_coupled_modes_is_unaffected() {
    let single = || engine_for(model_with(vec![(KA, key_with(SYMP_FREQ, 4.0, &[1], true))]));
    let events = [Event::Sustain(1.0), strike(A, 1.0)];
    let off_ = play(single(), 0.0, &events, 30);
    let on = play(single(), 1.0, &events, 30);
    let on2 = play(single(), 2.0, &events, 30);
    let scale = peak_of(&off_);
    assert!(scale > 0.0);
    assert!(max_diff(&off_, &on) <= 1e-6 * scale);
    assert!(max_diff(&off_, &on2) <= 1e-6 * scale);
}

#[test]
fn single_undamped_key_is_unaffected_when_all_others_are_damped() {
    let events = [strike(A, 1.0)];
    let off_ = play(standard_pair(), 0.0, &events, 30);
    let on = play(standard_pair(), 1.0, &events, 30);
    let scale = peak_of(&off_);
    assert!(scale > 0.0);
    assert!(max_diff(&off_, &on) <= 1e-6 * scale);
}

#[test]
fn two_undamped_keys_couple_and_amount_scales_the_effect() {
    let events = [Event::Sustain(1.0), strike(A, 1.0)];
    let base = play(standard_pair(), 0.0, &events, 30);
    let scale = peak_of(&base);
    let half = play(standard_pair(), 0.5, &events, 30);
    let one = play(standard_pair(), 1.0, &events, 30);
    let two = play(standard_pair(), 2.0, &events, 30);
    let d_half = max_diff(&base, &half);
    let d_one = max_diff(&base, &one);
    let d_two = max_diff(&base, &two);
    assert!(d_half > 1e-4 * scale, "coupling must change the output");
    assert!(
        d_half < d_one && d_one < d_two,
        "{d_half} < {d_one} < {d_two}"
    );
    assert!(all_finite(&two));
}

#[test]
fn amount_change_applies_from_the_next_chunk() {
    let events = [Event::Sustain(1.0), strike(A, 1.0)];
    let mut x = standard_pair();
    let mut y = standard_pair();
    for e in [&mut x, &mut y] {
        e.set_sympathetic_amount(1.0);
        for event in events {
            send(e, event);
        }
    }
    let first_x = rendered(&mut x, 5);
    let first_y = rendered(&mut y, 5);
    let scale = peak_of(&first_x);
    assert!(max_diff(&first_x, &first_y) <= 1e-6 * scale);
    x.set_sympathetic_amount(0.0);
    let late_x = rendered(&mut x, 25);
    let late_y = rendered(&mut y, 25);
    assert!(max_diff(&late_x, &late_y) > 1e-4 * scale);
}

#[test]
fn deterministic_for_identical_event_streams() {
    let events = [Event::Sustain(1.0), strike(A, 0.8), strike(B, 0.3)];
    let a = play(standard_pair(), 1.3, &events, 40);
    let b = play(standard_pair(), 1.3, &events, 40);
    assert_eq!(a, b);
}

// ───────────────────────────── D2 cutoff boundaries ─────────────────────────────

fn coupling_effect(freq: f64, bridge: f64, partial: &[u16]) -> (f32, f32) {
    let events = [Event::Sustain(1.0), strike(A, 1.0)];
    let off_ = play(pair(freq, bridge, partial, true), 0.0, &events, 30);
    let on = play(pair(freq, bridge, partial, true), 1.0, &events, 30);
    (max_diff(&off_, &on), peak_of(&off_))
}

#[test]
fn cutoff_boundaries_decide_whether_modes_are_coupled() {
    let cases: [(&str, f64, f64, &[u16], bool); 9] = [
        ("partial 1", SYMP_FREQ, 4.0, &[1], true),
        ("partial list empty counts as 1", SYMP_FREQ, 4.0, &[], true),
        (
            "partial 16 is the last coupled",
            SYMP_FREQ,
            4.0,
            &[16],
            true,
        ),
        ("partial 17 is not coupled", SYMP_FREQ, 4.0, &[17], false),
        ("partial 200 is not coupled", SYMP_FREQ, 4.0, &[200], false),
        ("freq 3999 is coupled", 3_999.0, 4.0, &[1], true),
        ("freq 4000 is not coupled", 4_000.0, 4.0, &[1], false),
        ("freq 9000 is not coupled", 9_000.0, 4.0, &[1], false),
        ("bridge_decay 0 is not coupled", SYMP_FREQ, 0.0, &[1], false),
    ];
    for (name, freq, bridge, partial, coupled) in cases {
        let (diff, scale) = coupling_effect(freq, bridge, partial);
        assert!(scale > 0.0, "{name}: silent");
        if coupled {
            assert!(
                diff > 1e-4 * scale,
                "{name}: expected coupling, diff {diff}"
            );
        } else {
            assert!(
                diff <= 1e-6 * scale,
                "{name}: expected no coupling, diff {diff}"
            );
        }
    }
}

#[test]
fn coupling_needs_coupled_modes_on_at_least_two_keys() {
    let make = || {
        engine_for(model_with(vec![
            (KA, key_with(SYMP_FREQ, 4.0, &[1], true)),
            (KB, key_with(SYMP_FREQ, 4.0, &[17], true)),
        ]))
    };
    let events = [Event::Sustain(1.0), strike(A, 1.0), strike(B, 1.0)];
    let off_ = play(make(), 0.0, &events, 30);
    let on = play(make(), 1.0, &events, 30);
    assert!(max_diff(&off_, &on) <= 1e-6 * peak_of(&off_));
}

// ───────────────────────────── silent-key holding ─────────────────────────────

fn silent_hold(amount: f32) -> (f64, f64, bool, PianoEngine) {
    let mut e = standard_pair();
    e.set_sympathetic_amount(amount);
    // Hold B silently (no initial strike, mimicking a silently depressed key) so A's bridge
    // excitation is measured without phase-cancelling an identical-gain t=0 strike on B.
    e.core.measured_mut().keys[KB].held = true;
    send(&mut e, strike(A, 1.0));
    let early = rendered(&mut e, 8);
    send(&mut e, off(A));
    let _release = rendered(&mut e, 36);
    let mut late = Vec::new();
    let mut active = true;
    for _ in 0..20 {
        late.extend(rendered(&mut e, 1));
        active &= e.is_active();
    }
    (energy_of(&early), energy_of(&late), active, e)
}

#[test]
fn silently_held_key_rings_on_after_the_exciter_is_released() {
    let (early0, late0, _, _) = silent_hold(0.0);
    let (early1, late1, active1, mut e) = silent_hold(1.0);
    assert!(early0 > 0.0 && early1 > 0.0);
    assert!(
        late1 > 3.0 * late0,
        "late with coupling {late1}, without {late0}"
    );
    assert!(
        late1 > 1e-6 * early1,
        "B must ring audibly: late {late1}, early {early1}"
    );
    assert!(active1, "is_active must stay true while B rings");
    send(&mut e, off(B));
    let used = render_until_inactive(&mut e, 30_000);
    assert!(
        used < 30_000,
        "engine never went inactive after releasing B"
    );
    assert!(!e.is_active());
}

#[test]
fn undamped_treble_key_resonates_with_pedal_up() {
    let run = |amount: f32| {
        let mut e = pair(SYMP_FREQ, 4.0, &[1], false);
        e.set_sympathetic_amount(amount);
        send(&mut e, strike(A, 1.0));
        let _ = rendered(&mut e, 8);
        send(&mut e, off(A));
        let _ = rendered(&mut e, 60);
        let late = rendered(&mut e, 20);
        (energy_of(&late), e.is_active())
    };
    let (late0, _) = run(0.0);
    let (late1, active1) = run(1.0);
    assert!(late1 > 3.0 * late0, "{late1} vs {late0}");
    assert!(active1);
}

#[test]
fn sostenuto_caught_key_resonates() {
    let run = |amount: f32, sostenuto: bool| {
        let mut e = standard_pair();
        e.set_sympathetic_amount(amount);
        e.core.measured_mut().keys[KB].held = true;
        if sostenuto {
            send(&mut e, Event::Sostenuto(true));
        }
        send(&mut e, off(B));
        let _ = rendered(&mut e, 3);
        send(&mut e, strike(A, 1.0));
        let _ = rendered(&mut e, 8);
        send(&mut e, off(A));
        let _ = rendered(&mut e, 60);
        let late = rendered(&mut e, 20);
        energy_of(&late)
    };
    let caught1 = run(1.0, true);
    let caught0 = run(0.0, true);
    let plain1 = run(1.0, false);
    assert!(caught1 > 3.0 * caught0, "{caught1} vs {caught0}");
    assert!(
        caught1 > 3.0 * plain1,
        "sostenuto must be what keeps B resonant: {caught1} vs {plain1}"
    );
}

// ───────────────────────────── continuity ─────────────────────────────

#[test]
fn striking_a_sympathetically_ringing_key_adds_instead_of_wiping() {
    let run = |amount: f32, retrigger: bool| {
        let mut e = standard_pair();
        e.set_sympathetic_amount(amount);
        send(&mut e, Event::Sustain(1.0));
        send(&mut e, strike(A, 1.0));
        let _ = rendered(&mut e, 25);
        if retrigger {
            send(&mut e, strike(B, TINY));
        }
        rendered(&mut e, 5)
    };
    let plain = run(1.0, false);
    let retriggered = run(1.0, true);
    let no_coupling = run(0.0, false);
    let d_symp = max_diff(&plain, &no_coupling);
    let d_retrigger = max_diff(&plain, &retriggered);
    assert!(
        d_symp > 1e-4,
        "setup: B must ring sympathetically (d_symp {d_symp})"
    );
    assert!(
        d_retrigger < 0.1 * d_symp,
        "re-strike changed output by {d_retrigger}, sympathetic part is {d_symp} (state wiped?)"
    );
}

// ───────────────────────────── pedals ─────────────────────────────

fn pedal_energy(travel: f32) -> f64 {
    let mut e = standard_pair();
    send(&mut e, Event::Sustain(travel));
    send(&mut e, strike(A, 1.0));
    send(&mut e, strike(B, 1.0));
    let _ = rendered(&mut e, 5);
    send(&mut e, off(A));
    send(&mut e, off(B));
    let _ = rendered(&mut e, 5);
    energy_of(&rendered(&mut e, 40))
}

#[test]
fn pedal_raises_sustained_energy_and_half_pedal_lies_between() {
    let up = pedal_energy(0.0);
    let half = pedal_energy(0.5);
    let down = pedal_energy(1.0);
    assert!(up < half && half < down, "{up} < {half} < {down}");
}

#[test]
fn releasing_the_pedal_damps_sympathetically_ringing_keys() {
    let run = |release: bool| {
        let mut e = standard_pair();
        send(&mut e, Event::Sustain(1.0));
        send(&mut e, strike(A, 1.0));
        let _ = rendered(&mut e, 5);
        send(&mut e, off(A));
        let _ = rendered(&mut e, 10);
        if release {
            send(&mut e, Event::Sustain(0.0));
        }
        let tail = rendered(&mut e, 40);
        (energy_of(&tail), e)
    };
    let (held, _) = run(false);
    let (released, mut e) = run(true);
    assert!(released < 0.6 * held, "{released} vs {held}");
    let used = render_until_inactive(&mut e, 30_000);
    assert!(used < 30_000);
    assert!(!e.is_active());
}

// ───────────────────────────── GUI / activity contract ─────────────────────────────

#[test]
fn sympathetically_excited_key_is_not_sounding_but_engine_is_active() {
    let mut e = standard_pair();
    send(&mut e, Event::Sustain(1.0));
    send(&mut e, strike(A, 1.0));
    let out = rendered(&mut e, 10);
    assert!(peak_of(&out) > 0.0);
    assert!(sounding(&e, A));
    assert!(
        !sounding(&e, B),
        "un-struck key excited only sympathetically must not be 'sounding'"
    );
    assert!(e.is_active());
}

#[test]
fn engine_stays_active_while_only_sympathetic_energy_remains() {
    let mut e = standard_pair();
    send(&mut e, Event::Sustain(1.0));
    send(&mut e, strike(A, 1.0));
    let _ = rendered(&mut e, 40);
    choke(&mut e, A);
    let out = rendered(&mut e, 2);
    assert!(all_finite(&out));
    assert!(!sounding(&e, B));
    assert!(
        e.is_active(),
        "B still carries energy above ACTIVITY_THRESHOLD"
    );
}

// ───────────────────────────── reset / AllNotesOff / choke ─────────────────────────────

#[test]
fn reset_clears_sympathetic_state() {
    let events = [Event::Sustain(1.0), strike(A, 1.0)];
    let mut used = standard_pair();
    used.set_sympathetic_amount(1.5);
    for event in events {
        send(&mut used, event);
    }
    let _ = rendered(&mut used, 30);
    used.reset();
    assert_eq!(used.sympathetic_amount(), 1.5);
    assert!(!used.is_active());
    let silent = rendered(&mut used, 3);
    assert_eq!(peak_of(&silent), 0.0);
    for event in events {
        send(&mut used, event);
    }
    let again = rendered(&mut used, 20);
    let fresh = play(standard_pair(), 1.5, &events, 20);
    assert!(max_diff(&again, &fresh) <= 1e-6 * peak_of(&fresh));
}

#[test]
fn all_notes_off_clears_sympathetic_state_and_keeps_amount() {
    let events = [Event::Sustain(1.0), strike(A, 1.0)];
    let mut used = standard_pair();
    used.set_sympathetic_amount(0.75);
    for event in events {
        send(&mut used, event);
    }
    let _ = rendered(&mut used, 30);
    send(&mut used, Event::AllNotesOff);
    assert_eq!(used.sympathetic_amount(), 0.75);
    send(&mut used, Event::Sustain(0.0));
    let n = render_until_inactive(&mut used, 30_000);
    assert!(n < 30_000);
    for event in events {
        send(&mut used, event);
    }
    let again = rendered(&mut used, 20);
    let fresh = play(standard_pair(), 0.75, &events, 20);
    assert!(max_diff(&again, &fresh) <= 1e-3 * peak_of(&fresh));
}

#[test]
fn choke_silences_sympathetic_state_too() {
    let mut e = standard_pair();
    send(&mut e, Event::Sustain(1.0));
    send(&mut e, strike(A, 1.0));
    let before = rendered(&mut e, 10);
    choke(&mut e, A);
    choke(&mut e, B);
    let _fade = rendered(&mut e, 5);
    let after = rendered(&mut e, 20);
    assert!(
        energy_of(&after) <= 1e-9 * energy_of(&before),
        "choked keys must be silent"
    );
    assert!(!e.is_active());
}

// ───────────────────────────── swap / stability ─────────────────────────────

#[test]
fn swapping_coefficients_mid_ring_keeps_state_finite() {
    let mut e = standard_pair();
    send(&mut e, Event::Sustain(1.0));
    send(&mut e, strike(A, 1.0));
    send(&mut e, strike(B, 0.5));
    let mut all = rendered(&mut e, 10);
    for settings in [
        settings_with(0.25, 440.0),
        settings_with(4.0, 440.0),
        settings_with(1.0, 415.0),
        settings_with(1.0, 466.0),
        settings_with(1.0, 440.0),
    ] {
        install(&mut e, settings);
        all.extend(rendered(&mut e, 6));
    }
    assert!(all_finite(&all));
    assert!(
        peak_of(span(&all, 10, 40)) > 0.0,
        "state must survive the swaps"
    );
}

fn crowd(bridge: f64) -> PianoEngine {
    engine_for(model_with(
        (30..51)
            .map(|k| (k, key_with(SYMP_FREQ, bridge, &[1], true)))
            .collect(),
    ))
}

fn crowd_run(amount: f32, settings: Option<Settings>, blocks: usize) -> Vec<f32> {
    let mut e = crowd(4.0);
    if let Some(s) = settings {
        install(&mut e, s);
    }
    e.set_sympathetic_amount(amount);
    send(&mut e, Event::Sustain(1.0));
    for midi in 51..72_u8 {
        send(&mut e, strike(midi, 1.0));
    }
    rendered(&mut e, blocks)
}

#[test]
fn many_keys_on_one_frequency_are_passive() {
    for settings in [
        None,
        Some(settings_with(0.25, 440.0)),
        Some(settings_with(4.0, 440.0)),
    ] {
        let coupled = crowd_run(2.0, settings, 120);
        let free = crowd_run(0.0, settings, 120);
        assert!(all_finite(&coupled));
        let scale = peak_of(&free);
        assert!(scale > 0.0);
        assert!(peak_of(&coupled) <= peak_of(&free) * 1.0001);
        assert!(energy_of(&coupled) <= energy_of(&free) * 1.0001);
        let windows: Vec<f64> = (0..6)
            .map(|w| energy_of(span(&coupled, w * 20, (w + 1) * 20)))
            .collect();
        for pair in windows.windows(2) {
            assert!(pair[1] <= pair[0] * 1.001, "energy grew: {windows:?}");
        }
        assert!(windows[5] < windows[0]);
    }
}

#[test]
fn spread_frequencies_stay_finite_and_bounded() {
    let model = model_with(
        (30..51)
            .map(|k| (k, key_with(SYMP_FREQ + 0.37 * k as f64, 6.0, &[1], true)))
            .collect(),
    );
    let mut e = engine_for(model);
    e.set_sympathetic_amount(2.0);
    send(&mut e, Event::Sustain(1.0));
    for midi in 51..72_u8 {
        send(&mut e, strike(midi, 1.0));
    }
    let out = rendered(&mut e, 200);
    assert!(all_finite(&out));
    let early = energy_of(span(&out, 0, 40));
    let late = energy_of(span(&out, 160, 200));
    assert!(late < early);
}

#[test]
fn random_event_stress_stays_finite() {
    let mut state = 0x1234_5678_u32;
    let mut next = move || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        state >> 8
    };
    let mut e = standard_pair();
    e.set_sympathetic_amount(2.0);
    for _ in 0..400 {
        let key = 60 + (next() % 2) as u8;
        let event = match next() % 9 {
            0 | 1 => Some(strike(key, (next() % 1000) as f32 / 1000.0)),
            2 => Some(off(key)),
            3 => Some(Event::Sustain((next() % 101) as f32 / 100.0)),
            4 => Some(Event::Sostenuto(next() % 2 == 0)),
            5 => Some(Event::Soft((next() % 101) as f32 / 100.0)),
            6 if next() % 16 == 0 => Some(Event::AllNotesOff),
            _ => None,
        };
        if let Some(event) = event {
            send(&mut e, event);
        }
        if next() % 40 == 0 {
            e.set_sympathetic_amount((next() % 300) as f32 / 100.0);
        }
        let out = rendered(&mut e, 1);
        assert!(all_finite(&out), "non-finite output");
    }
}

// ───────────────────────────── review regression tests ─────────────────────────────

/// Opus finding #2: a quiet strike must still build sympathetic resonance on a partner key
/// instead of `check_activity` repeatedly wiping the building state every 64 samples, and
/// different block sizes (7 vs 64 vs 513) must agree.
#[test]
fn quiet_strike_builds_sympathetic_resonance_independent_of_block_size() {
    let run = |chunk_len: usize| {
        let mut e = standard_pair();
        // Scale down excitation so that after 64 samples B's bound is below ACTIVITY_THRESHOLD
        // (~3.16e-6) while A itself is well above it (~1e-3).
        send(&mut e, Event::Sustain(1.0));
        send(&mut e, strike(A, 0.08)); // ~ -58 dB -> A ~ 1.2e-3, B builds ~ 2e-6 in 64 samples
        let total = 4_096;
        let (mut l, mut r) = (vec![0.0; total], vec![0.0; total]);
        let mut pos = 0;
        while pos < total {
            let end = (pos + chunk_len).min(total);
            e.render(&mut l[pos..end], &mut r[pos..end]);
            pos = end;
        }
        let b_idx = e.core.measured().set.symp_ranges[KB].start;
        let b_amp = e.core.measured().state.zr[b_idx].hypot(e.core.measured().state.zi[b_idx]);
        (l, r, b_amp)
    };
    let (l1, r1, b1) = run(1);
    let (l7, r7, b7) = run(7);
    let (l64, r64, b64) = run(64);
    let (l513, r513, b513) = run(513);
    assert!(b64 > 1e-5, "B's sympathetic resonance was wiped: {b64:.3e}");
    let scale = peak_of(&l64).max(peak_of(&r64));
    for (name, l, r, b) in [
        ("1", &l1, &r1, b1),
        ("7", &l7, &r7, b7),
        ("513", &l513, &r513, b513),
    ] {
        assert!(
            max_diff(&l64, l) <= 1e-5 * scale && max_diff(&r64, r) <= 1e-5 * scale,
            "block size {name} diverged from 64 (b={b:.3e} vs {b64:.3e})"
        );
    }
}

/// Opus finding #3: `prepare` must preserve a caller's configured `sympathetic_amount`,
/// just as it preserves `pedal_settings` and `gain_target`.
#[test]
fn prepare_preserves_sympathetic_amount() {
    let mut e = standard_pair();
    e.set_sympathetic_amount(0.35);
    e.prepare(48_000.0, 512);
    assert_eq!(e.sympathetic_amount(), 0.35);
}

/// Opus finding #4: when only a damped (uncoupled) key is ringing and all undamped keys are
/// silent, the bridge must not spuriously mark silent undamped keys `symp_active`.
#[test]
fn damped_only_ringing_does_not_wake_silent_undamped_keys() {
    let mut e = engine_for(model_with(vec![
        (KA, key_with(SYMP_FREQ, 4.0, &[1], true)),
        (KB, key_with(SYMP_FREQ, 4.0, &[1], false)),
        (KB + 1, key_with(SYMP_FREQ, 4.0, &[1], false)),
    ]));
    // Strike A, immediately release A (now damped, w = 1.0) before rendering any block:
    // B and B+1 are undamped (w = 0.0) and silent.
    send(&mut e, strike(A, 1.0));
    send(&mut e, off(A));
    // Render fewer than MAX_BLOCK samples (before check_activity runs) so any spurious
    // `symp_active = true` from running the bridge on silent undamped keys is exposed.
    let (mut l, mut r) = ([0.0; 32], [0.0; 32]);
    e.render(&mut l, &mut r);
    assert!(
        !e.core.measured().keys[KB].symp_active,
        "silent undamped key B was spuriously woken"
    );
    assert!(
        !e.core.measured().keys[KB + 1].symp_active,
        "silent undamped key B+1 was spuriously woken"
    );
}

/// Opus finding #6: bridge-on hammer contact with zeroed `alpha_base` matches the uncoupled
/// `process_attack` path closely.
#[test]
fn coupled_contact_with_zero_alpha_matches_uncoupled_attack() {
    let make = |amount: f32, zero_alpha: bool| {
        let mut model = model_with(vec![
            (KA, key_with(SYMP_FREQ, 4.0, &[1], true)),
            (KB, key_with(SYMP_FREQ, 4.0, &[1], true)),
        ]);
        model.keys[KA].contact_s = vec![0.004];
        model.keys[KB].contact_s = vec![0.004];
        let mut e = engine_for(model);
        e.set_sympathetic_amount(amount);
        if zero_alpha {
            std::sync::Arc::get_mut(&mut e.core.measured_mut().set)
                .unwrap()
                .alpha_base
                .fill(0.0);
        }
        send(&mut e, Event::Sustain(1.0));
        send(&mut e, strike(A, 1.0));
        rendered(&mut e, 4)
    };
    let uncoupled = make(0.0, false);
    let bridge_zero = make(1.0, true);
    let scale = peak_of(&uncoupled);
    assert!(scale > 0.0);
    assert!(
        max_diff(&uncoupled, &bridge_zero) <= 1e-5 * scale,
        "bridge contact with alpha=0 diverged from uncoupled attack"
    );
}

/// Opus finding #9: non-identity swaps (tuning, Sustain, NoteEdits) while ringing preserve
/// exact bank/prefix/rest layout dimensions.
#[test]
fn non_identity_swaps_preserve_exact_layout_dimensions() {
    let mut e = standard_pair();
    let before = (
        e.core.measured().set.bank.len(),
        e.core.measured().set.symp_total,
        e.core.measured().set.symp_ranges.clone(),
        e.core.measured().set.rest_spans.clone(),
    );
    send(&mut e, Event::Sustain(1.0));
    send(&mut e, strike(A, 1.0));
    let _ = rendered(&mut e, 4);
    let mut edits = NoteEdits::default();
    edits.set(A, NoteField::Tune, 50.0);
    edits.set(B, NoteField::Sustain, 2.0);
    let swapped = std::sync::Arc::new(CoeffSet::build(
        &e.core.measured().model,
        RATE,
        &settings_with(2.0, 446.0),
        None,
        Some(&edits),
    ));
    let (audio, mut incoming, _retired) = AudioExchange::new();
    e.core.measured_mut().exchange = Some(audio);
    incoming.push(swapped).unwrap();
    e.begin_block();
    assert_eq!(e.core.measured().set.bank.len(), before.0);
    assert_eq!(e.core.measured().set.symp_total, before.1);
    assert_eq!(e.core.measured().set.symp_ranges, before.2);
    assert_eq!(e.core.measured().set.rest_spans, before.3);
    let out = rendered(&mut e, 10);
    assert!(all_finite(&out) && peak_of(&out) > 0.0);
}
