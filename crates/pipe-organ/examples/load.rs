//! Measures the organ engine's CPU load on this machine: single thread, stated workloads.
//!
//!     cargo run --release -p instruments-pipe-organ --example load

use std::time::Instant;

use instruments_dsp::{Event, Processor};
use instruments_pipe_organ::{
    PipeOrganEngine, dsp::Settings, keys::Division, model::model, params::STOPS,
};

const RATE: f64 = 48_000.0;
const BUFFER: usize = 128;
const SECONDS: usize = 8;

fn main() {
    let default = Settings::default();
    let tutti = Settings {
        stops: [true; STOPS.len()],
        couplers: [true; 3],
        ..default
    };
    let dry = |s: Settings| Settings { room: false, ..s };
    println!("48 kHz, buffer {BUFFER}, one thread, {SECONDS} s each");
    println!("workload                    pipes  mean %  worst buffer %  late  peak dBFS");
    for (name, settings, manual, pedal) in [
        ("default, 1 key", default, 1, 0),
        ("default, 4 + 1 keys", default, 4, 1),
        ("default, 4 + 1 keys, dry", dry(default), 4, 1),
        ("tutti, 6 + 1 keys", tutti, 6, 1),
        ("tutti, 10 + 2 keys", tutti, 10, 2),
        ("tutti, 10 + 2 keys, dry", dry(tutti), 10, 2),
    ] {
        let mut engine = PipeOrganEngine::new(model().unwrap(), settings);
        engine.activate(RATE).unwrap();
        for i in 0..manual {
            let key = Division::Great.code(8 + 4 * i).unwrap();
            engine.event(Event::NoteOn { key, velocity: 0.7 });
        }
        for i in 0..pedal {
            let key = Division::Pedal.code(12 * i).unwrap();
            engine.event(Event::NoteOn { key, velocity: 0.7 });
        }
        let (mut left, mut right) = ([0.0; BUFFER], [0.0; BUFFER]);
        let budget = BUFFER as f64 / RATE;
        let blocks = SECONDS * RATE as usize / BUFFER;
        let (mut total, mut worst, mut late, mut peak) = (0.0, 0.0f64, 0, 0.0f32);
        for _ in 0..blocks {
            let start = Instant::now();
            engine.render(&mut left, &mut right);
            let load = start.elapsed().as_secs_f64() / budget;
            total += load;
            worst = worst.max(load);
            late += usize::from(load > 1.0);
            peak = left.iter().chain(&right).fold(peak, |m, x| m.max(x.abs()));
        }
        println!(
            "{name:<26} {:>6} {:>7.2} {:>15.1} {late:>5} {:>10.1}",
            engine.sounding_pipes(),
            100.0 * total / blocks as f64,
            100.0 * worst,
            20.0 * peak.log10()
        );
    }
}
