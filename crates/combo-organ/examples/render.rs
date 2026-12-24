//! Listening pieces and a speed measurement:
//! `cargo run --release -p instruments-combo-organ --example render -- <directory> [name=value]…`.
//!
//! `name=value` changes a setting for all pieces; `list` prints all settings with their ranges.
//! The music is written here for this purpose; the output is 24-bit WAV at 48 kHz.

use instruments_combo_organ::{ComboOrgan, Event, Model, Setting, Tab};
use std::{env, fs, path::Path, time::Instant};

const SR: u32 = 48_000;

#[derive(Default)]
struct Score(Vec<(f64, Event)>);

impl Score {
    fn at(&mut self, t: f64, event: Event) -> &mut Self {
        self.0.push((t, event));
        self
    }

    /// `note` in MIDI numbers at 8′: the manual reaches from 48 to 96.
    fn note(&mut self, note: u8, t: f64, length: f64) -> &mut Self {
        let key = note - 48;
        self.at(t, Event::KeyDown { key, speed: 0.7 })
            .at(t + length, Event::KeyUp { key })
    }

    fn chord(&mut self, notes: &[u8], t: f64, length: f64) -> &mut Self {
        for &n in notes {
            self.note(n, t, length);
        }
        self
    }

    fn bass(&mut self, key: u8, t: f64, length: f64) -> &mut Self {
        self.at(t, Event::BassDown { key })
            .at(t + length, Event::BassUp { key })
    }

    fn drawbars(&mut self, t: f64, steps: [u8; 6]) -> &mut Self {
        for (index, step) in (0..).zip(steps) {
            self.at(t, Event::Drawbar { index, step });
        }
        self
    }

    fn tabs(&mut self, t: f64, down: &[Tab]) -> &mut Self {
        for tab in Tab::ALL {
            let down = down.contains(&tab);
            self.at(t, Event::Tab { tab, down });
        }
        self
    }

    fn render(mut self, name: &str, dir: &Path, model: Model, length: f64, set: &[Event]) {
        self.0.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut organ = ComboOrgan::new(model, f64::from(SR), 1);
        set.iter().for_each(|&e| organ.event(e));
        organ.reset();
        let mut out = vec![0.0f32; (length * f64::from(SR)) as usize];
        let mut right = out.clone();
        let start = Instant::now();
        let mut from = 0;
        for (t, event) in self.0 {
            let to = ((t * f64::from(SR)) as usize).min(out.len());
            organ.render(&mut out[from..to], &mut right[from..to]);
            organ.event(event);
            from = to;
        }
        let n = out.len();
        organ.render(&mut out[from..n], &mut right[from..n]);
        let took = start.elapsed().as_secs_f64();
        let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        let part = 100.0 * took / length;
        println!("{name}: {length} s in {took:.2} s ({part:.1} % of one core), peak {peak:.2}");
        wav(&dir.join(format!("{name}.wav")), &out);
    }
}

fn wav(path: &Path, x: &[f32]) {
    let bytes = 3 * x.len() as u32;
    let mut f = Vec::with_capacity(44 + bytes as usize);
    f.extend(b"RIFF");
    f.extend((36 + bytes).to_le_bytes());
    f.extend(b"WAVEfmt ");
    f.extend(16u32.to_le_bytes());
    f.extend([1u8, 0, 1, 0]);
    f.extend(SR.to_le_bytes());
    f.extend((3 * SR).to_le_bytes());
    f.extend([3u8, 0, 24, 0]);
    f.extend(b"data");
    f.extend(bytes.to_le_bytes());
    for s in x {
        let v = (f64::from(s.clamp(-1.0, 1.0)) * 8_388_607.0).round() as i32;
        f.extend(&v.to_le_bytes()[..3]);
    }
    fs::write(path, f).expect("write the WAV file");
}

