//! Both organs behind the interface of all instruments (C-003): parameters, MIDI, state.

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use instruments_combo_organ::instrument::{Combo, ComboEngine, Drawbars, Kind, Tabs};
use instruments_combo_organ::{ComboOrgan, Event, Model, Setting, params};
use instruments_dsp::{Event as KeyEvent, Processor, db_to_gain};
use instruments_instrument::{Engine, Instrument};
use instruments_params::{ParamTable, Snapshot};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: AllocDisabler = AllocDisabler;

const RATE: f64 = 48_000.0;

fn start<K: Kind>(instrument: &Combo<K>) -> ComboEngine<K> {
    let mut engine = instrument.engine().unwrap();
    engine.activate(instrument, RATE, 512).unwrap();
    engine.initialize_params(instrument);
    let db = instrument.store().cells()[params::GAIN].value();
    engine.set_gain(db_to_gain(db));
    engine
}

fn set<K: Kind>(instrument: &Combo<K>, id: u32, value: f32) {
    if let Some(index) = K::PARAMETERS.index(id) {
        instrument.store().cells()[index].set_from_host(value);
    }
}

fn note<K: Kind>(engine: &mut ComboEngine<K>, key: u8) {
    engine.event(KeyEvent::NoteOn { key, velocity: 0.7 });
}

fn run<K: Kind>(engine: &mut ComboEngine<K>, n: usize) -> Vec<f32> {
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    assert_no_alloc(|| engine.render_segment(&mut l, &mut r));
    l
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32).sqrt()
}

fn defaults<K: Kind>() {
    let mut engine = start(&Combo::<K>::new().unwrap());
    let mut organ = ComboOrgan::new(K::MODEL, RATE, 1);
    note(&mut engine, 60);
    organ.event(Event::KeyDown {
        key: 12,
        speed: 0.7,
    });
    let wrapped = run(&mut engine, 9_600);
    let (mut l, mut r) = (vec![0.0; 9_600], vec![0.0; 9_600]);
    organ.render(&mut l, &mut r);
    assert!(rms(&l) > 1e-3);
    assert_eq!(wrapped, l);
}

/// The parameters at their defaults leave the engine as it is.
#[test]
fn defaults_are_the_engines_own() {
    defaults::<Drawbars>();
    defaults::<Tabs>();
}

