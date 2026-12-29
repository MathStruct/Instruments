//! The organ engine as a front end drives it (Spec 005).

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use instruments_dsp::{Event, Processor};
use instruments_pipe_organ::PipeOrganEngine;
use instruments_pipe_organ::dsp::Settings;
use instruments_pipe_organ::keys::Division::{self, Great, Pedal, Swell};
use instruments_pipe_organ::model::model;
use instruments_pipe_organ::params::STOPS;

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

fn dry(stops: &[&str]) -> Settings {
    for name in stops {
        assert!(STOPS.iter().any(|s| s.rank == *name), "{name}");
    }
    Settings {
        stops: STOPS.map(|s| stops.contains(&s.rank)),
        room: false,
        breath: 0.0,
        spread: 0.0,
        flexibility: 0.0,
        touch: 0.0,
        ..Settings::default()
    }
}

fn engine(settings: Settings, rate: f64) -> PipeOrganEngine {
    let mut engine = PipeOrganEngine::new(model().unwrap(), settings);
    engine.activate(rate).unwrap();
    engine
}

fn code(division: Division, midi: u8) -> u8 {
    division.code_of_midi(midi).unwrap()
}

fn on(engine: &mut PipeOrganEngine, division: Division, midi: u8) {
    let key = code(division, midi);
    engine.event(Event::NoteOn { key, velocity: 0.7 });
}

fn off(engine: &mut PipeOrganEngine, division: Division, midi: u8) {
    let key = code(division, midi);
    engine.event(Event::NoteOff { key });
}

fn render(engine: &mut PipeOrganEngine, frames: usize) -> [Vec<f32>; 2] {
    let mut out = [vec![0.0; frames], vec![0.0; frames]];
    let [l, r] = &mut out;
    engine.render(l, r);
    assert!(out.iter().flatten().all(|x| x.is_finite()));
    out
}

fn mono(engine: &mut PipeOrganEngine, frames: usize) -> Vec<f32> {
    let [l, r] = render(engine, frames);
    l.iter().zip(&r).map(|(l, r)| l + r).collect()
}

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
}

/// Amplitude and phase at `hz` under a Hann window, from sample `from`.
fn phasor(x: &[f32], hz: f64, rate: f64, from: usize, len: usize) -> (f64, f64) {
    let (mut re, mut im) = (0.0, 0.0);
    for i in 0..len {
        let window = 1.0 - (std::f64::consts::TAU * i as f64 / len as f64).cos();
        let (sin, cos) = (std::f64::consts::TAU * hz * (from + i) as f64 / rate).sin_cos();
        let x = f64::from(x[from + i]) * window;
        re += x * cos;
        im -= x * sin;
    }
    ((re * re + im * im).sqrt() * 2.0 / len as f64, im.atan2(re))
}

/// The pitch near `hz` in cents from it, by phase advance over the end of `x`.
fn cents(x: &[f32], hz: f64, rate: f64) -> f64 {
    let len = x.len() / 2;
    // short enough that an error of 25 cents is still less than half a turn
    let step = (len / 4).min((30.0 * rate / hz) as usize);
    let from = x.len() - len - step;
    let a = phasor(x, hz, rate, from, len).1;
    let b = phasor(x, hz, rate, from + step, len).1;
    let turn = std::f64::consts::TAU;
    let phase = (b - a + turn / 2.0).rem_euclid(turn) - turn / 2.0;
    1200.0 * (1.0 + phase * rate / (turn * step as f64) / hz).log2()
}

fn midi_hz(midi: u8) -> f64 {
    440.0 * ((f64::from(midi) - 69.0) / 12.0).exp2()
}

