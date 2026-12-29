//! Both organs from events to samples, and their circuits against what the makers printed.

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use instruments_combo_organ::network::{Circuit, Network, PORTS};
use instruments_combo_organ::{ComboOrgan, Event, Model, Setting, Tab, TabSet, model, tabs};
use std::f64::consts::TAU;

#[global_allocator]
static ALLOC: AllocDisabler = AllocDisabler;

const SR: f64 = 48_000.0;
const BOTH: [Model; 2] = [Model::Drawbars, Model::Tabs];

fn organ(model: Model, events: &[Event]) -> ComboOrgan {
    let mut o = ComboOrgan::new(model, SR, 1);
    o.event(Event::Set(Setting::Tuning, 0.0));
    events.iter().for_each(|&e| o.event(e));
    o.reset();
    o
}

fn down(key: u8) -> Event {
    Event::KeyDown { key, speed: 1.0 }
}

fn voice(tab: Tab) -> Vec<Event> {
    let one = |t| Event::Tab {
        tab: t,
        down: t == tab,
    };
    Tab::ALL.into_iter().map(one).collect()
}

fn play(o: &mut ComboOrgan, seconds: f64) -> Vec<f32> {
    let mut l = vec![0.0; (seconds * SR) as usize];
    let mut r = l.clone();
    o.render(&mut l, &mut r);
    assert_eq!(l, r);
    l
}

/// Amplitude at `hz`, with a Hann window.
fn level(x: &[f32], hz: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (k, &v) in x.iter().enumerate() {
        let t = k as f64;
        let v = f64::from(v) * (1.0 - (TAU * t / x.len() as f64).cos());
        let (sin, cos) = (TAU * hz * t / SR).sin_cos();
        re += v * cos;
        im += v * sin;
    }
    2.0 * re.hypot(im) / x.len() as f64
}

fn db(x: f64) -> f64 {
    20.0 * x.log10()
}

#[test]
fn network_in_motion_agrees_with_the_drawing() {
    let mut c = Circuit::default();
    let set = [Tab::Bass16, Tab::Oboe8, Tab::Trumpet8, Tab::Strings4];
    let set = set.iter().fold(TabSet::default(), |s, &t| s.with(t, true));
    tabs::draw(&mut c, set, tabs::COIL_OHM, tabs::TRUMPET_OHM);
    for (port, hz) in [(0, 110.0), (2, 800.0), (5, 3000.0)] {
        let mut n = Network::new(&c, SR);
        let mut loads = [0.0f32; PORTS];
        loads[port] = 3.0 / 47e3;
        loads[1] = 1.0 / 47e3;
        let out: Vec<f32> = (0..48_000)
            .map(|k| {
                let mut i = [0.0; PORTS];
                i[port] = (TAU * hz * f64::from(k) / SR).sin() as f32;
                n.process(&i, &loads)
            })
            .collect();
        let got = level(&out[24_000..], hz);
        // The trapezoidal rule shifts the frequency.
        let warped = (std::f64::consts::PI * hz / SR).tan() * SR / std::f64::consts::PI;
        let [re, im] = c.response(port, &loads.map(f64::from), warped);
        assert!(
            db(got / re.hypot(im)).abs() < 0.05,
            "port {port}: {got}, {re} {im}"
        );
    }
}

#[test]
fn bass_tab_gives_the_factory_voltage() {
    // SE-15 prints 130 mV peak to peak at the amplifier's input for *Bass 16′* at key 25, the
    // second C, whose generator gives 4 V.
    let mut c = Circuit::default();
    let set = TabSet::default().with(Tab::Bass16, true);
    tabs::draw(&mut c, set, tabs::COIL_OHM, tabs::TRUMPET_OHM);
    let mut n = Network::new(&c, SR);
    let mut loads = [0.0f32; PORTS];
    loads[1] = (1.0 / model::TAB_ISOLATOR) as f32;
    let (hz, width) = (model::pitch_hz(12), model::pulse_width(12).unwrap());
    let out: Vec<f32> = (0..24_000)
        .map(|k| {
            let high = (hz * f64::from(k) / SR).fract() < width;
            let mut i = [0.0; PORTS];
            i[1] = if high { 4.0 * loads[1] } else { 0.0 };
            n.process(&i, &loads)
        })
        .collect();
    let last = &out[20_000..];
    let top = last.iter().copied().fold(f32::MIN, f32::max);
    let low = last.iter().copied().fold(f32::MAX, f32::min);
    let off = db(f64::from(top - low) / 0.130);
    assert!(off.abs() < 2.0, "{off} dB");
}

