//! Prints the alias tables of E-006: per key and method, the largest swing that stays clean.

use pickup_map::maps::Family;
use pickup_map::spectrum::{Case, METHODS, measure};

const LIMIT_DB: f64 = -60.0;
const SWINGS: [f64; 9] = [0.1, 0.2, 0.3, 0.5, 0.7, 1.0, 2.0, 4.0, 10.0];

/// Worst alias per method over rest positions and three neighbouring keys.
fn worst(case: Case) -> [f64; METHODS.len()] {
    let mut most = [f64::MIN; METHODS.len()];
    for rest in [0.0, 0.5, 1.0] {
        for semitones in [0.0, -1.0, -2.0] {
            let f1 = case.f1 * 2f64.powf(semitones / 12.0);
            let case = Case { rest, f1, ..case };
            let r = case.reference();
            for (most, m) in most.iter_mut().zip(METHODS) {
                *most = most.max(measure(&case, &r, m).alias_db);
            }
        }
    }
    most
}

fn row(case: Case) -> String {
    let all = SWINGS.map(|swing| worst(Case { swing, ..case }));
    let at_one = all[SWINGS.iter().position(|&s| s == 1.0).unwrap()];
    let mut line = format!("| {} | {} | {} |", case.fs, case.f1, case.upper);
    for m in 0..METHODS.len() {
        let clean = (0..SWINGS.len())
            .take_while(|&i| all[i][m] <= LIMIT_DB)
            .last();
        let clean = clean.map_or("none".into(), |i| SWINGS[i].to_string());
        line += &format!(" {clean} ({:.0}) |", at_one[m]);
    }
    line
}

fn main() {
    println!("Largest swing (peak, in bell widths) with aliases at most {LIMIT_DB} dB of the");
    println!("signal at rest positions 0, 0.5 and 1, for the key and the two below it;");
    println!("in brackets the alias at a swing of 1. ADAA: only bins between the true lines.");
    for family in [Family::Algebraic, Family::Lorentz] {
        println!("\n{family:?}\n\n| Rate | Fundamental | Upper mode | {METHODS:?}");
        let cases = [44_100.0, 48_000.0, 88_200.0, 96_000.0].map(|fs| {
            std::thread::spawn(move || {
                let mut rows = vec![];
                for f1 in [440.0, 1318.5, 1661.2, 2637.0] {
                    for upper in [0.0, 0.01, 0.1] {
                        rows.push(row(Case {
                            fs,
                            f1,
                            swing: 1.0,
                            rest: 0.0,
                            upper,
                            family,
                        }));
                    }
                }
                rows.join("\n")
            })
        });
        for rows in cases {
            println!("{}", rows.join().unwrap());
        }
    }
}