#[test]
fn every_stop_sounds_at_its_pitch_at_every_common_rate() {
    let pitch = [
        1.0, 1.0, 2.0, 3.0, 4.0, 0.0, 1.0, 1.0, 1.0, 1.0, 2.0, 1.0, 0.5, 1.0, 0.5,
    ];
    for rate in [
        44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0, 32_000.0, 64_000.0, 384_000.0,
    ] {
        for (stop, harmonic) in STOPS.iter().zip(pitch) {
            let mut e = engine(dry(&[stop.rank]), rate);
            on(&mut e, stop.division, 60);
            let x = mono(&mut e, (0.9 * rate) as usize);
            assert!(rms(&x[x.len() / 2..]) > 1e-3, "{} is silent", stop.name);
            if harmonic > 0.0 {
                let mut expected = 0.0;
                if stop.rank == "swell_celeste_8" {
                    expected = 9.0;
                }
                let hz = midi_hz(60) * harmonic * f64::exp2(expected / 1200.0);
                let error = cents(&x, hz, rate);
                assert!(
                    error.abs() < 1.0,
                    "{} at {rate}: {error:.2} cents",
                    stop.name
                );
            }
        }
    }
}

#[test]
fn retuning_keeps_each_kind_of_pipe_in_tune() {
    for rate in [48_000.0, 64_000.0] {
        for stop in [
            "pedal_octave_8",
            "great_principal_8",
            "great_gedackt_8",
            "swell_salicional_8",
            "great_trumpet_8",
            "swell_oboe_8",
        ] {
            let division = STOPS.iter().find(|s| s.rank == stop).unwrap().division;
            for midi in [36, 60, 84] {
                if division == Pedal && midi > 65 {
                    continue;
                }
                for a4 in [415.0, 466.0] {
                    let mut e = engine(Settings { a4, ..dry(&[stop]) }, rate);
                    on(&mut e, division, midi);
                    let x = mono(&mut e, (1.5 * rate) as usize);
                    let error = cents(&x, midi_hz(midi) * a4 / 440.0, rate);
                    assert!(
                        error.abs() < 3.0,
                        "{stop} {midi} at A = {a4}, {rate}: {error:.2} cents"
                    );
                }
            }
        }
    }
}

#[test]
fn a_temperament_moves_a_held_pipe() {
    let mut e = engine(dry(&["great_principal_8"]), 48_000.0);
    on(&mut e, Great, 64);
    render(&mut e, 24_000);
    let mut temperament = [0.0; 12];
    temperament[4] = -13.7;
    e.set(&Settings {
        temperament,
        ..dry(&["great_principal_8"])
    });
    let x = mono(&mut e, 48_000);
    assert!((cents(&x, midi_hz(64), 48_000.0) + 13.7).abs() < 1.0);
}

#[test]
fn the_output_does_not_depend_on_the_block_size() {
    let play = |blocks: &[usize]| {
        let mut s = Settings {
            room: true,
            flexibility: 1.0,
            tremulant: true,
            ..Settings::default()
        };
        s.stops = [true; STOPS.len()];
        let mut e = engine(s, 96_000.0);
        let mut sides = [Vec::new(), Vec::new()];
        for (step, (division, midi)) in [(Great, 48), (Swell, 67), (Pedal, 36), (Great, 55)]
            .into_iter()
            .enumerate()
        {
            on(&mut e, division, midi);
            if step == 3 {
                off(&mut e, Great, 48);
            }
            let mut left = 9_000;
            for &n in blocks.iter().cycle() {
                let n = n.min(left);
                let [l, r] = render(&mut e, n);
                sides[0].extend(l);
                sides[1].extend(r);
                left -= n;
                if left == 0 {
                    break;
                }
            }
        }
        sides
    };
    let whole = play(&[9_000]);
    assert!(whole.iter().all(|side| rms(side) > 1e-3));
    assert!(whole[0] != whole[1]);
    assert_eq!(whole, play(&[1, 63, 17, 256]));
    assert_eq!(whole, play(&[64]));
}

