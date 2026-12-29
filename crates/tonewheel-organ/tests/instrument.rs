//! The organ behind the interface of all instruments (H-005): parameters, MIDI, state.

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use instruments_dsp::{Event as KeyEvent, Processor, db_to_gain};
use instruments_instrument::{Engine, Instrument};
use instruments_params::Snapshot;
use instruments_tonewheel_organ::{
    Event, Manual, Setting, Tonewheel, TonewheelEngine, TonewheelOrgan, params, presets,
};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: AllocDisabler = AllocDisabler;

const RATE: f64 = 48_000.0;

fn start(instrument: &Tonewheel) -> TonewheelEngine {
    let mut engine = instrument.engine().unwrap();
    engine.activate(instrument, RATE, 512).unwrap();
    engine.initialize_params(instrument);
    engine.apply_params(instrument);
    let db = instrument.store().cells()[params::GAIN].value();
    engine.set_gain(db_to_gain(db));
    engine
}

fn set(instrument: &Tonewheel, index: usize, value: f32) {
    instrument.store().cells()[index].set_from_host(value);
}

fn note(engine: &mut TonewheelEngine, key: u8) {
    engine.event(KeyEvent::NoteOn { key, velocity: 0.7 });
}

fn run(engine: &mut TonewheelEngine, n: usize) -> Vec<f32> {
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    assert_no_alloc(|| engine.render_segment(&mut l, &mut r));
    l
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32).sqrt()
}

/// The parameters at their defaults leave the engine as it is.
#[test]
fn defaults_are_the_engines_own() {
    let instrument = Tonewheel::new().unwrap();
    let mut engine = start(&instrument);
    let mut organ = TonewheelOrgan::new(RATE, 1);
    organ.event(Event::Drive(0.27)); // the engine starts at 0.2727: 0 dB
    organ.reset();
    note(&mut engine, 60);
    organ.event(Event::KeyDown {
        manual: Manual::Upper,
        key: 24,
        speed: 0.7,
    });
    let wrapped = run(&mut engine, 9_600);
    let (mut l, mut r) = (vec![0.0; 9_600], vec![0.0; 9_600]);
    organ.render(&mut l, &mut r);
    assert!(rms(&l) > 1e-3);
    for (a, b) in wrapped.iter().zip(&l) {
        assert!((a - b).abs() < 1e-6, "{a} {b}");
    }
}

#[test]
fn every_setting_has_its_parameter() {
    let table = params::PARAMETERS.entries();
    for (i, setting) in Setting::ALL.iter().enumerate() {
        let desc = &table[params::FIRST_SETTING + i];
        assert_eq!((desc.min, desc.max), setting.range(), "{}", desc.name);
        assert_eq!(desc.default, setting.default_value(), "{}", desc.name);
        let key = format!("tonewheel_{}", setting.name().replace('-', "_"));
        assert_eq!(desc.key, key);
    }
}

/// Every parameter except the gain, which the front end sends, reaches the sound.
#[test]
fn every_parameter_changes_the_sound() {
    let play = |index: usize, moved: bool| {
        let instrument = Tonewheel::new().unwrap();
        // Vibrato and percussion on, so that nothing is hidden behind a switch. The percussion
        // takes the contacts of the highest drawbar, as in the original.
        let drawbar = (params::UPPER..params::PEDALS).contains(&index);
        set(
            &instrument,
            params::PERCUSSION,
            f32::from(u8::from(!drawbar)),
        );
        set(&instrument, params::PERCUSSION + 2, 0.0);
        set(&instrument, params::VIBRATO_UPPER, 1.0);
        set(&instrument, params::VIBRATO_LOWER, 1.0);
        for i in params::UPPER..params::PEDALS {
            set(&instrument, i, 4.0);
        }
        let cell = &instrument.store().cells()[index];
        let (desc, value) = (cell.desc(), cell.value());
        if moved {
            let down = value - desc.min > desc.max - value;
            cell.set_from_host(if down { desc.min } else { desc.max });
        }
        let mut engine = start(&instrument);
        // Running down, for the time of the motor.
        if index == params::FIRST_SETTING + Setting::MotorTime as usize {
            set(&instrument, params::MOTOR, 0.0);
            engine.param_changed(&instrument, params::MOTOR);
        }
        // From slow to fast, for the inertia of the rotors.
        engine.event(KeyEvent::Sustain(1.0));
        for key in [60, 43, 128 + 28, 192, 192 + 12] {
            note(&mut engine, key);
        }
        let mut out = run(&mut engine, 24_000);
        engine.event(KeyEvent::NoteOff { key: 60 });
        engine.event(KeyEvent::NoteOff { key: 43 });
        note(&mut engine, 64);
        out.extend(run(&mut engine, 12_000));
        out
    };
    for (index, desc) in params::PARAMETERS.entries().iter().enumerate() {
        if index == params::GAIN {
            continue;
        }
        let (plain, other) = (play(index, false), play(index, true));
        let gap: Vec<f32> = plain.iter().zip(&other).map(|(a, b)| a - b).collect();
        assert!(rms(&gap) > 1e-5, "{} does nothing", desc.name);
    }
}

