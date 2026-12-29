//! The whole organ, from events to samples.

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use instruments_tonewheel_organ::model::*;
use instruments_tonewheel_organ::{
    Event, Preset, Setting, Speed, TonewheelOrgan, Vibrato, wheel_for,
};
use std::f64::consts::TAU;
use std::ops::Range;

#[global_allocator]
static ALLOC: AllocDisabler = AllocDisabler;

const SR: f64 = 48_000.0;

/// A plain organ: one drawbar, nothing after the console that colours or moves.
fn dry(sr: f64) -> TonewheelOrgan {
    let mut h = TonewheelOrgan::new(sr, 1);
    for event in [
        Event::Noise(0.0),
        Event::RotaryOn(false),
        Event::Drive(0.0),
        Event::Age(0.0),
    ] {
        h.event(event);
    }
    draw(&mut h, [0.0, 0.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    h.reset();
    h
}

fn draw(h: &mut TonewheelOrgan, bars: [f32; 9]) {
    for (index, position) in bars.into_iter().enumerate() {
        h.event(Event::Drawbar {
            manual: Manual::Upper,
            index: index as u8,
            position,
        });
    }
}

fn down(h: &mut TonewheelOrgan, key: u8) {
    h.event(Event::KeyDown {
        manual: Manual::Upper,
        key,
        speed: 0.8,
    });
}

fn up(h: &mut TonewheelOrgan, key: u8) {
    h.event(Event::KeyUp {
        manual: Manual::Upper,
        key,
    });
}

fn render(h: &mut TonewheelOrgan, seconds: f64, sr: f64) -> Vec<f64> {
    let n = (seconds * sr) as usize;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    h.render(&mut l, &mut r);
    assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() < 8.0));
    l.into_iter().map(f64::from).collect()
}

/// Amplitude of the component at `hz`, Hann-windowed.
fn amplitude(x: &[f64], hz: f64, sr: f64) -> f64 {
    let (mut re, mut im, mut w) = (0.0, 0.0, 0.0);
    let len = x.len() as f64;
    for (n, x) in x.iter().enumerate() {
        let window = 0.5 - 0.5 * (TAU * n as f64 / len).cos();
        re += window * x * (TAU * hz * n as f64 / sr).cos();
        im += window * x * (TAU * hz * n as f64 / sr).sin();
        w += window;
    }
    2.0 * f64::hypot(re, im) / w
}

fn rms(x: &[f64]) -> f64 {
    (x.iter().map(|x| x * x).sum::<f64>() / x.len() as f64).sqrt()
}