#[test]
fn stops_and_couplers_act_on_held_keys() {
    let mut e = engine(dry(&["great_principal_8"]), 48_000.0);
    on(&mut e, Great, 60);
    render(&mut e, 4_800);
    assert_eq!(e.sounding_pipes(), 1);
    e.set(&dry(&[
        "great_principal_8",
        "great_mixture_3",
        "swell_oboe_8",
    ]));
    assert_eq!(e.sounding_pipes(), 4, "the mixture's three pipes join");
    let coupled = Settings {
        couplers: [true, false, false],
        ..dry(&["great_principal_8", "great_mixture_3", "swell_oboe_8"])
    };
    e.set(&coupled);
    assert_eq!(e.sounding_pipes(), 5, "Swell to Great adds the oboe");
    // The Swell's own key keeps the coupled pipe when the Great's key goes up.
    on(&mut e, Swell, 60);
    off(&mut e, Great, 60);
    render(&mut e, 96_000);
    assert_eq!(e.sounding_pipes(), 1);
    e.set(&dry(&[]));
    render(&mut e, 96_000);
    assert_eq!(e.sounding_pipes(), 0);
    assert!(!e.is_active());
    // Great and Swell to Pedal.
    let mut e = engine(
        Settings {
            couplers: [false, true, true],
            ..dry(&["great_principal_8", "swell_flute_8", "pedal_subbass_16"])
        },
        48_000.0,
    );
    on(&mut e, Pedal, 48);
    assert_eq!(e.sounding_pipes(), 3);
}

#[test]
fn keyboards_outside_the_compass_and_pedals_are_ignored() {
    let mut e = engine(dry(&["great_principal_8"]), 48_000.0);
    for key in [0, 35, 92, 127, 184, 191, 222, 255] {
        e.event(Event::NoteOn { key, velocity: 1.0 });
        e.event(Event::NoteOff { key });
    }
    assert_eq!(e.sounding_pipes(), 0);
    on(&mut e, Great, 60);
    e.event(Event::Sustain(1.0));
    off(&mut e, Great, 60);
    render(&mut e, 96_000);
    assert_eq!(
        e.sounding_pipes(),
        0,
        "the sustain pedal holds no organ key"
    );
}

#[test]
fn a_released_note_ends_and_all_notes_off_is_immediate() {
    let mut e = engine(
        Settings {
            room: true,
            ..dry(&["great_principal_8", "great_trumpet_8"])
        },
        48_000.0,
    );
    on(&mut e, Great, 36);
    let loud = rms(&mono(&mut e, 48_000)[24_000..]);
    off(&mut e, Great, 36);
    let after = mono(&mut e, 48_000);
    assert!(rms(&after[..4_800]) > 0.05 * loud, "the room rings on");
    render(&mut e, 9 * 48_000); // the lowest pipe takes 4 s to fall by 100 dB, the room 3.6
    assert!(!e.is_active());
    assert_eq!(rms(&mono(&mut e, 1_000)), 0.0);
    on(&mut e, Great, 36);
    render(&mut e, 10_000);
    e.event(Event::AllNotesOff);
    assert_eq!(rms(&mono(&mut e, 4_800)), 0.0);
    assert!(!e.is_active());
    // It starts afresh: the same sound as from a new engine.
    on(&mut e, Great, 48);
    let again = mono(&mut e, 9_600);
    let mut new = engine(
        Settings {
            room: true,
            ..dry(&["great_principal_8", "great_trumpet_8"])
        },
        48_000.0,
    );
    on(&mut new, Great, 48);
    assert_eq!(again, mono(&mut new, 9_600));
}

#[test]
fn the_swell_box_quietens_only_the_swell() {
    let level = |stop: &str, division, expression| {
        let mut e = engine(
            Settings {
                expression,
                ..dry(&[stop])
            },
            48_000.0,
        );
        on(&mut e, division, 72);
        rms(&mono(&mut e, 48_000)[24_000..])
    };
    let (open, shut) = (
        level("swell_salicional_8", Swell, 1.0),
        level("swell_salicional_8", Swell, 0.0),
    );
    assert!(shut < 0.4 * open && shut > 0.02 * open);
    assert_eq!(
        level("great_principal_8", Great, 1.0),
        level("great_principal_8", Great, 0.0)
    );
}

#[test]
fn flexible_wind_sags_under_a_chord() {
    let pressure = |flexibility: f32| {
        let mut e = engine(
            Settings {
                flexibility,
                stops: [true; STOPS.len()],
                ..dry(&[])
            },
            48_000.0,
        );
        for midi in [36, 43, 48, 52, 55, 60, 64, 67, 72] {
            on(&mut e, Great, midi);
        }
        render(&mut e, 48_000);
        e.chest(Great)
    };
    assert_eq!(pressure(0.0), 1.0);
    let sagging = pressure(1.0);
    assert!((0.5..0.95).contains(&sagging), "{sagging}");
}

