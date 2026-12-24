//! Listening pieces and a speed measurement:
//! `cargo run --release -p instruments-tonewheel-organ --example render -- <directory> [name=value]…`.
//!
//! `name=value` changes a setting for all pieces, for example `tone=0.5 bounce=2`; `list` prints
//! all settings with their ranges.
//!
//! The music is written here for this purpose; the output is 24-bit WAV at 48 kHz.

use instruments_tonewheel_organ::{Event, Manual, Preset, Setting, Speed, TonewheelOrgan, Vibrato};
use std::{env, fs, path::PathBuf, sync::OnceLock, time::Instant};

const SR: u32 = 48_000;

/// What the command line changes.
static SETTINGS: OnceLock<Vec<(Setting, f32)>> = OnceLock::new();

fn organ(seed: u64) -> TonewheelOrgan {
    let mut h = TonewheelOrgan::new(f64::from(SR), seed);
    for &(setting, value) in SETTINGS.get().into_iter().flatten() {
        h.event(Event::Set(setting, value));
    }
    h.reset();
    h
}

fn parse(arg: &str) -> Option<(Setting, f32)> {
    let (name, value) = arg.split_once('=')?;
    let value = value.parse().ok().filter(|x: &f32| x.is_finite())?;
    Some((Setting::from_name(name)?, value))
}

/// Events in seconds, kept in the order they are given for equal times.
#[derive(Default)]
struct Score(Vec<(f64, Event)>);

impl Score {
    fn at(&mut self, t: f64, event: Event) -> &mut Self {
        self.0.push((t, event));
        self
    }

    /// Notes are MIDI numbers at 8′: the manuals reach from 36 to 96.
    fn note(&mut self, manual: Manual, note: u8, t: f64, length: f64) -> &mut Self {
        let key = note - 36;
        self.at(
            t,
            Event::KeyDown {
                manual,
                key,
                speed: 0.7,
            },
        );
        self.at(t + length, Event::KeyUp { manual, key })
    }

    fn chord(&mut self, manual: Manual, notes: &[u8], t: f64, length: f64) -> &mut Self {
        for (k, &n) in notes.iter().enumerate() {
            self.note(manual, n, t + 0.006 * k as f64, length);
        }
        self
    }

    /// A pedal by MIDI number: 24 to 48.
    fn pedal(&mut self, note: u8, t: f64, length: f64) -> &mut Self {
        self.at(t, Event::PedalDown { key: note - 24 });
        self.at(t + length, Event::PedalUp { key: note - 24 })
    }

    fn bars(&mut self, manual: Manual, t: f64, digits: &str) -> &mut Self {
        for (index, c) in digits.chars().enumerate() {
            let position = c.to_digit(10).expect("a digit") as f32;
            self.at(
                t,
                Event::Drawbar {
                    manual,
                    index: index as u8,
                    position,
                },
            );
        }
        self
    }

    fn play(&mut self, seconds: f64) -> [Vec<f32>; 2] {
        self.0.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut h = organ(1955);
        let len = (seconds * f64::from(SR)) as usize;
        let mut out = [vec![0.0; len], vec![0.0; len]];
        let mut at = 0;
        let [l, r] = &mut out;
        for (t, event) in &self.0 {
            let to = ((t * f64::from(SR)) as usize).min(len);
            h.render(&mut l[at..to], &mut r[at..to]);
            h.event(*event);
            at = to;
        }
        h.render(&mut l[at..], &mut r[at..]);
        out
    }
}

