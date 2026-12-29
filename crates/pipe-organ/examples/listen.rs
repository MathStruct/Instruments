//! Renders a tour of the registrations as 16-bit WAV at 48 kHz, to listen to:
//!
//!     cargo run --release -p instruments-pipe-organ --example listen -- OUT.wav
//!
//! With `single DIR` it writes the stops O-007 asks about, one file each and without the room:
//! single notes from C2 to C4, then a detached line.
//!
//! The music is a plain chorale phrase written for this file.

use instruments_dsp::{Event, Processor, db_to_gain};
use instruments_pipe_organ::{
    PipeOrganEngine, dsp::Settings, keys::Division, model::model, params::STOPS,
};

const RATE: f64 = 48_000.0;

/// Beats, soprano, alto and tenor, bass (MIDI).
const PHRASE: &[(f64, u8, [u8; 2], u8)] = &[
    (1.0, 67, [62, 59], 43),
    (1.0, 71, [62, 55], 43),
    (1.0, 69, [62, 54], 50),
    (1.0, 71, [62, 55], 47),
    (1.0, 72, [64, 55], 48),
    (1.0, 74, [62, 59], 43),
    (1.0, 69, [60, 54], 50),
    (2.0, 67, [59, 55], 43),
];

fn stops(names: &[&str]) -> [bool; STOPS.len()] {
    for name in names {
        assert!(STOPS.iter().any(|stop| stop.rank == *name), "{name}");
    }
    std::array::from_fn(|i| names.contains(&STOPS[i].rank))
}

/// One stop alone and dry, its lowest two octaves in fifths and fourths, then quick short notes.
fn single(dir: &std::path::Path) {
    const LONG: [u8; 7] = [36, 43, 48, 52, 55, 60, 48];
    const SHORT: [u8; 13] = [36, 40, 43, 48, 43, 40, 36, 48, 52, 55, 60, 55, 48];
    let stops_asked = [
        ("principal-8", "great_principal_8", Division::Great),
        ("salicional-8", "swell_salicional_8", Division::Swell),
        ("flute-8", "swell_flute_8", Division::Swell),
        ("subbass-16", "pedal_subbass_16", Division::Pedal),
    ];
    std::fs::create_dir_all(dir).unwrap();
    for (name, stop, division) in stops_asked {
        let settings = Settings {
            stops: stops(&[stop]),
            room: false,
            ..Settings::default()
        };
        let mut engine = PipeOrganEngine::new(model().unwrap(), settings);
        engine.activate(RATE).unwrap();
        engine.reset();
        let (mut left, mut right) = (Vec::new(), Vec::new());
        let long = LONG.map(|note| (note, 1.6, 0.4));
        let short = SHORT.map(|note| (note, 0.22, 0.08));
        for (note, sounding, silent) in long.into_iter().chain(short) {
            let key = division.code(usize::from(note - 36)).unwrap();
            for (event, seconds) in [
                (Event::NoteOn { key, velocity: 0.7 }, sounding),
                (Event::NoteOff { key }, silent),
            ] {
                engine.event(event);
                let start = left.len();
                let end = start + (seconds * RATE) as usize;
                left.resize(end, 0.0f32);
                right.resize(end, 0.0f32);
                engine.render(&mut left[start..], &mut right[start..]);
            }
        }
        // Every file equally loud at its peak; only the tone is compared.
        let peak = left
            .iter()
            .chain(&right)
            .fold(0.0f32, |m, x| m.max(x.abs()));
        for x in left.iter_mut().chain(&mut right) {
            *x *= 0.5 / peak;
        }
        write_wav(&dir.join(format!("{name}.wav")), &left, &right);
    }
}

