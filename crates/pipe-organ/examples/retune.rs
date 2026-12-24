//! What a moving MTS-ESP master costs: every block retunes all sounding pipes.
//!
//!     cargo run --release -p instruments-pipe-organ --example retune

use std::time::Instant;

use instruments_dsp::{Event, Processor};
use instruments_pipe_organ::{
    PipeOrganEngine, dsp::Settings, keys::Division, model::model, params::STOPS,
};

const RATE: f64 = 48_000.0;
const BUFFER: usize = 128;

fn main() {
    let tutti = Settings {
        stops: [true; STOPS.len()],
        couplers: [true; 3],
        ..Settings::default()
    };
    let mut engine = PipeOrganEngine::new(model().unwrap(), tutti);
    engine.activate(RATE).unwrap();
    for i in 0..10 {
        let key = Division::Great.code(8 + 4 * i).unwrap();
        engine.event(Event::NoteOn { key, velocity: 0.7 });
    }
    let (mut left, mut right) = ([0.0; BUFFER], [0.0; BUFFER]);
    let budget = BUFFER as f64 / RATE;
    let blocks = 3 * RATE as usize / BUFFER;
    let (mut total, mut worst) = (0.0, 0.0f64);
    for block in 0..blocks {
        let cents = 30.0 * (block as f64 / 40.0).sin();
        let settings = Settings {
            notes: [(cents / 1200.0).exp2(); 56],
            ..tutti
        };
        let start = Instant::now();
        engine.set(&settings);
        let load = start.elapsed().as_secs_f64() / budget;
        total += load;
        worst = worst.max(load);
        engine.render(&mut left, &mut right);
    }
    println!(
        "{} pipes retuned in every block: mean {:.2} %, worst {:.1} % of the buffer",
        engine.sounding_pipes(),
        100.0 * total / blocks as f64,
        100.0 * worst
    );
}