/// Jazz registration with percussion: a line, legato and detached, over a walking bass.
fn jazz() -> [Vec<f32>; 2] {
    let mut s = Score::default();
    s.bars(Manual::Upper, 0.0, "888000000")
        .bars(Manual::Lower, 0.0, "808000000")
        .at(
            0.0,
            Event::Percussion {
                on: true,
                soft: true,
                fast: true,
                third: true,
            },
        )
        .at(0.0, Event::Vibrato(Vibrato::C3))
        .at(
            0.0,
            Event::VibratoOn {
                manual: Manual::Upper,
                on: true,
            },
        )
        .at(0.0, Event::Expression(0.8))
        .at(0.0, Event::Drive(0.35));
    let beat = 60.0 / 132.0;
    let bass = [
        36, 40, 43, 45, 46, 45, 43, 40, 41, 45, 48, 50, 51, 50, 48, 45,
    ];
    for (k, n) in bass.iter().chain(&bass).enumerate() {
        s.note(Manual::Lower, *n, k as f64 * beat, beat * 0.92);
    }
    // (beat, note, length in beats)
    let line = [
        (0.0, 67, 0.6),
        (0.67, 70, 0.3),
        (1.0, 72, 0.6),
        (1.67, 75, 0.3),
        (2.0, 76, 0.7),
        (2.67, 72, 0.3),
        (3.0, 67, 0.9),
        (4.67, 70, 0.3),
        (5.0, 72, 0.3),
        (5.67, 70, 0.3),
        (6.0, 67, 0.6),
        (6.67, 64, 0.3),
        (7.0, 60, 0.8),
        (8.0, 65, 0.7),
        (8.67, 69, 0.35),
        (9.0, 72, 0.7),
        (9.67, 75, 0.35),
        (10.0, 77, 0.7),
        (10.67, 75, 0.35),
        (11.0, 72, 0.7),
        (12.67, 72, 0.35),
        (13.0, 74, 0.7),
        (13.67, 75, 0.35),
        (14.0, 74, 0.7),
        (14.67, 72, 0.35),
        (15.0, 69, 0.9),
    ];
    for (b, n, d) in line {
        s.note(Manual::Upper, n, b * beat, d * beat);
    }
    for (k, chord) in [[64, 70, 74], [64, 69, 74], [63, 69, 72], [63, 67, 74]]
        .iter()
        .enumerate()
    {
        let t = (16.0 + 4.0 * k as f64) * beat;
        s.chord(Manual::Upper, chord, t, beat * 0.4);
        s.chord(Manual::Upper, chord, t + 1.67 * beat, beat * 1.6);
    }
    s.play(33.0 * beat + 1.0)
}

/// Full organ, the rotary speaker from slow to fast and back, and the preamp driven harder.
fn gospel() -> [Vec<f32>; 2] {
    let mut s = Score::default();
    s.bars(Manual::Upper, 0.0, "888888888")
        .bars(Manual::Lower, 0.0, "838000000")
        .at(
            0.0,
            Event::PedalDrawbar {
                index: 0,
                position: 8.0,
            },
        )
        .at(
            0.0,
            Event::PedalDrawbar {
                index: 1,
                position: 5.0,
            },
        )
        .at(0.0, Event::Vibrato(Vibrato::C3))
        .at(
            0.0,
            Event::VibratoOn {
                manual: Manual::Upper,
                on: true,
            },
        )
        .at(0.0, Event::Drive(0.45));
    let chords: [(&[u8], u8); 6] = [
        (&[60, 65, 69, 72], 29),
        (&[60, 65, 68, 74], 34),
        (&[60, 64, 67, 72], 36),
        (&[62, 65, 70, 74], 34),
        (&[60, 65, 69, 77], 29),
        (&[60, 65, 69, 72, 77, 81], 29),
    ];
    for (k, (notes, bass)) in chords.iter().enumerate() {
        let t = 2.0 * k as f64;
        s.chord(Manual::Upper, notes, t, 1.93);
        s.pedal(*bass, t, 1.8);
        s.at(t, Event::Expression(0.45 + 0.11 * k as f32));
    }
    s.at(4.0, Event::RotarySpeed(Speed::Fast));
    s.at(10.0, Event::RotarySpeed(Speed::Slow));
    s.play(14.0)
}

/// One stage after another on the same chord.
fn stages() -> [Vec<f32>; 2] {
    let mut s = Score::default();
    s.at(0.0, Event::RotaryOn(false)).at(0.0, Event::Drive(0.1));
    let chord = [55, 60, 64, 67];
    let step = 2.5;
    for k in 0..7 {
        s.chord(Manual::Upper, &chord, step * f64::from(k), step - 0.4);
    }
    let on = |on| Event::VibratoOn {
        manual: Manual::Upper,
        on,
    };
    s.bars(Manual::Upper, 0.0, "008000000");
    s.bars(Manual::Upper, step - 0.2, "888800000");
    s.at(2.0 * step - 0.2, Event::Vibrato(Vibrato::V3))
        .at(2.0 * step - 0.2, on(true));
    s.at(3.0 * step - 0.2, Event::Vibrato(Vibrato::C3));
    s.at(4.0 * step - 0.2, on(false))
        .at(4.0 * step - 0.2, Event::RotaryOn(true));
    s.at(5.0 * step - 0.2, Event::RotarySpeed(Speed::Fast));
    s.at(6.0 * step - 0.2, Event::Drive(0.8));
    s.play(7.0 * step + 0.5)
}