fn write_wav(out: &std::path::Path, left: &[f32], right: &[f32]) {
    let mut wav = Vec::new();
    let bytes = left.len() as u32 * 4;
    wav.extend(b"RIFF");
    wav.extend((bytes + 36).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wav.extend((RATE as u32).to_le_bytes());
    wav.extend((RATE as u32 * 4).to_le_bytes());
    wav.extend(b"\x04\0\x10\0data");
    wav.extend(bytes.to_le_bytes());
    for x in left.iter().zip(right).flat_map(|(l, r)| [l, r]) {
        wav.extend(((x.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
    }
    std::fs::write(out, wav).unwrap();
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().expect("usage: listen OUT.wav | single DIR");
    if out == "single" {
        return single(args.next().expect("usage: listen single DIR").as_ref());
    }
    let default = Settings::default();
    let great = Division::Great;
    let swell = Division::Swell;
    let sections: [(&str, Division, Settings, f64); 6] = [
        (
            "Principal 8', Subbass 16'",
            great,
            Settings {
                stops: stops(&["great_principal_8", "pedal_subbass_16"]),
                ..default
            },
            0.6,
        ),
        (
            "Flutes 8' and 4', tremulant",
            swell,
            Settings {
                stops: stops(&["swell_flute_8", "swell_flute_4", "pedal_subbass_16"]),
                tremulant: true,
                ..default
            },
            0.7,
        ),
        (
            "Salicional and Voix celeste, box half closed",
            swell,
            Settings {
                stops: stops(&["swell_salicional_8", "swell_celeste_8", "pedal_subbass_16"]),
                expression: 0.5,
                ..default
            },
            0.75,
        ),
        (
            "Oboe 8'",
            swell,
            Settings {
                stops: stops(&["swell_oboe_8", "pedal_subbass_16"]),
                ..default
            },
            0.65,
        ),
        (
            "Plenum: principals 8' to Mixture",
            great,
            Settings {
                stops: stops(&[
                    "great_principal_8",
                    "great_octave_4",
                    "great_quint_2_2_3",
                    "great_superoctave_2",
                    "great_mixture_3",
                    "pedal_subbass_16",
                    "pedal_octave_8",
                ]),
                ..default
            },
            0.6,
        ),
        (
            "Tutti with couplers",
            great,
            Settings {
                stops: [true; STOPS.len()],
                couplers: [true; 3],
                ..default
            },
            0.65,
        ),
    ];
    let mut engine = PipeOrganEngine::new(model().unwrap(), sections[0].2);
    engine.activate(RATE).unwrap();
    engine.event(Event::Gain(db_to_gain(-6.0)));
    engine.reset();
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut play = |engine: &mut PipeOrganEngine, seconds: f64| {
        let start = left.len();
        let frames = start + (seconds * RATE) as usize;
        left.resize(frames, 0.0f32);
        right.resize(frames, 0.0f32);
        engine.render(&mut left[start..], &mut right[start..]);
        frames as f64 / RATE
    };
    let mut now = 0.0;
    for (name, manual, settings, beat) in sections {
        engine.set(&settings);
        println!("{:>2}:{:02} {name}", now as u32 / 60, now as u32 % 60);
        for &(beats, soprano, inner, bass) in PHRASE {
            let code = |division: Division, note: u8| division.code(usize::from(note - 36));
            let keys = [
                code(manual, soprano),
                code(manual, inner[0]),
                code(manual, inner[1]),
                code(Division::Pedal, bass),
            ]
            .map(|key| key.expect("in the compass"));
            for key in keys {
                engine.event(Event::NoteOn { key, velocity: 0.7 });
            }
            play(&mut engine, beats * beat * 0.93);
            for key in keys {
                engine.event(Event::NoteOff { key });
            }
            play(&mut engine, beats * beat * 0.07);
        }
        now = play(&mut engine, 2.2);
    }
    let peak = left
        .iter()
        .chain(&right)
        .fold(0.0f32, |m, x| m.max(x.abs()));
    println!("peak {:.1} dBFS at -6 dB gain", 20.0 * peak.log10());
    write_wav(out.as_ref(), &left, &right);
}