#[test]
fn pulse_widths_agree_with_the_printed_voltages() {
    for pitch in 0..72 {
        if let Some(w) = model::pulse_width(pitch) {
            assert!((0.62..0.79).contains(&w), "{pitch}: {w}");
        }
    }
    // SE-28, note A, mean collector voltages of each divider's pair at a supply of 8 V.
    let volts = [(2.2, 6.2), (2.4, 6.0), (2.55, 5.9), (2.8, 5.7), (2.9, 5.5)];
    for (d, (first, second)) in volts.into_iter().enumerate() {
        let measured = 0.5 * (second / 8.0 + 1.0 - first / 8.0);
        let ours = model::pulse_width(9 + 12 * (4 - d)).unwrap();
        assert!(
            (ours - measured).abs() < 0.1,
            "divider {}: {ours}, {measured}",
            d + 1
        );
    }
}

#[test]
fn keys_sound_at_their_pitch() {
    // The A above middle C at 8′.
    let events = [
        Event::Drawbar { index: 0, step: 0 },
        Event::Drawbar { index: 2, step: 0 },
        Event::Drawbar { index: 3, step: 0 },
    ];
    for (model, events) in [
        (Model::Drawbars, events.to_vec()),
        (Model::Tabs, voice(Tab::Flute8)),
    ] {
        let mut o = organ(model, &events);
        o.event(down(21));
        let x = play(&mut o, 1.5);
        let x = &x[24_000..];
        let own = level(x, 440.0);
        assert!(own > 0.003, "{model:?}: {own}");
        for hz in [220.0, 330.0, 415.3, 466.2] {
            assert!(db(level(x, hz) / own) < -60.0, "{model:?} at {hz}");
        }
    }
}

#[test]
fn mixture_has_its_ranks_and_folds_only_the_top_c() {
    assert_eq!(model::drawbar_pitch(0, 6), Some(48));
    assert_eq!(model::drawbar_pitch(43, 5), Some(83));
    assert_eq!(model::drawbar_pitch(44, 5), None);
    assert_eq!(model::drawbar_pitch(36, 6), Some(72));
    assert_eq!(model::drawbar_pitch(48, 4), Some(72));
    assert_eq!(model::drawbar_pitch(37, 6), None);
    // The schedule counts 326 contacts for the manual with this mixture.
    let wired = (0..49).flat_map(|k| (0..7).filter_map(move |r| model::drawbar_pitch(k, r)));
    assert_eq!(wired.count(), 326);
}

#[test]
fn chords_load_the_tab_organs_busbars() {
    let mut one = organ(Model::Tabs, &voice(Tab::Flute8));
    one.event(down(12));
    let alone = level(&play(&mut one, 1.5)[24_000..], 261.63);
    for key in 13..24 {
        one.event(down(key));
    }
    let among = level(&play(&mut one, 1.5)[24_000..], 261.63);
    let loss = db(among / alone);
    assert!((-14.0..-3.0).contains(&loss), "{loss}");
}

#[test]
fn a_tab_brings_its_footage_to_the_others() {
    // With the 4′ piccolo down the oboe sounds an octave higher as well.
    let mut events = voice(Tab::Oboe8);
    events.push(Event::Tab {
        tab: Tab::Piccolo4,
        down: true,
    });
    let set = TabSet::default()
        .with(Tab::Oboe8, true)
        .with(Tab::Piccolo4, true);
    assert_eq!(set.footages(), [false, true, true]);
    let mut o = organ(Model::Tabs, &events);
    o.event(down(9));
    let x = play(&mut o, 1.0);
    assert!(level(&x[24_000..], 220.0) > 1e-4 && level(&x[24_000..], 440.0) > 1e-4);
}

