//! What the engine costs on this machine (E-011):
//! `cargo run --release -p instruments-electric-piano --example cost`.
//!
//! Times every block on its own and counts those that took longer than they last. It renders as
//! fast as it can, without an audio device, so a missed deadline here is only a sure sign of one there.

use std::path::Path;
use std::time::Instant;

use instruments_dsp::{Event, Processor};
use instruments_electric_piano::bars::{BarEngine, Quality};
use instruments_electric_piano::model_file::BarModel;

const SECONDS: usize = 20;

fn main() {
    let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/electric-piano");
    println!("{:?}, {SECONDS} s each, one thread", pulp::Arch::new());
    println!(
        "| Piano | Playing | Quality | Rate | Block | Mean share | Slowest block | Late blocks |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- |");
    for name in ["tine-piano", "reed-piano"] {
        let dir = models.join(format!("{name}-published/2026-12-26"));
        let (model, _) = BarModel::load(&dir).unwrap();
        for (rate, block, quality) in [
            (48_000, 64, Quality::High),
            (48_000, 256, Quality::High),
            (96_000, 64, Quality::High),
            (48_000, 256, Quality::Low),
        ] {
            for all in [true, false] {
                let mut e = BarEngine::new(model.clone());
                e.set_quality(quality);
                e.prepare(f64::from(rate), block);
                measure(&mut e, name, rate as usize, block, quality, all);
            }
        }
    }
}

/// `all`: every key struck once a second. Otherwise ten-note chords twice a second. Pedal down.
fn measure(e: &mut BarEngine, name: &str, rate: usize, block: usize, quality: Quality, all: bool) {
    let keys = e.model().manifest.keys;
    let (first, count) = (keys.first_midi, keys.count as u8);
    let (mut left, mut right) = (vec![0.0; block], vec![0.0; block]);
    let mut times = Vec::with_capacity(SECONDS * rate / block + 1);
    e.event(Event::Sustain(1.0));
    let every = if all { rate } else { rate / 2 };
    let (mut next, mut chord) = (0, 0u8);
    for b in 0..SECONDS * rate / block {
        let start = Instant::now();
        if b * block >= next {
            next += every;
            chord = chord.wrapping_add(1);
            for i in 0..if all { count } else { 10 } {
                let place = if all {
                    i
                } else {
                    (chord.wrapping_mul(7) % 12 + 5 * i) % count
                };
                let key = first + place;
                e.event(Event::NoteOff { key });
                e.event(Event::NoteOn { key, velocity: 0.9 });
            }
        }
        e.render(&mut left, &mut right);
        std::hint::black_box((&left, &right));
        times.push(start.elapsed().as_secs_f64());
    }
    let lasts = block as f64 / rate as f64;
    let mean = times.iter().sum::<f64>() / times.len() as f64 / lasts * 100.0;
    let worst = times.iter().fold(0.0_f64, |a, &b| a.max(b));
    let late = times.iter().filter(|t| **t > lasts).count();
    let playing = if all { "all keys" } else { "ten-note chords" };
    println!(
        "| {name} | {playing} | {quality:?} | {rate} | {block} | {mean:.2} % | {:.0} µs of {:.0} | {late} of {} |",
        worst * 1e6,
        lasts * 1e6,
        times.len()
    );
}