#[test]
fn channels_play_the_three_keyboards() {
    let instrument = Tonewheel::new().unwrap();
    assert_eq!(instrument.route_key(0, 60, 0), Some(60));
    assert_eq!(instrument.route_key(1, 60, 0), Some(128 + 24));
    assert_eq!(instrument.route_key(2, 36, 1), Some(193));
    assert_eq!(instrument.route_key(9, 60, 0), Some(60));
    assert_eq!(instrument.route_key(0, 35, 0), None);
    assert_eq!(instrument.route_key(2, 61, 0), None);
    // Only the drawbars of a keyboard sound on it.
    for (first, count, code) in [
        (params::UPPER, 9, 60),
        (params::LOWER, 9, 152),
        (params::PEDALS, 2, 204),
    ] {
        let instrument = Tonewheel::new().unwrap();
        set(&instrument, params::NOISE, 0.0);
        set(&instrument, params::AGE, 0.0);
        for i in params::UPPER..params::PERCUSSION {
            let own = (first..first + count).contains(&i);
            set(&instrument, i, if own { 8.0 } else { 0.0 });
        }
        for other in [60, 152, 204] {
            let mut engine = start(&instrument);
            note(&mut engine, other);
            let level = rms(&run(&mut engine, 9_600)[4_800..]);
            assert_eq!(level > 1e-2, other == code, "{code} {other} {level}");
        }
    }
}

/// The sustain pedal is the foot switch of the rotary speaker.
#[test]
fn the_sustain_pedal_changes_the_rotors_speed() {
    let instrument = Tonewheel::new().unwrap();
    let mut engine = start(&instrument);
    let slow = engine.rotary_speeds()[0];
    let settle = |engine: &mut TonewheelEngine| {
        run(engine, 6 * 48_000);
        engine.rotary_speeds()[0]
    };
    engine.event(KeyEvent::Sustain(0.6));
    engine.event(KeyEvent::Sustain(1.0)); // still the same press
    let fast = settle(&mut engine);
    assert!(fast > 4.0 * slow, "{slow} {fast}");
    engine.event(KeyEvent::Sustain(0.0));
    assert!((settle(&mut engine) - fast).abs() < 0.1);
    engine.event(KeyEvent::Sustain(1.0));
    assert!((settle(&mut engine) - slow).abs() < 0.1);
    // The switch wins when it is moved, and the brake over both.
    engine.event(KeyEvent::Sustain(0.0));
    engine.event(KeyEvent::Sustain(1.0));
    set(&instrument, params::ROTARY_SPEED, 1.0);
    engine.param_changed(&instrument, params::ROTARY_SPEED);
    assert!((settle(&mut engine) - fast).abs() < 0.1);
    set(&instrument, params::ROTARY_BRAKE, 1.0);
    engine.apply_params(&instrument);
    assert!(settle(&mut engine) < 0.1);
    // A new engine under a pressed pedal does not count it as a press.
    let mut engine = start(&instrument);
    set(&instrument, params::ROTARY_BRAKE, 0.0);
    set(&instrument, params::ROTARY_SPEED, 0.0);
    engine.apply_params(&instrument);
    engine.set_sustain(1.0, true);
    assert!((settle(&mut engine) - slow).abs() < 0.1);
}