#[test]
fn the_tremulant_pulses_the_swell() {
    let depth = |tremulant: bool| {
        let s = Settings {
            tremulant,
            tremulant_depth: 1.0,
            tremulant_hz: 5.0,
            ..dry(&["swell_flute_8"])
        };
        let mut e = engine(s, 48_000.0);
        on(&mut e, Swell, 69);
        let x = mono(&mut e, 96_000);
        let levels: Vec<f64> = x[48_000..].chunks(1_200).map(rms).collect();
        let max = levels.iter().fold(0.0f64, |m, x| m.max(*x));
        let min = levels.iter().fold(f64::MAX, |m, x| m.min(*x));
        max / min
    };
    assert!(depth(false) < 1.02);
    assert!(depth(true) > 1.08);
}

#[test]
fn a_full_organ_stays_bounded_and_never_allocates() {
    for rate in [
        1_234.5, 8_000.0, 22_050.0, 32_000.0, 44_100.0, 48_000.0, 192_000.0, 768_000.0,
    ] {
        let mut e = engine(
            Settings {
                stops: [true; STOPS.len()],
                couplers: [true; 3],
                ..Settings::default()
            },
            rate,
        );
        let (mut l, mut r) = ([0.0; 480], [0.0; 480]);
        let mut peak = 0.0f32;
        assert_no_alloc(|| {
            let mut settings = *e.settings();
            for step in 0..60u32 {
                for division in Division::ALL {
                    let key = (step * 7 + 3) as usize % division.keys();
                    let event = |key| division.code(key).unwrap();
                    e.event(Event::NoteOn {
                        key: event(key),
                        velocity: 0.1 + 0.01 * step as f32,
                    });
                    e.event(Event::NoteOff {
                        key: event((key + 23) % division.keys()),
                    });
                }
                settings.stops[step as usize % 15] ^= true;
                settings.a4 = 430.0 + f64::from(step % 20);
                settings.expression = (step % 5) as f32 / 4.0;
                settings.room = step % 16 != 0;
                settings.tremulant = step % 9 == 0;
                e.set(&settings);
                if step == 50 {
                    e.choke(60);
                }
                e.render(&mut l, &mut r);
                peak = l.iter().chain(&r).fold(peak, |m, x| m.max(x.abs()));
            }
            e.event(Event::AllNotesOff);
        });
        assert!(peak.is_finite() && peak < 8.0, "{rate}: {peak}");
    }
}

/// The same pipe at another rate is as loud: what is a difference per sample must follow the rate.
#[test]
fn every_stop_is_as_loud_at_every_rate() {
    let level = |stop: usize, rate: f64| {
        let mut e = engine(dry(&[STOPS[stop].rank]), rate);
        on(&mut e, STOPS[stop].division, 60);
        let x = mono(&mut e, (0.8 * rate) as usize);
        20.0 * rms(&x[x.len() / 2..]).log10()
    };
    for (stop, name) in STOPS.iter().map(|stop| stop.name).enumerate() {
        let expected = level(stop, 48_000.0);
        for rate in [32_000.0, 44_100.0, 64_000.0, 96_000.0, 384_000.0] {
            let error = level(stop, rate) - expected;
            assert!(error.abs() < 1.0, "{name} at {rate}: {error:+.2} dB");
        }
    }
}

#[test]
fn impossible_rates_are_refused() {
    let mut e = PipeOrganEngine::new(model().unwrap(), Settings::default());
    for rate in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(e.activate(rate).is_err());
    }
}

/// Every key `semitones` away from equal temperament.
fn moved(semitones: f64) -> [f64; 56] {
    [(semitones / 12.0).exp2(); 56]
}

