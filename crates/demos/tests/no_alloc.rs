//! The renderer's block loop allocates nothing (debug builds: `assert_no_alloc` aborts on any
//! allocation inside the closure), as the plugin's `process`. Its own test binary because of the
//! global allocator.

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use instruments_demos::render::{BLOCK, render_into};
use instruments_demos::{compose, midi};
use instruments_dsp::Processor;
use instruments_piano::PianoEngine;

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: AllocDisabler = AllocDisabler;

#[test]
fn render_loop_does_not_allocate() {
    let rate = 48_000.0;
    let score = midi::read(&compose::boogie(), rate).unwrap();
    let (events, _) = midi::arrange(&score, Some(4.0), rate);
    let mut engine = PianoEngine::new(instruments_piano::model::model().unwrap()).unwrap();
    engine.prepare(rate, BLOCK);
    let len = 5 * 48_000;
    let (mut left, mut right) = (vec![0.0f32; len], vec![0.0f32; len]);
    assert_no_alloc(|| render_into(&mut engine, &events, &mut left, &mut right));
    assert!(left.iter().any(|&x| x != 0.0));
}