fn db(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

#[test]
fn wheels_follow_the_gears() {
    assert_eq!(wheel_hz(46), 440.0);
    // Hammond organ 01: every note within a cent of equal temperament, the 192-tooth wheels one
    // to two cents sharp.
    for wheel in 1..=91u8 {
        let even = 440.0 * 2f64.powf((f64::from(wheel) - 46.0) / 12.0);
        let gap = cents(wheel_hz(wheel), even);
        if wheel < 85 {
            assert!(gap.abs() < 1.0, "wheel {wheel}: {gap}");
        } else {
            assert!((0.9..2.2).contains(&gap), "wheel {wheel}: {gap}");
        }
    }
}

#[test]
fn key_map_folds_back_at_both_ends() {
    // Published entries of the service manual's table.
    assert_eq!(wheel_for(0, Footage::F16 as usize), 13);
    assert_eq!(wheel_for(0, Footage::F8 as usize), 13);
    assert_eq!(wheel_for(55, Footage::F1 as usize), 80);
    // Whole rows of it: keys 12, 44, 49, 52, 56 and 61, drawbars 1 to 9.
    for (key, row) in [
        (12, [24, 31, 24, 36, 43, 48, 52, 55, 60]),
        (44, [44, 63, 56, 68, 75, 80, 84, 87, 80]),
        (49, [49, 68, 61, 73, 80, 85, 89, 80, 85]),
        (52, [52, 71, 64, 76, 83, 88, 80, 83, 88]),
        (56, [56, 75, 68, 80, 87, 80, 84, 87, 80]),
        (61, [61, 80, 73, 85, 80, 85, 89, 80, 85]),
    ] {
        assert_eq!(core::array::from_fn(|bar| wheel_for(key - 1, bar)), row);
    }
    // Pedals 1, 8, 13 and 25.
    let some = |row: [u8; 7]| row.map(|w| (w > 0).then_some(w));
    assert_eq!(pedal_wheels(0), some([1, 13, 13, 25, 32, 37, 44]));
    assert_eq!(pedal_wheels(7), some([8, 0, 20, 32, 39, 44, 51]));
    assert_eq!(pedal_wheels(12), some([13, 32, 25, 37, 44, 49, 56]));
    assert_eq!(pedal_wheels(24), some([25, 44, 37, 49, 56, 61, 68]));
    for key in 0..MANUAL_KEYS {
        for (bar, offset) in OFFSETS.into_iter().enumerate() {
            let wheel = wheel_for(key, bar);
            assert!((13..=91).contains(&wheel));
            assert_eq!(
                (i32::from(wheel) - 13 - key as i32 - offset).rem_euclid(12),
                0
            );
        }
    }
}

#[test]
fn a_key_sounds_its_wheel_at_every_rate() {
    for sr in [22_050.0, 44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        let mut h = dry(sr);
        down(&mut h, 33); // A4 at 8′
        render(&mut h, 0.1, sr);
        let x = render(&mut h, 0.5, sr);
        let level = amplitude(&x, 440.0, sr);
        assert!((0.018..0.032).contains(&level), "{sr}: {level}");
        // The rest (harmonics, leakage) lies far below.
        assert!(rms(&x) < level * 0.5f64.sqrt() * 1.01, "{sr}");
    }
}

#[test]
fn tune_moves_the_whole_organ() {
    let mut h = dry(SR);
    h.event(Event::Tune(100.0));
    down(&mut h, 33);
    render(&mut h, 0.1, SR);
    let x = render(&mut h, 1.0, SR);
    assert!(amplitude(&x, 440.0 * 2f64.powf(1.0 / 12.0), SR) > 0.018);
    assert!(amplitude(&x, 440.0, SR) < 0.001);
}

#[test]
fn a_shared_wheel_does_not_double_and_wires_weigh_the_contacts() {
    // The lowest and the 13th key share wheel 13 on the 16′ busbar.
    assert_eq!(wheel_for(0, 0), wheel_for(12, 0));
    let hz = wheel_hz(13);
    let level = |keys: &[u8]| {
        let mut h = dry(SR);
        draw(&mut h, [8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        h.reset();
        keys.iter().for_each(|&k| down(&mut h, k));
        render(&mut h, 0.2, SR);
        amplitude(&render(&mut h, 1.0, SR), hz, SR)
    };
    let one = level(&[0]);
    // Millman's theorem with each contact's own wire.
    let g = |key: u8| f64::from(contact_conductance(key.into(), 0));
    let expected = |keys: &[u8]| {
        let own: f64 = keys
            .iter()
            .filter(|&&k| k == 0 || k == 12)
            .map(|&k| g(k))
            .sum();
        own / (f64::from(BUS_LOAD) + keys.iter().map(|&k| g(k)).sum::<f64>())
    };
    // Lone contacts of 100 and 50 ohms: the second is louder.
    for keys in [&[12][..], &[0, 12], &[0, 16, 19, 23]] {
        let want = expected(keys) / expected(&[0]);
        let ratio = level(keys) / one;
        assert!(
            (ratio / want - 1.0).abs() < 0.02,
            "{keys:?}: {ratio}, {want}"
        );
    }
}

#[test]
fn noise_is_as_strong_as_on_a_real_organ() {
    // Measured by M. Michalzik on a B-3: 2.5 V from middle C with the 8′ drawbar, and 24 mV of noise
    // before the repair, 13 mV after it: 40 to 46 dB.
    let apart = |noise: f32| {
        let mut h = dry(SR);
        h.event(Event::Noise(noise));
        render(&mut h, 0.2, SR);
        let idle = rms(&render(&mut h, 0.5, SR));
        down(&mut h, 24);
        render(&mut h, 0.2, SR);
        20.0 * (rms(&render(&mut h, 0.5, SR)) / idle).log10()
    };
    let (worst, best) = (apart(1.0), apart(0.3));
    assert!(worst < 40.0 && best > 46.0 && best < 50.0, "{worst} {best}");
}

#[test]
fn percussion_is_single_triggered_and_mutes_the_top_drawbar() {
    let third = wheel_hz(wheel_for(24, Footage::F2_2_3 as usize));
    let mut h = dry(SR);
    draw(&mut h, [0.0; 9]);
    h.event(Event::Drawbar {
        manual: Manual::Upper,
        index: 8,
        position: 8.0,
    });
    h.event(Event::Percussion {
        on: true,
        soft: false,
        fast: true,
        third: true,
    });
    h.reset();
    let hit = |h: &mut TonewheelOrgan, key: u8, hz: f64| {
        down(h, key);
        amplitude(&render(h, 0.05, SR), hz, SR)
    };
    let first = hit(&mut h, 24, third);
    assert!(first > 0.02, "{first}");
    // Decays with its time constant.
    let early = amplitude(&render(&mut h, 0.05, SR), third, SR);
    let later = amplitude(&render(&mut h, 0.05, SR), third, SR);
    let want = (-0.05 / PERCUSSION_TAU_FAST).exp();
    assert!(
        (later / early - want).abs() < 0.05,
        "{} {want}",
        later / early
    );
    render(&mut h, 4.0, SR);
    // The 1′ is silent although its drawbar is out.
    assert!(rms(&render(&mut h, 0.2, SR)) < 1e-4);
    // Legato: nothing. Detached: again.
    let next = wheel_hz(wheel_for(28, Footage::F2_2_3 as usize));
    assert!(hit(&mut h, 28, next) < 0.01 * first);
    up(&mut h, 24);
    up(&mut h, 28);
    render(&mut h, 0.2, SR);
    assert!(hit(&mut h, 24, third) > 0.9 * first);
}

#[test]
fn percussion_decays_as_long_as_players_report_and_skips_the_vibrato() {
    let level = |fast: bool, vibrato: bool, at: f64| {
        let mut h = dry(SR);
        draw(&mut h, [0.0; 9]);
        h.event(Event::Percussion {
            on: true,
            soft: false,
            fast,
            third: false,
        });
        h.event(Event::Vibrato(Vibrato::V3));
        h.event(Event::VibratoOn {
            manual: Manual::Upper,
            on: vibrato,
        });
        h.reset();
        down(&mut h, 24);
        render(&mut h, at, SR);
        amplitude(
            &render(&mut h, 0.05, SR),
            wheel_hz(wheel_for(24, Footage::F4 as usize)),
            SR,
        )
    };
    // "About 1 s" and "4" to "5 s" to the end, from owners of B-3 and A-100: 20 to 30 dB down.
    for (fast, end) in [(true, 1.0), (false, 4.5)] {
        let fall = db(level(fast, false, 0.02) / level(fast, false, end));
        assert!((20.0..30.0).contains(&fall), "{fall} dB");
    }
    let start = db(level(true, false, 0.02) / level(false, false, 0.02));
    // 50 % louder, less what the fast one has lost by the middle of the measured stretch.
    let lost = 0.045 * (1.0 / PERCUSSION_TAU_FAST - 1.0 / PERCUSSION_TAU_SLOW);
    let want = db(1.5 * (-lost).exp());
    assert!((start - want).abs() < 0.2, "{start} dB, want {want}");
    assert_eq!(level(false, true, 0.3), level(false, false, 0.3));
}

#[test]
fn the_pedals_follow_the_lower_manuals_vibrato_switch() {
    let carrier = |manual: Manual| {
        let mut h = dry(SR);
        h.event(Event::PedalDrawbar {
            index: 1,
            position: 8.0,
        });
        h.event(Event::Vibrato(Vibrato::V3));
        h.event(Event::VibratoOn { manual, on: true });
        h.reset();
        h.event(Event::PedalDown { key: 24 });
        render(&mut h, 0.2, SR);
        amplitude(&render(&mut h, 2.0, SR), wheel_hz(61), SR)
    };
    assert!(carrier(Manual::Lower) < 0.8 * carrier(Manual::Upper));
}

#[test]
fn the_contacts_close_in_the_measured_order_and_time() {
    // Moro et al., JASA 2017: on the upper manual the 1′ is always first, the 16′ last, and all
    // close within about 1.3 mm of travel. On the lower manual the 2′ is first.
    let first_sound = |manual: Manual, bar: u8, speed: f32| {
        let mut h = dry(SR);
        draw(&mut h, [0.0; 9]);
        h.event(Event::Drawbar {
            manual,
            index: bar,
            position: 8.0,
        });
        h.reset();
        h.event(Event::KeyDown {
            manual,
            key: 36,
            speed,
        });
        let x = render(&mut h, 0.05, SR);
        let level = 0.05 * x[2000..].iter().fold(0.0f64, |m, x| m.max(x.abs()));
        1e3 * x.iter().position(|x| x.abs() > level).unwrap() as f64 / SR
    };
    // From the slowest key, 0.15 m/s, to the fastest, 1.7 m/s: 8.9 and 0.8 ms.
    for (speed, range) in [(0.0, 7.5..11.0), (1.0, 0.3..2.5)] {
        let early = first_sound(Manual::Upper, 8, speed);
        let late = first_sound(Manual::Upper, 0, speed);
        assert!(range.contains(&(late - early)), "{early} to {late} ms");
    }
    let [two, one] = [5, 8].map(|bar| first_sound(Manual::Lower, bar, 0.0));
    assert!(two + 3.0 < one, "{two} {one} ms");
}

#[test]
fn the_click_is_the_switching_itself() {
    // Energy above 5 kHz of a 262 Hz tone at the moment the key goes down.
    let burst = |click: f32| {
        let mut h = dry(SR);
        h.event(Event::Click(click));
        h.reset();
        let mut worst = 0.0f64;
        for _ in 0..8 {
            down(&mut h, 24);
            let x = render(&mut h, 0.0213, SR);
            let high: f64 = (0..60)
                .map(|k| amplitude(&x, 5_000.0 + 100.0 * f64::from(k), SR).powi(2))
                .sum();
            worst = worst.max(high.sqrt());
            up(&mut h, 24);
            render(&mut h, 0.05, SR);
        }
        worst
    };
    let (sharp, soft) = (burst(1.0), burst(0.0));
    assert!(db(sharp / soft) > 25.0, "{} dB", db(sharp / soft));
}

#[test]
fn vibrato_and_chorus() {
    let sound = |kind: Option<Vibrato>| {
        let mut h = dry(SR);
        if let Some(kind) = kind {
            h.event(Event::Vibrato(kind));
            h.event(Event::VibratoOn {
                manual: Manual::Upper,
                on: true,
            });
        }
        h.reset();
        down(&mut h, 45); // A5 at 8′
        render(&mut h, 0.2, SR);
        render(&mut h, 2.0, SR)
    };
    // The carrier loses to its sidebands the more the deeper the vibrato.
    let carrier = |kind| amplitude(&sound(kind), 880.0, SR);
    let still = carrier(None);
    let depths = [Vibrato::V1, Vibrato::V2, Vibrato::V3].map(|v| carrier(Some(v)) / still);
    assert!(
        depths[0] < 0.97 && depths[1] < depths[0] && depths[2] < depths[1],
        "{depths:?}"
    );
    let side = amplitude(&sound(Some(Vibrato::V3)), 880.0 + SCANNER_HZ, SR);
    assert!(side > 0.2 * still, "{side} {still}");
}

/// Plays a dense passage with every control moving; `slices` cuts the blocks.
fn passage(h: &mut TonewheelOrgan, sr: f64, slices: &[usize]) -> Vec<f32> {
    part(h, sr, slices, 0..80)
}

/// The steps `steps` of the passage.
fn part(h: &mut TonewheelOrgan, sr: f64, slices: &[usize], steps: Range<usize>) -> Vec<f32> {
    let step = (sr / 80.0) as usize;
    let (mut l, mut r) = (vec![0.0; step], vec![0.0; step]);
    let mut out = Vec::with_capacity(2 * steps.len() * step);
    let mut cut = slices.iter().cycle();
    for k in steps {
        let key = (k * 7 % 61) as u8;
        assert_no_alloc(|| {
            h.event(Event::KeyDown {
                manual: Manual::Upper,
                key,
                speed: 0.5,
            });
            h.event(Event::KeyDown {
                manual: Manual::Lower,
                key: 60 - key,
                speed: 1.0,
            });
            h.event(Event::KeyUp {
                manual: Manual::Upper,
                key: ((k + 52) * 7 % 61) as u8,
            });
            match k % 10 {
                0 => h.event(Event::PedalDown { key: (k / 4) as u8 }),
                1 => h.event(Event::RotarySpeed(if k > 40 {
                    Speed::Slow
                } else {
                    Speed::Fast
                })),
                2 => h.event(Event::Expression(k as f32 / 80.0)),
                3 => h.event(Event::Vibrato(if k > 40 {
                    Vibrato::V1
                } else {
                    Vibrato::C2
                })),
                4 => h.event(Event::VibratoOn {
                    manual: Manual::Lower,
                    on: k > 20,
                }),
                5 => h.event(Event::Percussion {
                    on: k > 30,
                    soft: false,
                    fast: true,
                    third: false,
                }),
                6 => h.event(Event::Drive(k as f32 / 80.0)),
                7 => h.event(Event::Drawbar {
                    manual: Manual::Upper,
                    index: 8,
                    position: 8.0,
                }),
                8 => h.event(Event::Tune(k as f32 - 40.0)),
                _ => {
                    h.event(Event::RotaryOn(k < 60));
                    h.event(Event::MicDistance(0.3 + k as f32 / 80.0));
                    h.event(Event::MicSpread(k as f32 / 80.0));
                }
            }
            let mut at = 0;
            while at < step {
                let end = (at + cut.next().unwrap()).min(step);
                h.render(&mut l[at..end], &mut r[at..end]);
                at = end;
            }
        });
        out.extend(l.iter().chain(&r));
    }
    out
}

#[test]
fn block_size_does_not_matter_and_nothing_allocates() {
    let mut h = TonewheelOrgan::new(SR, 7);
    let whole = passage(&mut h, SR, &[1 << 20]);
    assert!(whole.iter().all(|x| x.is_finite() && x.abs() < 8.0));
    for slices in [&[1][..], &[64], &[7, 32, 33, 129]] {
        let cut = passage(&mut TonewheelOrgan::new(SR, 7), SR, slices);
        assert!(whole == cut, "slices {slices:?}");
    }
}

#[test]
fn stays_finite_at_every_rate() {
    for sr in [22_050.0, 44_100.0, 96_000.0, 192_000.0] {
        let out = passage(&mut TonewheelOrgan::new(sr, 3), sr, &[256]);
        assert!(out.iter().all(|x| x.is_finite() && x.abs() < 8.0), "{sr}");
    }
}

#[test]
fn both_microphones_hear_the_same_level() {
    let mut h = TonewheelOrgan::new(SR, 1);
    h.event(Event::RotarySpeed(Speed::Fast));
    h.reset();
    [12, 24, 31, 40].into_iter().for_each(|k| down(&mut h, k));
    let n = (3.0 * SR) as usize;
    let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
    h.render(&mut l, &mut r);
    let level = |x: Vec<f32>| rms(&x.into_iter().map(f64::from).collect::<Vec<_>>());
    let gap = db(level(l) / level(r));
    assert!(gap.abs() < 0.5, "{gap} dB");
}

#[test]
fn releases_to_silence_and_sleeps() {
    let mut h = TonewheelOrgan::new(SR, 1);
    h.event(Event::Noise(0.0));
    h.reset();
    assert!(!h.is_active());
    down(&mut h, 20);
    h.event(Event::PedalDown { key: 3 });
    render(&mut h, 0.5, SR);
    assert!(h.is_active());
    h.event(Event::AllUp);
    render(&mut h, 0.4, SR);
    let tail = render(&mut h, 0.3, SR);
    assert!(rms(&tail[4_800..]) < 1e-5, "{}", rms(&tail[4_800..]));
    assert!(!h.is_active());
}

#[test]
fn unknown_keys_and_wild_values_are_harmless() {
    let mut h = TonewheelOrgan::new(SR, 1);
    for key in [61, 200, 255] {
        down(&mut h, key);
        up(&mut h, key);
        h.event(Event::PedalDown { key });
    }
    h.event(Event::Drawbar {
        manual: Manual::Lower,
        index: 99,
        position: 4.0,
    });
    h.event(Event::Drawbar {
        manual: Manual::Upper,
        index: 2,
        position: 1e9,
    });
    h.event(Event::Tune(1e9));
    h.event(Event::Expression(-3.0));
    down(&mut h, 60);
    render(&mut h, 0.2, SR);
}

#[test]
fn settings_at_their_defaults_change_nothing() {
    let slices = &[256][..];
    let plain = passage(&mut TonewheelOrgan::new(SR, 7), SR, slices);
    let mut h = TonewheelOrgan::new(SR, 7);
    for &s in Setting::ALL {
        let (from, to) = s.range();
        assert!((from..=to).contains(&s.default_value()), "{s:?}");
        assert_eq!(Setting::from_name(s.name()), Some(s));
        h.event(Event::Set(s, to));
        h.event(Event::Set(s, s.default_value()));
    }
    h.reset();
    assert!(plain == passage(&mut h, SR, slices));
}

#[test]
fn every_setting_is_heard_and_safe_at_both_ends() {
    // With percussion from step 35 and the rotors slowing down from 41.
    let steps = 28..48;
    let plain = part(&mut TonewheelOrgan::new(SR, 7), SR, &[256], steps.clone());
    std::thread::scope(|scope| {
        for &s in Setting::ALL {
            let (plain, steps) = (&plain, &steps);
            scope.spawn(move || {
                let mut heard = false;
                let mut last = None;
                for value in [-1e9, 1e9] {
                    let mut h = TonewheelOrgan::new(SR, 7);
                    h.event(Event::Set(s, value));
                    h.reset();
                    // The motor's time shows only when it is switched.
                    let motor = s == Setting::MotorTime;
                    h.event(Event::Motor(!motor));
                    let out = part(&mut h, SR, &[256], steps.clone());
                    assert!(
                        out.iter().all(|x| x.is_finite() && x.abs() < 16.0),
                        "{s:?} {value}"
                    );
                    heard |= if motor {
                        last.is_some_and(|last| last != out)
                    } else {
                        out != *plain
                    };
                    last = Some(out);
                }
                assert!(heard, "{s:?}");
            });
        }
    });
}

#[test]
fn all_settings_together_at_every_rate() {
    for (sr, pick) in [(22_050.0, 0), (44_100.0, 1), (192_000.0, 1), (48_000.0, 2)] {
        let make = || {
            let mut h = TonewheelOrgan::new(sr, 3);
            for (k, &s) in Setting::ALL.iter().enumerate() {
                let (from, to) = s.range();
                let high = pick == 1 || pick == 2 && k % 2 == 0;
                assert_no_alloc(|| h.event(Event::Set(s, if high { to } else { from })));
            }
            h
        };
        let out = passage(&mut make(), sr, &[256]);
        assert!(out.iter().all(|x| x.is_finite() && x.abs() < 32.0), "{sr}");
        assert!(out == passage(&mut make(), sr, &[7, 32, 33, 129]), "{sr}");
    }
}

#[test]
fn the_tone_control_darkens_the_treble_only() {
    // Key 36 at 1′ is wheel 85, key 0 at 8′ wheel 13.
    let level = |bar: usize, key: u8, tone: f32| {
        let mut h = dry(SR);
        let mut bars = [0.0; 9];
        bars[bar] = 8.0;
        draw(&mut h, bars);
        h.event(Event::Set(Setting::Tone, tone));
        h.reset();
        down(&mut h, key);
        let x = render(&mut h, 1.0, SR);
        db(rms(&x[24_000..]))
    };
    let treble = level(8, 36, 0.0) - level(8, 36, 1.0);
    let bass = level(2, 0, 0.0) - level(2, 0, 1.0);
    // R41 / (R40 + R41) is −12 dB.
    assert!((treble + 11.5).abs() < 0.8, "{treble}");
    assert!((-0.4..0.0).contains(&bass), "{bass}");
}

#[test]
fn old_capacitors_and_wires_change_the_balance() {
    // Key 0 at 8′ is wheel 13 behind 50 ohms, key 60 at 8′ wheel 73 behind 10 and 6.
    let level = |key: u8, setting: Setting, value: f32| {
        let mut h = dry(SR);
        h.event(Event::Set(setting, value));
        h.reset();
        down(&mut h, key);
        let x = render(&mut h, 1.0, SR);
        db(rms(&x[24_000..]))
    };
    let change = |key, setting: Setting, value| {
        level(key, setting, value) - level(key, setting, setting.default_value())
    };
    let near = |x: f64, want: f64| assert!((x - want).abs() < 0.3, "{x}, not {want}");
    near(change(0, Setting::Taper, 0.0), db(50.0 / 24.0));
    near(change(60, Setting::Taper, 0.0), db(16.0 / 24.0));
    near(change(0, Setting::OldCapacitors, 1.0), 0.0);
    near(
        change(60, Setting::OldCapacitors, 1.0),
        f64::from(old_capacitors_db(73)),
    );
}

/// Rising zero crossings per second.
fn pitch(x: &[f64], sr: f64) -> f64 {
    let n = x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
    n as f64 * sr / x.len() as f64
}

/// H-007: the wheels run down together when the motor is off, get quieter with their speed, and
/// come back to the exact pitch.
#[test]
fn the_motor_stops_and_starts_the_wheels() {
    let mut h = dry(SR);
    h.event(Event::Set(Setting::MotorTime, 0.25));
    down(&mut h, 33);
    render(&mut h, 0.2, SR);
    let before = render(&mut h, 0.5, SR);
    let hz = pitch(&before, SR);

    h.event(Event::Motor(false));
    render(&mut h, 0.2, SR);
    let falling = render(&mut h, 0.05, SR);
    let part = pitch(&falling, SR) / hz;
    assert!((0.3..0.8).contains(&part), "{part}");
    // The voltage follows the speed; the preamplifier's response adds a little to that.
    let level = |x: &[f64]| (x.iter().map(|x| x * x).sum::<f64>() / x.len() as f64).sqrt();
    let quieter = level(&falling) / level(&before);
    assert!(
        (0.6 * part..1.6 * part).contains(&quieter),
        "{quieter} {part}"
    );
    render(&mut h, 2.0, SR);
    assert!(level(&render(&mut h, 0.1, SR)) < 1e-4 * level(&before));

    h.event(Event::Motor(true));
    render(&mut h, 0.3, SR);
    let rising = pitch(&render(&mut h, 0.1, SR), SR) / hz;
    assert!((0.2..0.95).contains(&rising), "{rising}");
    // A quarter of 8 s after the start it is synchronous again.
    render(&mut h, 1.7, SR);
    let after = render(&mut h, 0.5, SR);
    assert_eq!(pitch(&after, SR), hz);
    assert!((level(&after) / level(&before) - 1.0).abs() < 1e-3);
}

/// Neither the switch nor the changing speed clicks: the pitch moves, the wave does not jump.
#[test]
fn the_motor_does_not_click_and_ignores_the_block_size() {
    let play = |slices: &[usize]| {
        let mut h = dry(SR);
        h.event(Event::Set(Setting::MotorTime, 0.1));
        down(&mut h, 33);
        let mut cut = slices.iter().cycle();
        let mut out = Vec::new();
        for motor in [true, false, true] {
            h.event(Event::Motor(motor));
            let mut left = 24_011;
            while left > 0 {
                let n = left.min(*cut.next().unwrap());
                let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
                assert_no_alloc(|| h.render(&mut l, &mut r));
                out.extend(l);
                left -= n;
            }
        }
        out
    };
    let whole = play(&[1 << 20]);
    for slices in [&[1][..], &[64], &[7, 32, 33, 129]] {
        assert!(whole == play(slices), "slices {slices:?}");
    }
    let step = |x: &[f32]| {
        x.windows(3)
            .map(|w| (w[2] - 2.0 * w[1] + w[0]).abs())
            .fold(0.0, f32::max)
    };
    let steady = step(&whole[12_000..24_000]);
    assert!(step(&whole[24_000..]) < 1.05 * steady);
}

/// H-007: a worn contact misses or comes late; the others play exactly as before, and the same
/// contacts are bad each time.
#[test]
fn contact_wear_spoils_some_contacts() {
    let play = |wear: f32| {
        let mut h = dry(SR);
        h.event(Event::Set(Setting::ContactWear, wear));
        let mut notes = Vec::new();
        for key in 0..61 {
            down(&mut h, key);
            render(&mut h, 0.06, SR);
            let x = render(&mut h, 0.02, SR);
            notes.push(x.iter().fold(0.0f64, |a, x| a.max(x.abs())));
            up(&mut h, key);
            render(&mut h, 0.05, SR);
        }
        notes
    };
    let (sound, worn) = (play(0.0), play(2.0));
    let silent = |x: &[f64]| x.iter().filter(|x| **x < 1e-3).count();
    assert_eq!(silent(&sound), 0);
    // 30 % of the 61 contacts are bad and 40 % of their strokes miss: 7 are expected.
    assert!((2..15).contains(&silent(&worn)), "{}", silent(&worn));
    assert_eq!(worn, play(2.0));
    let same = sound
        .iter()
        .zip(&worn)
        .filter(|(a, b)| (*a / *b - 1.0).abs() < 1e-3);
    assert!(same.count() > 35);
}

/// H-007: a preset key sounds like the drawbars at its numbers, silences the percussion, and the
/// drawbar key brings back what the drawbars say.
#[test]
fn preset_keys_take_the_place_of_the_drawbars() {
    let play = |bars: [f32; 9], preset: Preset, percussion: bool| {
        let mut h = dry(SR);
        h.event(Event::Percussion {
            on: percussion,
            soft: false,
            fast: true,
            third: true,
        });
        h.event(Event::Preset {
            manual: Manual::Upper,
            preset,
        });
        draw(&mut h, bars);
        h.reset();
        down(&mut h, 24);
        let first = render(&mut h, 0.2, SR);
        h.event(Event::Preset {
            manual: Manual::Upper,
            preset: Preset::Drawbars,
        });
        render(&mut h, 0.1, SR);
        (first, render(&mut h, 0.1, SR))
    };
    let mine = [8.0, 8.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let own = play(mine, Preset::Drawbars, false);
    for (key, (bars, name)) in PRESETS[0].iter().enumerate() {
        let (fixed, after) = play(mine, Preset::Fixed(key as u8), true);
        let (same, _) = play(bars.map(f32::from), Preset::Drawbars, false);
        assert!(fixed == same, "{name}");
        assert!(rms(&fixed) > 1e-3);
        // The percussion is back as well, but has not been struck again.
        assert!(rms(&after) > 0.3 * rms(&own.1));
    }
    let (silent, _) = play(mine, Preset::Cancel, true);
    assert!(rms(&silent) < 1e-6, "{}", rms(&silent));
    let (unknown, _) = play(mine, Preset::Fixed(200), true);
    assert!(rms(&unknown) < 1e-6);
}

/// The lowest and the highest rate, every setting at its default and at both ends.
#[test]
fn stays_in_bounds_at_the_extreme_rates() {
    for sr in [22_050.0, 1_536_000.0] {
        for pick in 0..3 {
            let mut h = TonewheelOrgan::new(sr, 3);
            h.event(Event::Drive(1.0));
            for &s in Setting::ALL {
                let (from, to) = s.range();
                h.event(Event::Set(s, [s.default_value(), from, to][pick]));
            }
            h.reset();
            let out = part(&mut h, sr, &[256], 0..20);
            let peak = out.iter().fold(0.0f32, |a, x| a.max(x.abs()));
            assert!(
                out.iter().all(|x| x.is_finite()) && peak < 32.0,
                "{sr} {pick}: {peak}"
            );
        }
    }
}

/// The band-limited edges of the contacts swing below zero, a conductance cannot.
#[test]
fn many_contacts_at_once_never_divide_by_nothing() {
    for seed in 1..=8 {
        let mut o = TonewheelOrgan::new(48_000.0, seed);
        for (setting, x) in [
            (Setting::BusLoad, 2.0),
            (Setting::Taper, 1.5),
            (Setting::ContactSpread, 0.0),
            (Setting::Bounce, 3.0),
        ] {
            o.event(Event::Set(setting, x));
        }
        o.event(Event::Click(1.0));
        for index in 0..9 {
            o.event(Event::Drawbar {
                manual: Manual::Upper,
                index,
                position: 8.0,
            });
        }
        o.reset();
        let (mut l, mut r) = (vec![0.0; 4_800], vec![0.0; 4_800]);
        let mut level = |o: &mut TonewheelOrgan| {
            o.render(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|x| x.is_finite()), "seed {seed}");
            l.iter().chain(&r).fold(0f32, |m, x| m.max(x.abs()))
        };
        for key in 0..24 {
            o.event(Event::KeyDown {
                manual: Manual::Upper,
                key,
                speed: 1.0,
            });
        }
        let first = level(&mut o);
        for _ in 0..4 {
            level(&mut o);
        }
        let steady = level(&mut o);
        assert!(first < 3.0 * steady, "seed {seed}: {first} before {steady}");
    }
}