#[test]
fn settings_agree_with_their_parameters() {
    for table in [params::DRAWBAR_PARAMETERS, params::TAB_PARAMETERS] {
        let experts = table.entries().iter().filter(|desc| desc.id >= 100);
        for desc in experts {
            let name = desc.key.strip_prefix("combo_").unwrap().replace('_', "-");
            let setting = Setting::from_name(&name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!((desc.min, desc.max), setting.range(), "{name}");
            assert_eq!(desc.default, setting.default_value(), "{name}");
            assert_eq!(desc.id as usize, 100 + setting as usize);
        }
    }
    let ids = |table: ParamTable| table.entries().iter().filter(|d| d.id >= 100).count();
    assert_eq!(ids(params::TAB_PARAMETERS), Setting::ALL.len());
    // The drawbar organ has neither coils nor the trumpet's filter.
    assert_eq!(ids(params::DRAWBAR_PARAMETERS), Setting::ALL.len() - 2);
}

fn all_change_the_sound<K: Kind>() {
    let play = |id: u32, moved: bool| {
        let instrument = Combo::<K>::new().unwrap();
        // Vibrato, reverberation and amplifier on, so that nothing is hidden behind a switch.
        for on in [30, 40, 50] {
            set(&instrument, on, 1.0);
        }
        // Tabs share parts of the circuit, so each is tried beside the 8′ flute alone.
        for tab in 60..74 {
            let voices = (100..200).contains(&id) && tab < 69;
            let booster = [36, 70, 71, 72, 73].contains(&id) && [69, 71].contains(&tab);
            let on = tab == 62 || voices || booster;
            set(&instrument, tab, f32::from(u8::from(on)));
        }
        let cell = &instrument.store().cells()[K::PARAMETERS.index(id).unwrap()];
        let (desc, value) = (cell.desc(), cell.value());
        if moved {
            let down = value - desc.min > desc.max - value;
            cell.set_from_host(if down { desc.min } else { desc.max });
        }
        let mut engine = start(&instrument);
        for key in [40, 60, 67] {
            if instrument.accepts_key(key) {
                note(&mut engine, key);
            }
        }
        run(&mut engine, 9_600)
    };
    for desc in K::PARAMETERS.entries().iter().filter(|desc| desc.id != 1) {
        let (a, b) = (play(desc.id, false), play(desc.id, true));
        let gap: Vec<f32> = a.iter().zip(&b).map(|(a, b)| a - b).collect();
        assert!(rms(&gap) > 1e-5, "{}: {} does nothing", K::NAME, desc.name);
    }
}

/// Every parameter except the gain, which the front end sends, reaches the sound.
#[test]
fn every_parameter_of_the_drawbar_organ_changes_the_sound() {
    all_change_the_sound::<Drawbars>();
}

#[test]
fn every_parameter_of_the_tab_organ_changes_the_sound() {
    all_change_the_sound::<Tabs>();
}

/// The bass section lies directly below the manual, on every channel.
#[test]
fn one_keyboard_plays_manual_and_bass_section() {
    let drawbars = Combo::<Drawbars>::new().unwrap();
    let tabs = Combo::<Tabs>::new().unwrap();
    for channel in [0, 1, 2, 9] {
        assert_eq!(drawbars.route_key(channel, 48, 0), Some(48));
        assert_eq!(drawbars.route_key(channel, 47, 0), None);
        assert_eq!(tabs.route_key(channel, 47, 0), Some(47));
        assert_eq!(tabs.route_key(channel, 36, 0), Some(36));
        assert_eq!(tabs.route_key(channel, 35, 0), None);
        assert_eq!(tabs.route_key(channel, 96, 0), Some(96));
        assert_eq!(tabs.route_key(channel, 97, 0), None);
    }
    // Without any tab, only the bass section sounds.
    set(&tabs, 62, 0.0);
    set(&tabs, 65, 0.0);
    let mut engine = start(&tabs);
    note(&mut engine, 60);
    let manual = rms(&run(&mut engine, 9_600));
    note(&mut engine, 45);
    let bass = rms(&run(&mut engine, 9_600));
    assert!(bass > 1e-3 && bass > 30.0 * manual, "{bass} {manual}");
    engine.event(KeyEvent::NoteOff { key: 45 });
    engine.event(KeyEvent::NoteOff { key: 60 });
    run(&mut engine, 48_000);
    assert!(!engine.is_active());
}

/// What hosts may automate: knobs and pedals glide. Tabs and drawbars are switches in the original,
/// too, and may be heard as such.
fn nothing_clicks<K: Kind>() {
    let mut loud = Vec::new();
    for desc in K::PARAMETERS.entries() {
        let switch = !desc.labels.is_empty() || (10..16).contains(&desc.id);
        if !desc.automatable || desc.id == 1 {
            continue;
        }
        let instrument = Combo::<K>::new().unwrap();
        // Low, so that the sound has little of its own at the top.
        for id in 10..16 {
            set(&instrument, id, 0.0);
        }
        set(&instrument, 11, 8.0);
        set(&instrument, 14, 8.0);
        set(&instrument, 65, 0.0);
        set(&instrument, 30, 1.0);
        set(&instrument, 40, 1.0);
        set(&instrument, 50, 1.0);
        set(&instrument, 51, 10.0);
        set(&instrument, 52, 10.0);
        if desc.id == 36 {
            set(&instrument, 69, 1.0);
            set(&instrument, 71, 1.0);
        }
        let mut engine = start(&instrument);
        note(&mut engine, 48);
        run(&mut engine, 12_000);
        // The fourth difference hides the notes and shows a step at three to six times its height.
        // Allowed is a hundredth of the sound's peak.
        let rough = |x: &[f32]| {
            x.windows(5)
                .map(|w| (w[0] - 4.0 * w[1] + 6.0 * w[2] - 4.0 * w[3] + w[4]).abs())
                .fold(0.0, f32::max)
        };
        let mut after = run(&mut engine, 4_800);
        let mut before = rough(&after);
        let index = K::PARAMETERS.index(desc.id).unwrap();
        let mut worst = 0f32;
        for value in [desc.min, desc.max, desc.min] {
            set(&instrument, desc.id, value);
            engine.param_changed(&instrument, index);
            let from = after.len() - 4;
            after.extend(run(&mut engine, 4_800));
            let step = rough(&after[from..from + 1_000]);
            let settled = rough(&after[after.len() - 1_200..]);
            let peak = after[from..].iter().fold(0f32, |m, x| m.max(x.abs()));
            worst = worst.max((step - settled.max(before)) / peak);
            before = settled;
        }
        println!("{:22} {:24} {worst:.4}", K::NAME, desc.name);
        if !switch && worst > 0.03 {
            loud.push(desc.name);
        }
    }
    assert!(loud.is_empty(), "{loud:?}");
}

#[test]
fn automatable_controls_of_the_drawbar_organ_do_not_click() {
    nothing_clicks::<Drawbars>();
}

#[test]
fn automatable_controls_of_the_tab_organ_do_not_click() {
    nothing_clicks::<Tabs>();
}

/// A control that moves is heard the same however the blocks are cut.
#[test]
fn glides_do_not_depend_on_the_blocks() {
    let play = |cuts: &[usize]| {
        let instrument = Combo::<Tabs>::new().unwrap();
        set(&instrument, 50, 1.0);
        let mut engine = start(&instrument);
        note(&mut engine, 60);
        let mut out = run(&mut engine, 1_003);
        for (id, value) in [(37, 90.0), (54, 0.0), (41, 100.0)] {
            set(&instrument, id, value);
        }
        engine.apply_params(&instrument);
        for n in cuts.iter().cycle() {
            let n = (*n).min(6_000 - out.len());
            if n == 0 {
                break;
            }
            out.extend(run(&mut engine, n));
        }
        out
    };
    assert_eq!(play(&[4_997]), play(&[1, 64, 7, 333]));
}

fn presets_load<K: Kind>() {
    for (name, text) in K::PRESETS {
        let (snapshot, _) = Snapshot::from_preset(
            Combo::<K>::INFO.preset_format(),
            Combo::<K>::EDIT_LIMITS,
            text,
            Combo::<K>::NOTE_FIELDS,
            Combo::<K>::STRING_FIELDS,
        )
        .unwrap_or_else(|e| panic!("{name:?}: {e}"));
        let instrument = Combo::<K>::new().unwrap();
        let (_, warnings) = instrument.apply(&snapshot).unwrap();
        assert!(warnings.is_empty(), "{name:?}: {warnings:?}");
        let mut engine = start(&instrument);
        [48, 60, 64, 67].iter().for_each(|&k| note(&mut engine, k));
        let out = run(&mut engine, 24_000);
        let peak = out.iter().fold(0f32, |m, x| m.max(x.abs()));
        println!("{name:?} {peak:.2}");
        assert!(peak > 0.02 && peak < 1.0, "{name:?}: {peak}");
    }
}

#[test]
fn factory_presets_load_and_sound() {
    presets_load::<Drawbars>();
    presets_load::<Tabs>();
}

#[test]
fn the_state_keeps_every_parameter() {
    let one = Combo::<Tabs>::new().unwrap();
    for desc in Tabs::PARAMETERS.entries() {
        set(&one, desc.id, desc.min + 0.5 * (desc.max - desc.min));
    }
    let two = Combo::<Tabs>::new().unwrap();
    two.apply(&one.snapshot()).unwrap();
    for (a, b) in one.store().cells().iter().zip(two.store().cells()) {
        assert_eq!(a.value(), b.value(), "{}", a.desc().name);
    }
    assert_eq!(Tabs::MODEL, Model::Tabs);
}

/// Controllers 11 and 1 reach the parameters a player expects under pedal and wheel.
#[test]
fn pedal_and_wheel_move_their_parameters() {
    use instruments_params::midi_map::{Message, Source};
    let ask = |cc, value| {
        let source = Source::Cc(cc);
        instruments_instrument::expression::<Combo<Tabs>>(Message {
            source,
            channel: 0,
            value,
        })
    };
    let key = |index: usize| <Combo<Tabs>>::PARAMETERS.entries()[index].key;
    assert_eq!(ask(11, 127).map(|(i, _)| key(i)), Some("combo_pedal"));
    for (value, on) in [(0, 0.0), (63, 0.0), (64, 1.0), (127, 1.0)] {
        let (index, x) = ask(1, value).unwrap();
        assert_eq!((key(index), x), ("combo_vibrato", on));
    }
    assert_eq!(ask(7, 100), None);
}

fn odd_rates<K: Kind>() {
    for rate in [
        1_000.0,
        1_234.567_8,
        8_000.0,
        12_345.678,
        45_678.901,
        768_000.0,
    ] {
        let instrument = Combo::<K>::new().unwrap();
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
    let instrument = Combo::<K>::new().unwrap();
    let mut engine = instrument.engine().unwrap();
    assert!(engine.activate(&instrument, 0.0, 512).is_err());
    assert!(engine.activate(&instrument, f64::NAN, 512).is_err());
}

/// Hosts and validators try odd rates. The sound may be poor there, but it is the right note at
/// the right level.
#[test]
fn odd_rates_play_in_bounds() {
    odd_rates::<Drawbars>();
    odd_rates::<Tabs>();
}