/// What hosts may automate must not click: no jump in the sound of held notes when it moves.
#[test]
fn automatable_parameters_do_not_click() {
    let mut loud = Vec::new();
    for (index, desc) in params::PARAMETERS.entries().iter().enumerate() {
        if !desc.automatable || index == params::GAIN {
            continue;
        }
        let instrument = Tonewheel::new().unwrap();
        set(&instrument, params::NOISE, 0.0);
        set(&instrument, params::EXPRESSION, 50.0);
        set(&instrument, params::VIBRATO_UPPER, 1.0);
        let mut engine = start(&instrument);
        note(&mut engine, 48);
        note(&mut engine, 192 + 12);
        run(&mut engine, 24_000);
        // The fourth difference hides the notes and shows a step at three to six times its height.
        // Allowed is a hundredth of the sound's peak.
        let rough = |x: &[f32]| {
            x.windows(5)
                .map(|w| (w[0] - 4.0 * w[1] + 6.0 * w[2] - 4.0 * w[3] + w[4]).abs())
                .fold(0.0, f32::max)
        };
        let mut after = run(&mut engine, 4_800);
        let mut before = rough(&after);
        let mut worst = 0f32;
        for value in [desc.min, desc.max, desc.min] {
            set(&instrument, index, value);
            engine.param_changed(&instrument, index);
            let from = after.len() - 4;
            after.extend(run(&mut engine, 4_800));
            // The step itself against the settled sound before and after it.
            let step = rough(&after[from..from + 1_000]);
            let settled = rough(&after[after.len() - 2_400..]);
            let peak = after[from..].iter().fold(0f32, |m, x| m.max(x.abs()));
            worst = worst.max((step - settled.max(before)) / peak);
            before = settled;
        }
        println!("{:24} {worst:.4}", desc.name);
        if worst > 0.03 {
            loud.push(desc.name);
        }
    }
    assert!(loud.is_empty(), "{loud:?}");
}

#[test]
fn factory_presets_load_and_name_every_value() {
    for (name, text) in presets::FACTORY_PRESETS {
        let (snapshot, _) = Snapshot::from_preset(
            Tonewheel::INFO.preset_format(),
            Tonewheel::EDIT_LIMITS,
            text,
            Tonewheel::NOTE_FIELDS,
            Tonewheel::STRING_FIELDS,
        )
        .unwrap_or_else(|e| panic!("{name:?}: {e}"));
        let instrument = Tonewheel::new().unwrap();
        let (_, warnings) = instrument.apply(&snapshot).unwrap();
        assert!(warnings.is_empty(), "{name:?}: {warnings:?}");
        let mut engine = start(&instrument);
        note(&mut engine, 60);
        note(&mut engine, 192);
        let out = run(&mut engine, 24_000);
        let peak = out.iter().fold(0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.01 && peak < 1.0, "{name:?}: {peak}");
    }
}

#[test]
fn the_state_keeps_every_parameter() {
    let one = Tonewheel::new().unwrap();
    for (index, desc) in params::PARAMETERS.entries().iter().enumerate() {
        set(&one, index, desc.min + 0.5 * (desc.max - desc.min));
    }
    let two = Tonewheel::new().unwrap();
    two.apply(&one.snapshot()).unwrap();
    for (a, b) in one.store().cells().iter().zip(two.store().cells()) {
        assert_eq!(a.value(), b.value(), "{}", a.desc().name);
    }
}

#[test]
fn all_notes_off_is_silence() {
    let instrument = Tonewheel::new().unwrap();
    set(&instrument, params::NOISE, 0.0);
    let mut engine = start(&instrument);
    note(&mut engine, 60);
    run(&mut engine, 4_800);
    assert!(engine.is_active());
    engine.event(KeyEvent::AllNotesOff);
    assert!(run(&mut engine, 4_800).iter().all(|x| *x == 0.0));
    assert!(!engine.is_active());
}

/// Controllers 11 and 1 reach the parameters a player expects under pedal and wheel.
#[test]
fn pedal_and_wheel_move_their_parameters() {
    use instruments_params::midi_map::{Message, Source};
    let ask = |cc, value| {
        let source = Source::Cc(cc);
        instruments_instrument::expression::<Tonewheel>(Message {
            source,
            channel: 0,
            value,
        })
    };
    let key = |index: usize| Tonewheel::PARAMETERS.entries()[index].key;
    assert_eq!(
        ask(11, 127).map(|(i, _)| key(i)),
        Some("tonewheel_expression")
    );
    for (value, on) in [(0, 0.0), (63, 0.0), (64, 1.0), (127, 1.0)] {
        let (index, x) = ask(1, value).unwrap();
        assert_eq!((key(index), x), ("tonewheel_rotary_speed", on));
    }
    assert_eq!(ask(7, 100), None);
}