#[test]
fn vibrato_moves_all_notes_by_its_depth() {
    for model in BOTH {
        let mut o = organ(
            model,
            &[Event::Vibrato(true), Event::Drawbar { index: 0, step: 0 }],
        );
        o.event(down(21));
        let x = play(&mut o, 2.0);
        // Rising zero crossings of the fundamental, isolated by a one-pole twice.
        let mut s = [0.0f64; 3];
        let y: Vec<f64> = x
            .iter()
            .map(|&x| {
                s[0] += 0.03 * (f64::from(x) - s[0]);
                s[1] += 0.03 * (s[0] - s[1]);
                s[2] += 0.03 * (s[1] - s[2]);
                s[2]
            })
            .collect();
        let mean = y[24_000..].iter().sum::<f64>() / (y.len() - 24_000) as f64;
        let ups: Vec<f64> = (24_000..y.len() - 1)
            .filter(|&k| y[k] < mean && y[k + 1] >= mean)
            .map(|k| k as f64 + (mean - y[k]) / (y[k + 1] - y[k]))
            .collect();
        let hz: Vec<f64> = ups.windows(9).map(|w| 8.0 * SR / (w[8] - w[0])).collect();
        let high = hz.iter().copied().fold(f64::MIN, f64::max);
        let low = hz.iter().copied().fold(f64::MAX, f64::min);
        let cents = 600.0 * (high / low).log2();
        let want = model::vibrato_cents(model, true);
        assert!(
            (0.85..1.1).contains(&(cents / want)),
            "{model:?}: {cents}, {want}"
        );
    }
}

/// A passage that uses everything.
fn passage(o: &mut ComboOrgan, slices: &[usize]) -> Vec<f32> {
    let mut out = Vec::new();
    o.event(Event::ReverbDepth(0.8));
    for k in 0..48u8 {
        o.event(match k {
            11 => Event::Reverb(true),
            14 => Event::Amp(true),
            20 => Event::AmpNormal(0.7),
            27 => Event::AmpTreble(0.9),
            32 => Event::ReverbLong(true),
            35 => Event::Reverb(false),
            38 => Event::Amp(false),
            k => match k % 12 {
                0 => Event::KeyDown { key: k, speed: 0.4 },
                1 => Event::KeyDown {
                    key: 12 + k / 2,
                    speed: 0.9,
                },
                2 => Event::Tab {
                    tab: Tab::ALL[usize::from(k / 4)],
                    down: k % 8 < 4,
                },
                3 => Event::Drawbar {
                    index: k / 12,
                    step: k / 6,
                },
                4 => Event::Vibrato(k < 24),
                5 => Event::BassDown { key: k / 6 },
                6 => Event::Pedal(1.0 - f32::from(k) / 60.0),
                7 => Event::Knee(f32::from(k) / 48.0),
                8 => Event::KeyUp { key: k - 8 },
                9 => Event::Treble(f32::from(k) / 48.0),
                10 => Event::BassUp { key: k / 6 },
                _ => Event::Tune(f32::from(k)),
            },
        });
        let mut left = 1000;
        for &n in slices.iter().cycle() {
            let n = n.min(left);
            let (mut l, mut r) = ([0.0; 512], [0.0; 512]);
            assert_no_alloc(|| o.render(&mut l[..n], &mut r[..n]));
            out.extend(&l[..n]);
            left -= n;
            if left == 0 {
                break;
            }
        }
    }
    out
}

#[test]
fn slices_do_not_matter_and_reset_starts_again() {
    for model in BOTH {
        let whole = passage(&mut ComboOrgan::new(model, SR, 7), &[512]);
        let mut o = ComboOrgan::new(model, SR, 7);
        assert_eq!(whole, passage(&mut o, &[1, 64, 7, 333]));
        assert!(whole.iter().any(|x| x.abs() > 0.01));
    }
}

