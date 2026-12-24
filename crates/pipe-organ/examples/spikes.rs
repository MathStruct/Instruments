//! Which buffers are heavy because of the engine, not the machine: the same 4 s are rendered
//! several times and each buffer keeps its fastest time.
//!
//!     cargo run --release -p instruments-pipe-organ --example spikes

use std::time::Instant;

use instruments_dsp::{Event, Processor};
use instruments_pipe_organ::{
    PipeOrganEngine, dsp::Settings, keys::Division, model::model, params::STOPS,
};

const RATE: f64 = 48_000.0;
const REPEATS: usize = 7;

fn main() {
    let tutti = Settings {
        stops: [true; STOPS.len()],
        couplers: [true; 3],
        ..Settings::default()
    };
    println!("workload        buffer   mean %    p99 %  worst %  (share of the buffer's time)");
    for (name, room, keys) in [
        ("room alone", true, 0),
        ("tutti, dry", false, 10),
        ("tutti, room", true, 10),
    ] {
        for buffer in [64usize, 128, 256] {
            let blocks = 4 * RATE as usize / buffer;
            let mut best = vec![f64::MAX; blocks];
            for _ in 0..REPEATS {
                let mut engine = PipeOrganEngine::new(model().unwrap(), Settings { room, ..tutti });
                engine.activate(RATE).unwrap();
                // one short note wakes the room
                let first = Division::Great.code(8).unwrap();
                engine.event(Event::NoteOn {
                    key: first,
                    velocity: 0.7,
                });
                for i in 1..keys {
                    let key = Division::Great.code(8 + 4 * i).unwrap();
                    engine.event(Event::NoteOn { key, velocity: 0.7 });
                }
                let (mut left, mut right) = (vec![0.0; buffer], vec![0.0; buffer]);
                for (block, best) in best.iter_mut().enumerate() {
                    if keys == 0 && block == 64 / (buffer / 64) {
                        engine.event(Event::NoteOff { key: first });
                    }
                    let start = Instant::now();
                    engine.render(&mut left, &mut right);
                    *best = best.min(start.elapsed().as_secs_f64());
                }
            }
            // the first half second holds the attack; the lone note has died away after it
            let mut tail: Vec<f64> = best[blocks / 2..]
                .iter()
                .map(|t| 100.0 * t * RATE / buffer as f64)
                .collect();
            tail.sort_by(f64::total_cmp);
            let n = tail.len();
            println!(
                "{name:<14} {buffer:>7} {:>8.2} {:>8.2} {:>8.2}",
                tail.iter().sum::<f64>() / n as f64,
                tail[n * 99 / 100],
                tail[n - 1]
            );
        }
    }
}