#[test]
fn a_distant_tuning_borrows_the_pipe_nearest_in_pitch() {
    for (stop, harmonic) in [
        ("great_principal_8", 1.0),
        ("swell_flute_4", 2.0),
        ("great_trumpet_8", 1.0),
        ("pedal_subbass_16", 0.5),
    ] {
        let division = STOPS.iter().find(|s| s.rank == stop).unwrap().division;
        for semitones in [-9.4, -1.5, 1.5, 3.3, 5.0] {
            let mut e = engine(
                Settings {
                    notes: moved(semitones),
                    a4: 415.0, // replaced by the tuning
                    ..dry(&[stop])
                },
                48_000.0,
            );
            on(&mut e, division, 53);
            let x = mono(&mut e, 96_000);
            let hz = midi_hz(53) * harmonic * f64::exp2(semitones / 12.0);
            let error = cents(&x, hz, 48_000.0);
            assert!(error.abs() < 3.0, "{stop} {semitones:+}: {error:.2} cents");
        }
    }
}

#[test]
fn a_tuning_moves_held_pipes_without_a_click_or_an_allocation() {
    let start = dry(&["great_principal_8"]);
    let mut e = engine(start, 48_000.0);
    on(&mut e, Great, 60);
    let steady = mono(&mut e, 48_000);
    let step = |x: &[f32]| x.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    let before = step(&steady[24_000..]);
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    let mut out = Vec::with_capacity(96_000);
    for block in 0..750 {
        // a master that glides a semitone up in a second, then stays
        let settings = Settings {
            notes: moved((f64::from(block) / 375.0).min(1.0)),
            ..start
        };
        assert_no_alloc(|| {
            e.set(&settings);
            e.render(&mut l, &mut r);
        });
        out.extend(l.iter().zip(&r).map(|(l, r)| l + r));
    }
    assert!(step(&out) < 1.3 * before, "{} after {before}", step(&out));
    let error = cents(&out[48_000..], midi_hz(61), 48_000.0);
    assert!(error.abs() < 2.0, "{error:.2} cents");
}

#[test]
fn any_tuning_a_master_can_send_stays_finite_and_bounded() {
    let tutti = Settings {
        stops: [true; STOPS.len()],
        couplers: [true; 3],
        ..dry(&[])
    };
    for rate in [8_000.0, 32_000.0, 44_100.0, 48_000.0, 64_000.0, 384_000.0] {
        for hz in [f64::MIN_POSITIVE, 1.0, 20.0, 300.0, 5e3, 2e4, 1e6, 1e300] {
            // struck under the tuning, and moved there while sounding
            for held in [false, true] {
                let tuned = Settings {
                    notes: std::array::from_fn(|key| hz / midi_hz(36 + key as u8)),
                    ..tutti
                };
                let mut e = engine(if held { tutti } else { tuned }, rate);
                for midi in [36, 60, 91] {
                    on(&mut e, Great, midi);
                }
                render(&mut e, (0.05 * rate) as usize);
                e.set(&tuned);
                let [l, r] = render(&mut e, (0.1 * rate) as usize);
                let peak = l.iter().chain(&r).fold(0.0f32, |m, x| m.max(x.abs()));
                assert!(peak < 2.0, "{hz:e} Hz at {rate}, held {held}: {peak}");
            }
        }
    }
}

#[test]
fn a_new_strike_chooses_its_pipe_anew_while_the_old_one_dies_away() {
    let start = dry(&["great_principal_8"]);
    let mut e = engine(start, 48_000.0);
    on(&mut e, Great, 60);
    render(&mut e, 24_000);
    off(&mut e, Great, 60);
    render(&mut e, 64);
    assert_eq!(e.sounding_pipes(), 1);
    e.set(&Settings {
        notes: moved(12.0),
        ..start
    });
    on(&mut e, Great, 60);
    let x = mono(&mut e, 96_000);
    let level = |midi| phasor(&x, midi_hz(midi), 48_000.0, 48_000, 48_000).0;
    // Its own pipe could follow only five semitones up.
    assert!(level(72) > 10.0 * level(65), "{} {}", level(72), level(65));
    let error = cents(&x, midi_hz(72), 48_000.0);
    assert!(error.abs() < 3.0, "{error:.2} cents");
}

