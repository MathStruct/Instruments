//! Offline demo renders (T-040): MIDI files played through `instruments_piano::PianoEngine` with
//! the model the plugin compiles in, as a host would (48 kHz, 64-sample blocks), written as WAV.
//!
//! * [`midi`] reads standard MIDI files into engine events at sample offsets;
//! * [`render`] plays them block by block without allocating;
//! * [`room`] adds the fitted T-076 room to the demo renders;
//! * [`wav`] writes stereo PCM and IEEE float WAV;
//! * [`compose`] writes the demo pieces that are the project's own;
//! * [`SET`] is the demo set in `demos/midi/` (sources and licences in `demos/README.md`).

pub mod compose;
pub mod midi;
pub mod render;
pub mod room;
pub mod wav;

/// The rate the demos are rendered at.
pub const SAMPLE_RATE: u32 = 48_000;
/// Seconds rendered after the last key and the pedal are let go.
pub const TAIL_S: f64 = 4.0;
/// The last part of the tail fades to silence (keys without dampers ring on).
pub const FADE_S: f64 = 1.5;
/// The fixed output gain of every demo, in dB, before each piece's own [`Piece::boost_db`]: the
/// same for all refreshes, so a change of loudness between two refreshes stays audible. Lowered
/// for a piece only if its render would clip.
pub const GAIN_DB: f32 = -6.0;
/// The highest peak allowed after [`GAIN_DB`] and [`Piece::boost_db`]; a piece above it is lowered
/// to it (that piece alone).
pub const CEILING_DBFS: f32 = -1.0;

/// Licence line of the renders made from a MAESTRO performance (ADR-0007 point 5).
pub const MAESTRO: &str =
    "CC BY-NC-SA 4.0: performance from MAESTRO v3.0.0 (Hawthorne et al. 2019)";
/// Licence line of the renders made from a piece written in the repo.
pub const OWN: &str = "CC BY 4.0: written for the demos";

/// A piece of the demo set.
#[derive(Debug, Clone, Copy)]
pub struct Piece {
    /// File stem in `demos/midi/` and of the rendered files.
    pub name: &'static str,
    pub title: &'static str,
    /// Where the render stops, in seconds (the keys are let go there); `None` plays it all.
    pub cut_s: Option<f64>,
    /// Licence of the render and where its MIDI comes from (the piano's own attribution is
    /// added once for the whole listing).
    pub licence: &'static str,
    /// Fixed extra gain of this piece in dB on top of [`GAIN_DB`], the same for every refresh:
    /// lifts the quiet pieces to a peak near −2 dBFS (set from the 2026-12-11 renders).
    pub boost_db: f32,
}

/// The demo set, in the order it is listed.
pub const SET: &[Piece] = &[
    Piece {
        name: "schubert-impromptu-op90-3",
        title: "F. Schubert: Impromptu in G-flat major, Op. 90 No. 3, D. 899",
        cut_s: Some(90.0),
        licence: MAESTRO,
        boost_db: 7.0,
    },
    Piece {
        name: "chopin-nocturne-op27-2",
        title: "F. Chopin: Nocturne in D-flat major, Op. 27 No. 2",
        cut_s: Some(90.0),
        licence: MAESTRO,
        boost_db: 3.0,
    },
    Piece {
        name: "debussy-reflets-dans-leau",
        title: "C. Debussy: Reflets dans l'eau (Images, Book I)",
        cut_s: Some(90.0),
        licence: MAESTRO,
        boost_db: 1.0,
    },
    Piece {
        name: "bach-wtc1-prelude-fugue-a-bwv864",
        title: "J. S. Bach: Prelude and Fugue in A major, BWV 864 (WTC I)",
        cut_s: Some(90.0),
        licence: MAESTRO,
        boost_db: 3.0,
    },
    Piece {
        name: "chopin-etude-op10-4",
        title: "F. Chopin: Étude in C-sharp minor, Op. 10 No. 4",
        cut_s: Some(60.0),
        licence: MAESTRO,
        boost_db: 0.0,
    },
    Piece {
        name: "boogie",
        title: "Boogie in C (written for the demos)",
        cut_s: None,
        licence: OWN,
        boost_db: 0.0,
    },
    Piece {
        name: "ballad",
        title: "Ballad and jazz voicings (written for the demos)",
        cut_s: None,
        licence: OWN,
        boost_db: 5.0,
    },
    Piece {
        name: "test-velocity-register",
        title: "Test: velocity ladder, register A0–C8, repeated notes, pedal",
        cut_s: None,
        licence: OWN,
        boost_db: 0.0,
    },
];

/// Renders a score from silence: its events up to `cut_s` (see [`midi::arrange`]), then
/// [`TAIL_S`] seconds of tail whose last [`FADE_S`] fade out. Returns left and right, before gain.
pub fn render_score<P: instruments_dsp::Processor>(
    processor: &mut P,
    score: &midi::Score,
    cut_s: Option<f64>,
) -> (Vec<f32>, Vec<f32>) {
    let (mut left, mut right) = render_score_unfaded(processor, score, cut_s);
    render::fade_out(&mut left, &mut right, fade_samples());
    (left, right)
}

/// Renders the score and release tail so the caller can place the fade after room processing.
pub fn render_score_unfaded<P: instruments_dsp::Processor>(
    processor: &mut P,
    score: &midi::Score,
    cut_s: Option<f64>,
) -> (Vec<f32>, Vec<f32>) {
    render_score_unfaded_with_latency(processor, score, cut_s, 0)
}

/// Renders the score and release tail, trimming `latency` leading host frames so oversampled
/// Reference renders stay sample-aligned with event times.
pub fn render_score_unfaded_with_latency<P: instruments_dsp::Processor>(
    processor: &mut P,
    score: &midi::Score,
    cut_s: Option<f64>,
    latency: usize,
) -> (Vec<f32>, Vec<f32>) {
    let rate = f64::from(SAMPLE_RATE);
    let (events, stop) = midi::arrange(score, cut_s, rate);
    let len = stop as usize + (TAIL_S * rate) as usize;
    let mut left = vec![0.0f32; len + latency];
    let mut right = vec![0.0f32; len + latency];
    processor.reset();
    render::render_into(processor, &events, &mut left, &mut right);
    if latency > 0 {
        left.drain(..latency);
        right.drain(..latency);
    }
    (left, right)
}

/// Number of frames in the terminal demo fade.
pub fn fade_samples() -> usize {
    (FADE_S * f64::from(SAMPLE_RATE)) as usize
}