#[test]
fn events_do_not_allocate() {
    for model in BOTH {
        let mut o = ComboOrgan::new(model, SR, 7);
        let (mut l, mut r) = ([0.0; 64], [0.0; 64]);
        assert_no_alloc(|| {
            for tab in Tab::ALL {
                o.event(Event::Tab { tab, down: true });
                o.render(&mut l, &mut r);
            }
            for index in 0..7 {
                o.event(Event::Drawbar { index, step: 9 });
                o.event(down(index));
                o.event(down(200));
                o.event(Event::BassDown { key: 90 });
                o.render(&mut l, &mut r);
            }
            for event in [
                Event::Reverb(true),
                Event::ReverbLong(true),
                Event::ReverbDepth(1.0),
                Event::Amp(true),
                Event::AmpNormal(0.9),
                Event::AmpBrilliant(0.9),
                Event::AmpBass(0.9),
                Event::AmpTreble(0.1),
                Event::AmpCut(0.9),
                Event::Set(Setting::SpringRing, 2.0),
                Event::Set(Setting::SpringSpeed, 0.7),
            ] {
                o.event(event);
                o.render(&mut l, &mut r);
            }
            o.event(Event::AllUp);
            o.reset();
        });
    }
}

#[test]
fn sound_ends_after_the_last_key() {
    for model in BOTH {
        let mut o = organ(model, &[]);
        assert!(!o.is_active());
        assert!(play(&mut o, 0.1).iter().all(|&x| x == 0.0));
        o.event(down(10));
        play(&mut o, 0.3);
        assert!(o.is_active());
        o.event(Event::AllUp);
        let x = play(&mut o, 0.6);
        // What the filters still hold when they are switched off is far below hearing.
        let end = x.iter().rposition(|&x| x != 0.0).unwrap();
        assert!(
            x[end - 200..=end].iter().all(|x| x.abs() < 1e-5),
            "{model:?}"
        );
        assert!(!o.is_active());
    }
}

#[test]
fn springs_ring_on_and_stop_with_their_switch() {
    for model in BOTH {
        let mut o = organ(model, &[Event::Reverb(true), Event::ReverbLong(true)]);
        o.event(down(24));
        play(&mut o, 0.4);
        o.event(Event::AllUp);
        play(&mut o, 0.3);
        let power = |x: &[f32]| x.iter().map(|x| f64::from(x * x)).sum::<f64>();
        let early = power(&play(&mut o, 0.2));
        play(&mut o, 0.8);
        let late = power(&play(&mut o, 0.2));
        // 60 dB in about two seconds.
        let fall = 10.0 * (early / late).log10();
        assert!((18.0..45.0).contains(&fall), "{model:?} {fall}");
        assert!(o.is_active());
        o.event(Event::Reverb(false));
        play(&mut o, 0.4);
        assert!(!o.is_active());
        // Nothing of the old sound is left in the springs.
        o.event(Event::Reverb(true));
        assert!(play(&mut o, 0.2).iter().all(|x| x.abs() < 1e-6));
    }
}

#[test]
fn the_medium_position_gives_half_the_reverberation() {
    // SE-15: a tap in the middle of two times 100 kΩ.
    let ring = |long| {
        let set = [Event::Reverb(true), Event::ReverbLong(long)];
        let mut o = organ(Model::Tabs, &set);
        o.event(down(24));
        play(&mut o, 0.4);
        o.event(Event::AllUp);
        play(&mut o, 0.3);
        play(&mut o, 0.5)
            .iter()
            .map(|x| f64::from(x * x))
            .sum::<f64>()
    };
    let off = 10.0 * (ring(true) / ring(false)).log10();
    assert!((3.0..7.0).contains(&off), "{off}");
}

fn safe(x: &[f32]) -> bool {
    x.iter().all(|x| x.is_finite() && x.abs() < 12.0)
}

#[test]
fn every_sample_rate_is_safe() {
    for model in BOTH {
        for sr in [44_100.0, 96_000.0] {
            let x = passage(&mut ComboOrgan::new(model, sr, 3), &[512]);
            assert!(safe(&x), "{model:?} {sr}");
        }
    }
}