/// The rank has no pipe for the new tuning: the old one dies away as if nothing had been pressed.
#[test]
fn a_strike_that_finds_no_pipe_leaves_the_one_that_dies_away() {
    let start = dry(&["great_superoctave_2", "great_principal_8"]);
    let tail = |strike: bool| {
        let mut e = engine(start, 48_000.0);
        on(&mut e, Great, 60);
        render(&mut e, 24_000);
        off(&mut e, Great, 60);
        render(&mut e, 64);
        let far = Settings {
            notes: moved(48.0),
            ..start
        };
        e.set(&far);
        if strike {
            on(&mut e, Great, 60);
        }
        e.set(&Settings { breath: 0.5, ..far });
        mono(&mut e, 4_800)
    };
    let (alone, struck) = (tail(false), tail(true));
    assert!(alone.iter().any(|x| x.abs() > 1e-4));
    assert!(alone == struck);
}

#[test]
fn a_pipe_too_short_for_the_rate_falls_silent_and_speaks_again() {
    // The top note of the 2' at 32 kHz, five semitones up, has less than the four samples of bore
    // that the model needs.
    let start = dry(&["great_superoctave_2"]);
    let high = Settings {
        notes: moved(5.0),
        ..start
    };
    let mut e = engine(start, 32_000.0);
    on(&mut e, Great, 91);
    let steady = rms(&mono(&mut e, 32_000)[16_000..]);
    e.set(&high);
    let after = rms(&mono(&mut e, 32_000)[16_000..]);
    assert!(after < 1e-3 * steady, "{after} after {steady}");
    e.set(&start);
    let again = rms(&mono(&mut e, 32_000)[16_000..]);
    assert!(
        (again / steady - 1.0).abs() < 0.05,
        "{again} after {steady}"
    );

    let mut e = engine(high, 32_000.0);
    on(&mut e, Great, 91);
    assert_eq!(rms(&mono(&mut e, 3_200)), 0.0);
    e.set(&start);
    let late = rms(&mono(&mut e, 32_000)[16_000..]);
    assert!((late / steady - 1.0).abs() < 0.05, "{late} after {steady}");
}

#[test]
fn a_pipe_sounds_the_same_after_another_on_its_lane() {
    for (first, second) in [
        ("pedal_posaune_16", "swell_oboe_8"),
        ("pedal_subbass_16", "great_superoctave_2"),
    ] {
        let place = |stop: &str| STOPS.iter().find(|s| s.rank == stop).unwrap().division;
        let settings = dry(&[first, second]);
        let mut fresh = engine(settings, 48_000.0);
        on(&mut fresh, place(second), 60);
        let expected = mono(&mut fresh, 9_600);
        let mut e = engine(settings, 48_000.0);
        on(&mut e, place(first), 36);
        render(&mut e, 24_000);
        off(&mut e, place(first), 36);
        while e.is_active() {
            render(&mut e, 4_800);
        }
        on(&mut e, place(second), 60);
        let got = mono(&mut e, 9_600);
        let gap = got.iter().zip(&expected).map(|(a, b)| (a - b).abs());
        assert!(gap.fold(0.0, f32::max) < 1e-9, "{second} after {first}");
    }
}

#[test]
fn choking_a_key_also_cuts_the_pipes_it_pulls_through_a_coupler() {
    let left = |coupled: bool| {
        let mut e = engine(
            Settings {
                couplers: [coupled, false, false],
                ..dry(&["swell_oboe_8"])
            },
            48_000.0,
        );
        let division = if coupled { Great } else { Swell };
        on(&mut e, division, 60);
        render(&mut e, 24_000);
        e.choke(code(division, 60));
        mono(&mut e, 4_800)
    };
    assert_eq!(left(true), left(false));
}

#[test]
fn numbers_too_small_for_f32_are_flushed_while_rendering() {
    // A bass pipe dies away on a lane beside one that is held.
    let mut e = engine(dry(&["great_principal_8"]), 48_000.0);
    on(&mut e, Great, 60);
    on(&mut e, Great, 36);
    render(&mut e, 24_000);
    off(&mut e, Great, 36);
    render(&mut e, 30 * 48_000);
    assert_eq!(e.subnormals(), 0);
}