/// Hosts and validators try odd rates. The sound may be poor there, but it is the right note at
/// the right level.
#[test]
fn odd_rates_play_in_bounds() {
    for rate in [
        1_000.0,
        1_234.567_8,
        8_000.0,
        12_345.678,
        45_678.901,
        768_000.0,
    ] {
        let instrument = Tonewheel::new().unwrap();
        let mut engine = instrument.engine().unwrap();
        engine.activate(&instrument, rate, 512).unwrap();
        engine.initialize_params(&instrument);
        note(&mut engine, 48);
        run(&mut engine, (0.2 * rate) as usize);
        let x = run(&mut engine, (0.2 * rate) as usize);
        let level = rms(&x);
        let peak = x.iter().fold(0.0f32, |a, x| a.max(x.abs()));
        assert!(level > 1e-3 && peak < 1.0, "{rate}: {level} {peak}");
    }
    let instrument = Tonewheel::new().unwrap();
    let mut engine = instrument.engine().unwrap();
    assert!(engine.activate(&instrument, 0.0, 512).is_err());
    assert!(engine.activate(&instrument, f64::NAN, 512).is_err());
}

fn settle(engine: &mut TonewheelEngine) -> f64 {
    run(engine, 5 * 48_000);
    engine.rotary_speeds()[0]
}

#[test]
fn a_command_to_the_speed_switch_wins_over_the_pedal_even_at_the_same_place() {
    let instrument = Tonewheel::new().unwrap();
    for (switch, wanted) in [(0.0, 0.8), (1.0, 6.7)] {
        set(&instrument, params::ROTARY_SPEED, switch);
        let mut engine = start(&instrument);
        engine.event(KeyEvent::Sustain(1.0));
        engine.event(KeyEvent::Sustain(0.0));
        engine.apply_params(&instrument); // the look at every block leaves the pedal's choice
        let toggled = settle(&mut engine);
        assert!((toggled - wanted).abs() > 3.0, "{toggled}");
        engine.param_changed(&instrument, params::ROTARY_SPEED);
        let hz = settle(&mut engine);
        assert!((hz - wanted).abs() < 0.3, "{hz}, not {wanted}");
    }
}

#[test]
fn after_a_reset_the_next_press_of_the_pedal_counts() {
    let instrument = Tonewheel::new().unwrap();
    let mut engine = start(&instrument);
    engine.event(KeyEvent::Sustain(1.0));
    engine.reset();
    let before = settle(&mut engine);
    engine.event(KeyEvent::Sustain(1.0));
    assert!((settle(&mut engine) - before).abs() > 3.0);
}

/// The percussion takes the contacts of the upper 1 foot drawbar: neither switching it nor leaving
/// it lets that drawbar sound for a moment.
#[test]
fn the_highest_drawbar_never_leaks_through_the_percussion() {
    let instrument = Tonewheel::new().unwrap();
    let find = |name: &str| {
        let all = params::PARAMETERS.entries();
        all.iter().position(|d| d.name == name).unwrap()
    };
    set(&instrument, params::NOISE, 0.0);
    set(&instrument, find("Key click"), 0.0);
    for foot in [
        "16'", "5 1/3'", "8'", "4'", "2 2/3'", "2'", "1 3/5'", "1 1/3'",
    ] {
        set(&instrument, find(&format!("Upper {foot}")), 0.0);
    }
    set(&instrument, find("Upper 1'"), 8.0);
    set(&instrument, params::PERCUSSION, 1.0);
    set(&instrument, find("Percussion level"), 0.0);
    let mut engine = start(&instrument);
    note(&mut engine, 60);
    run(&mut engine, 24_000);
    let peak = |x: &[f32]| x.iter().fold(0f32, |m, x| m.max(x.abs()));
    let silent = peak(&run(&mut engine, 4_800));
    set(&instrument, params::PRESET_UPPER, 1.0); // silence
    engine.apply_params(&instrument);
    let after = peak(&run(&mut engine, 4_800));
    assert!(after < 2.0 * silent + 1e-4, "{after} after {silent}");
}