fn every_setting_is_heard_and_safe(model: Model) {
    // One organ for all: computing its waves takes longest.
    let mut o = ComboOrgan::new(model, SR, 7);
    let chord = |o: &mut ComboOrgan, setting: Setting, x: f32| {
        o.event(Event::Set(setting, x));
        for event in [
            Event::AllUp,
            Event::Vibrato(true),
            Event::Reverb(true),
            Event::Amp(true),
            Event::Tab {
                tab: Tab::Oboe8,
                down: true,
            },
            Event::Tab {
                tab: Tab::Trumpet8,
                down: true,
            },
        ] {
            o.event(event);
        }
        o.reset();
        for key in [0, 16, 31] {
            o.event(Event::KeyDown { key, speed: 0.5 });
        }
        let out = play(o, 0.15);
        o.event(Event::Set(setting, setting.default_value()));
        out
    };
    let plain = chord(&mut o, Setting::Tuning, 1.0);
    for &setting in Setting::ALL {
        let (from, to) = setting.range();
        assert_eq!(
            chord(&mut o, setting, setting.default_value()),
            plain,
            "{setting:?}"
        );
        let tabs_only = matches!(setting, Setting::CoilLoss | Setting::TrumpetResistor);
        for x in [from, to] {
            if x == setting.default_value() {
                continue;
            }
            let out = chord(&mut o, setting, x);
            assert!(safe(&out), "{model:?} {setting:?}");
            let heard = out != plain;
            assert_eq!(
                heard,
                model == Model::Tabs || !tabs_only,
                "{model:?} {setting:?}"
            );
        }
    }
}

#[test]
fn settings_of_the_drawbar_organ() {
    every_setting_is_heard_and_safe(Model::Drawbars);
}

#[test]
fn settings_of_the_tab_organ() {
    every_setting_is_heard_and_safe(Model::Tabs);
}

#[test]
fn high_notes_do_not_alias() {
    // The highest C at 4′, 4186 Hz: nothing between its harmonics.
    let mut o = organ(Model::Drawbars, &[]);
    o.event(down(48));
    let x = play(&mut o, 1.5);
    let x = &x[24_000..];
    let own = level(x, 4186.01);
    for hz in [900.0, 1500.0, 2600.0, 3300.0, 4800.0, 5700.0, 9100.0] {
        let other = db(level(x, hz) / own);
        assert!(other < -70.0, "{hz}: {other}");
    }
}

/// The lowest and the highest rate, every setting at its default and at both ends.
#[test]
fn stays_in_bounds_at_the_extreme_rates() {
    for sr in [22_050.0, 1_536_000.0] {
        for (model, pick) in [Model::Drawbars, Model::Tabs]
            .into_iter()
            .flat_map(|model| (0..3).map(move |pick| (model, pick)))
        {
            let mut o = ComboOrgan::new(model, sr, 3);
            for &s in Setting::ALL {
                let (from, to) = s.range();
                o.event(Event::Set(s, [s.default_value(), from, to][pick]));
            }
            o.reset();
            let out = passage(&mut o, &[256]);
            let peak = out.iter().fold(0.0f32, |a, x| a.max(x.abs()));
            assert!(
                out.iter().all(|x| x.is_finite()) && peak < 32.0,
                "{sr} {model:?} {pick}: {peak}"
            );
        }
    }
}

fn reverb(model: Model) -> ComboOrgan {
    organ(model, &[Event::Reverb(true), Event::ReverbDepth(1.0)])
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, x| m.max(x.abs()))
}

#[test]
fn springs_ring_out_while_their_depth_is_at_zero() {
    let after = |quiet: bool| {
        let mut o = reverb(Model::Drawbars);
        o.event(down(24));
        play(&mut o, 0.5);
        o.event(Event::KeyUp { key: 24 });
        play(&mut o, 0.1);
        o.event(Event::ReverbDepth(if quiet { 0.0 } else { 1.0 }));
        play(&mut o, 2.0);
        o.event(Event::ReverbDepth(1.0));
        play(&mut o, 0.1);
        peak(&play(&mut o, 0.2))
    };
    let (muted, open) = (after(true), after(false));
    assert!((muted / open - 1.0).abs() < 0.1, "{muted}, not {open}");
}