/// A riff of off-beat chords in A minor with a melody over it, `bars` of 1.8 s from `t`.
fn riff(s: &mut Score, t: f64, bars: usize) {
    const CHORDS: [[u8; 3]; 4] = [[57, 60, 64], [57, 62, 65], [55, 59, 64], [55, 60, 64]];
    const TUNE: [&[(u8, f64, f64)]; 4] = [
        &[
            (76, 0.0, 0.4),
            (74, 0.45, 0.2),
            (72, 0.675, 0.4),
            (69, 1.125, 0.6),
        ],
        &[(74, 0.0, 0.2), (77, 0.225, 0.6), (74, 0.9, 0.8)],
        &[(71, 0.0, 0.4), (74, 0.45, 0.4), (76, 0.9, 0.8)],
        &[(72, 0.0, 0.2), (74, 0.225, 0.2), (76, 0.45, 1.2)],
    ];
    for bar in 0..bars {
        let t = t + 1.8 * bar as f64;
        for k in 0..4 {
            s.chord(&CHORDS[bar % 4], t + 0.225 + 0.45 * f64::from(k), 0.13);
        }
        for &(note, at, length) in TUNE[bar % 4] {
            s.note(note, t + at, length);
        }
    }
}

fn drawbars(dir: &Path, set: &[Event]) {
    let mut s = Score::default();
    // The colours one by one, then a riff with vibrato and a slow close.
    let phrase = [(57, 0.0), (60, 0.25), (64, 0.5), (69, 0.75)];
    for (k, steps) in [
        [0, 8, 0, 0, 8, 0],
        [0, 8, 0, 0, 0, 8],
        [8, 0, 0, 8, 8, 0],
        [8, 8, 8, 8, 8, 8],
    ]
    .into_iter()
    .enumerate()
    {
        let t = 2.0 * k as f64;
        s.drawbars(t, steps);
        for (note, at) in phrase {
            s.note(note, t + at, 1.7 - at);
        }
    }
    s.drawbars(8.0, [8, 6, 8, 8, 8, 5])
        .at(8.0, Event::Vibrato(true));
    riff(&mut s, 8.0, 4);
    s.chord(&[57, 60, 64, 69, 76], 15.3, 2.2);
    s.render("drawbars", dir, Model::Drawbars, 18.0, set);
}

fn tabs(dir: &Path, set: &[Event]) {
    use Tab::*;
    let mut s = Score::default();
    let voices: [&[Tab]; 6] = [
        &[Flute8],
        &[Oboe8],
        &[Trumpet8],
        &[Strings8],
        &[Bass16, Flute4],
        &[
            Bass16, Strings16, Flute8, Oboe8, Trumpet8, Strings8, Flute4, Piccolo4, Strings4,
        ],
    ];
    for (k, voice) in voices.into_iter().enumerate() {
        let t = 2.0 * k as f64;
        s.tabs(t, voice);
        for (n, note) in [57, 60, 64, 69].into_iter().enumerate() {
            let at = 0.25 * n as f64;
            s.note(note, t + at, 1.7 - at);
        }
    }
    s.tabs(12.0, &[Bass16, Flute8, Trumpet8, Strings4]);
    s.at(12.0, Event::Vibrato(true))
        .at(12.0, Event::VibratoFast(true));
    riff(&mut s, 12.0, 4);
    for (bar, key) in [9, 2, 4, 0].into_iter().enumerate() {
        for k in 0..4 {
            s.bass(key, 12.0 + 1.8 * bar as f64 + 0.45 * f64::from(k), 0.35);
        }
    }
    // The booster with the knee lever going up and down.
    s.tabs(19.4, &[Booster, Booster16, Booster8, Booster4]);
    s.chord(&[57, 60, 64, 69], 19.5, 4.0);
    for k in 0..400 {
        let t = 0.01 * f64::from(k);
        let x = 0.5 - 0.5 * (std::f64::consts::TAU * t / 2.0).cos();
        s.at(19.5 + t, Event::Knee(x as f32));
    }
    s.render("tabs", dir, Model::Tabs, 24.0, set);
}