/// Preset keys one after another, a riff on worn contacts, and the motor off and on.
fn console() -> [Vec<f32>; 2] {
    let mut s = Score::default();
    let preset = |preset| Event::Preset {
        manual: Manual::Upper,
        preset,
    };
    s.bars(Manual::Upper, 0.0, "888000000");
    // Stopped flute, French horn, trumpet, full swell.
    for (k, key) in [0, 2, 7, 8].into_iter().enumerate() {
        let t = 1.5 * k as f64;
        s.at(t, preset(Preset::Fixed(key)));
        s.chord(Manual::Upper, &[60, 64, 67], t + 0.1, 1.2);
    }
    s.at(6.0, preset(Preset::Drawbars));
    for (start, wear) in [(6.0, 0.0), (9.0, 2.0)] {
        s.at(start, Event::Set(Setting::ContactWear, wear));
        for (k, note) in [60, 63, 65, 66, 67, 70, 72, 70, 67, 66, 65, 63]
            .into_iter()
            .enumerate()
        {
            s.note(Manual::Upper, note, start + 0.2 * k as f64, 0.17);
        }
    }
    s.at(12.0, Event::Set(Setting::ContactWear, 0.0));
    s.chord(Manual::Upper, &[60, 64, 67, 72], 12.0, 14.0);
    s.at(13.5, Event::Motor(false));
    s.at(16.5, Event::Motor(true));
    s.play(26.5)
}

fn wav(out: &[Vec<f32>; 2], gain: f32) -> Vec<u8> {
    let data = (out[0].len() * 6) as u32;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend(b"RIFF");
    b.extend((data + 36).to_le_bytes());
    b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    b.extend(SR.to_le_bytes());
    b.extend((SR * 6).to_le_bytes());
    b.extend(b"\x06\0\x18\0data");
    b.extend(data.to_le_bytes());
    for (l, r) in out[0].iter().zip(&out[1]) {
        for x in [l, r] {
            let v = (x * gain * 8_388_607.0)
                .round()
                .clamp(-8_388_607.0, 8_388_607.0) as i32;
            b.extend(&v.to_le_bytes()[..3]);
        }
    }
    b
}

fn main() -> std::io::Result<()> {
    let dir = PathBuf::from(
        env::args()
            .nth(1)
            .unwrap_or("target/tonewheel-organ".into()),
    );
    if dir.as_os_str() == "list" {
        for s in Setting::ALL {
            let (from, to) = s.range();
            println!("{} = {} ({from} to {to})", s.name(), s.default_value());
        }
        return Ok(());
    }
    let settings = env::args().skip(2).map(|arg| {
        parse(&arg).unwrap_or_else(|| panic!("{arg}: not name=value; `list` shows the names"))
    });
    SETTINGS.set(settings.collect()).expect("set once");
    fs::create_dir_all(&dir)?;
    for (name, piece) in [
        ("stages", stages as fn() -> [Vec<f32>; 2]),
        ("jazz", jazz),
        ("gospel", gospel),
        ("console", console),
    ] {
        let start = Instant::now();
        let out = piece();
        let took = start.elapsed().as_secs_f64();
        let seconds = out[0].len() as f64 / f64::from(SR);
        let peak = out.iter().flatten().fold(0.0f32, |m, x| m.max(x.abs()));
        // Written with 1 dB of headroom; the engine's own level is printed.
        fs::write(dir.join(format!("{name}.wav")), wav(&out, 0.89 / peak))?;
        println!(
            "{name}: {seconds:.1} s in {took:.2} s ({:.1} % of one core), peak {peak:.2}",
            100.0 * took / seconds
        );
    }

    // Worst case: every key of both manuals and the pedals, all drawbars, blocks of 64 samples.
    let mut h = organ(1);
    for manual in [Manual::Upper, Manual::Lower] {
        for index in 0..9 {
            h.event(Event::Drawbar {
                manual,
                index,
                position: 8.0,
            });
        }
        h.event(Event::VibratoOn { manual, on: true });
        for key in 0..61 {
            h.event(Event::KeyDown {
                manual,
                key,
                speed: 0.0,
            });
        }
    }
    for key in 0..25 {
        h.event(Event::PedalDown { key });
    }
    let (mut l, mut r) = ([0.0; 64], [0.0; 64]);
    let block = 64.0 / f64::from(SR);
    let mut times: Vec<f64> = (0..15_000)
        .map(|_| {
            let start = Instant::now();
            h.render(&mut l, &mut r);
            start.elapsed().as_secs_f64() / block * 100.0
        })
        .collect();
    let first = times[..8].iter().copied().fold(0.0, f64::max);
    times.sort_by(f64::total_cmp);
    println!(
        "all 147 keys, 64 samples: median {:.1} %, 99.9th percentile {:.1} %, \
         strike of all keys {first:.1} % of the block's time",
        times[times.len() / 2],
        times[times.len() * 999 / 1000],
    );
    Ok(())
}