/// The drawbar organ's springs fade out. The tab organ's switch breaks the circuit itself: they
/// stop at once there, as the diagram has it, and what remains is the tone network's.
#[test]
fn switching_the_springs_off_ends_their_tail() {
    for model in BOTH {
        let tail = |off: bool| {
            let mut o = reverb(model);
            o.event(down(24));
            play(&mut o, 0.5);
            o.event(Event::KeyUp { key: 24 });
            play(&mut o, 0.6);
            if off {
                o.event(Event::Reverb(false));
            }
            let x = play(&mut o, 0.1);
            play(&mut o, 1.0);
            assert_eq!(o.is_active(), !off, "{model:?}");
            x
        };
        let (on, off) = (tail(false), tail(true));
        if model == BOTH[0] {
            let apart = |r: std::ops::Range<usize>| {
                let steps = r.map(|i| (on[i] - off[i]).abs());
                steps.fold(0f32, f32::max)
            };
            assert!(apart(0..24) < 0.1 * peak(&on[..24]), "{model:?}");
        }
        assert!(peak(&off[2_400..]) < 0.01 * peak(&on[2_400..]), "{model:?}");
    }
}

/// A host may stop calling as soon as the organ says that it is silent.
#[test]
fn a_silent_organ_has_already_forgotten_the_last_note() {
    for model in BOTH {
        let mut o = organ(model, &[]);
        o.event(down(24));
        play(&mut o, 0.2);
        o.event(Event::KeyUp { key: 24 });
        for _ in 0..(3.0 * SR) as usize {
            if !o.is_active() {
                break;
            }
            // Controls that add no sound do not keep the organ awake.
            o.event(Event::Reverb(false));
            o.event(Event::Set(Setting::SpringSpeed, 1.1));
            o.event(Event::Set(Setting::SpringSpeed, 0.9));
            play(&mut o, 1.0 / SR);
        }
        assert!(!o.is_active(), "{model:?}");
        assert!(o.hushed(), "{model:?}");
    }
}

/// Turning the springs' controls neither cuts their tail short nor keeps the organ awake.
#[test]
fn an_organ_with_springs_falls_silent_while_its_controls_move() {
    type Move = fn(bool) -> Event;
    let moves: [Move; 3] = [
        |up| Event::Set(Setting::SpringSpeed, if up { 1.1 } else { 0.9 }),
        |up| Event::Set(Setting::SpringRing, if up { 1.1 } else { 0.9 }),
        Event::Reverb,
    ];
    for model in BOTH {
        for (which, to) in moves.iter().enumerate() {
            let mut o = reverb(model);
            o.event(down(24));
            play(&mut o, 0.2);
            o.event(Event::KeyUp { key: 24 });
            for turn in 0..60 {
                o.event(to(turn % 2 == 1));
                play(&mut o, 0.1);
            }
            assert!(!o.is_active() && o.hushed(), "{model:?} {which}");
            // Nor do they wake it.
            o.event(Event::Reverb(true));
            play(&mut o, 0.1);
            assert!(!o.is_active(), "{model:?} {which}");
        }
    }
}

/// A shorter ring lets what still sounds fade out instead of cutting it.
#[test]
fn shortening_the_ring_does_not_cut_the_tail() {
    let mut o = reverb(Model::Drawbars);
    o.event(Event::Set(Setting::SpringRing, 2.0));
    o.event(down(24));
    play(&mut o, 0.5);
    o.event(Event::KeyUp { key: 24 });
    play(&mut o, 3.0);
    let before = peak(&play(&mut o, 0.05));
    o.event(Event::Set(Setting::SpringRing, 0.5));
    let after = peak(&play(&mut o, 0.05));
    assert!(after > 0.3 * before && before > 0.0, "{before} {after}");
}