/// The riff four times: the organ alone with its springs, through the guitar amplifier played
/// softly, turned up, and turned up with the springs; then a short chord to hear them ring.
fn amplified(dir: &Path, model: Model, set: &[Event]) {
    let mut s = Score::default();
    s.drawbars(0.0, [8, 6, 8, 8, 8, 5])
        .tabs(
            0.0,
            &[Tab::Bass16, Tab::Flute8, Tab::Trumpet8, Tab::Strings4],
        )
        .at(0.0, Event::Vibrato(true))
        .at(0.0, Event::Reverb(true))
        .at(0.0, Event::ReverbLong(true))
        .at(0.0, Event::ReverbDepth(0.7));
    for part in 0..4 {
        riff(&mut s, 4.2 * f64::from(part), 2);
    }
    s.at(4.1, Event::Reverb(false))
        .at(4.1, Event::Amp(true))
        .at(4.1, Event::AmpNormal(0.3))
        .at(4.1, Event::AmpBrilliant(0.15))
        .at(4.1, Event::Gain(2.5));
    s.at(8.3, Event::AmpNormal(0.7))
        .at(8.3, Event::AmpBrilliant(0.5))
        .at(8.3, Event::Gain(0.8));
    s.at(12.5, Event::Reverb(true));
    s.chord(&[57, 60, 64, 69], 16.8, 0.15);
    let name = match model {
        Model::Drawbars => "drawbars-amp",
        Model::Tabs => "tabs-amp",
    };
    s.render(name, dir, model, 20.0, set);
}

fn speed(model: Model) {
    let mut organ = ComboOrgan::new(model, f64::from(SR), 1);
    for tab in Tab::ALL {
        organ.event(Event::Tab {
            tab,
            down: !matches!(tab, Tab::Booster),
        });
    }
    for event in [Event::Vibrato(true), Event::Reverb(true), Event::Amp(true)] {
        organ.event(event);
    }
    let (mut l, mut r) = ([0.0; 64], [0.0; 64]);
    let block = 64.0 / f64::from(SR);
    let mut time = |organ: &mut ComboOrgan| {
        let start = Instant::now();
        organ.render(&mut l, &mut r);
        100.0 * start.elapsed().as_secs_f64() / block
    };
    time(&mut organ);
    for key in 0..49 {
        organ.event(Event::KeyDown { key, speed: 1.0 });
        organ.event(Event::BassDown { key });
    }
    let strike = time(&mut organ);
    let mut parts: Vec<f64> = (0..8000).map(|_| time(&mut organ)).collect();
    parts.sort_by(f64::total_cmp);
    organ.event(Event::AmpTreble(0.7));
    organ.event(Event::Reverb(false));
    organ.event(Event::Drawbar { index: 0, step: 3 });
    organ.event(Event::Tab {
        tab: Tab::Oboe8,
        down: false,
    });
    let change = time(&mut organ);
    println!(
        "{model:?}, all keys, reverberation, amplifier, 64 samples: median {:.1} %, 99.9th percentile {:.1} %, strike \
         {strike:.1} %, change of voice {change:.1} % of the block's time",
        parts[parts.len() / 2],
        parts[parts.len() * 999 / 1000],
    );
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let dir = args.first().map_or("target/combo-organ", String::as_str);
    if dir == "list" {
        for s in Setting::ALL {
            let (from, to) = s.range();
            println!("{} {from} to {to}, default {}", s.name(), s.default_value());
        }
        return;
    }
    let set: Vec<Event> = args[1.min(args.len())..]
        .iter()
        .map(|arg| {
            let parsed = arg.split_once('=').and_then(|(name, value)| {
                Some(Event::Set(Setting::from_name(name)?, value.parse().ok()?))
            });
            parsed.unwrap_or_else(|| panic!("not a setting: {arg} (see `list`)"))
        })
        .collect();
    let dir = Path::new(dir);
    fs::create_dir_all(dir).expect("create the directory");
    drawbars(dir, &set);
    tabs(dir, &set);
    for model in [Model::Drawbars, Model::Tabs] {
        amplified(dir, model, &set);
        speed(model);
    }
}
