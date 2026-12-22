//! T-040: the MIDI reader, block rendering, determinism and the committed demo set.

use std::path::{Path, PathBuf};

use instruments_demos::midi::{self, Score, Timed};
use instruments_demos::render::{BLOCK, render_into};
use instruments_demos::{SAMPLE_RATE, SET, compose, render_score, wav};
use instruments_dsp::{Event, Processor};
use instruments_piano::PianoEngine;
use midly::num::{u4, u7, u15, u24, u28};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};

const RATE: f64 = SAMPLE_RATE as f64;

fn demos_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../demos/midi")
}

fn ev(delta: u32, kind: TrackEventKind<'static>) -> TrackEvent<'static> {
    TrackEvent {
        delta: u28::new(delta),
        kind,
    }
}

fn msg(message: MidiMessage) -> TrackEventKind<'static> {
    TrackEventKind::Midi {
        channel: u4::new(0),
        message,
    }
}

fn on(key: u8, vel: u8) -> TrackEventKind<'static> {
    msg(MidiMessage::NoteOn {
        key: u7::new(key),
        vel: u7::new(vel),
    })
}

fn off(key: u8) -> TrackEventKind<'static> {
    msg(MidiMessage::NoteOff {
        key: u7::new(key),
        vel: u7::new(0),
    })
}

fn cc(controller: u8, value: u8) -> TrackEventKind<'static> {
    msg(MidiMessage::Controller {
        controller: u7::new(controller),
        value: u7::new(value),
    })
}

fn tempo(us: u32) -> TrackEventKind<'static> {
    TrackEventKind::Meta(MetaMessage::Tempo(u24::new(us)))
}

const END: TrackEventKind<'static> = TrackEventKind::Meta(MetaMessage::EndOfTrack);

fn file(tracks: Vec<Vec<TrackEvent<'static>>>) -> Vec<u8> {
    let mut smf = Smf::new(Header::new(
        Format::Parallel,
        Timing::Metrical(u15::new(96)),
    ));
    smf.tracks = tracks;
    let mut out = Vec::new();
    smf.write_std(&mut out).unwrap();
    out
}

fn at(sample: u64, event: Event) -> Timed {
    Timed { sample, event }
}

/// Two notes, a tempo change in a separate tempo track, the pedal down and up; 96 ticks a beat.
/// 120 bpm until tick 192 (1.0 s), then 60 bpm.
#[test]
fn midi_file_becomes_events_at_sample_offsets() {
    let bytes = file(vec![
        vec![ev(0, tempo(500_000)), ev(192, tempo(1_000_000)), ev(0, END)],
        vec![
            ev(0, on(60, 127)),
            ev(48, cc(64, 127)), // 0.25 s
            ev(48, off(60)),     // 0.5 s
            ev(96, on(64, 64)),  // 1.0 s
            ev(96, on(64, 0)),   // 2.0 s: velocity 0 is a note-off
            ev(48, cc(64, 0)),   // 2.5 s
            ev(48, END),         // 3.0 s
        ],
    ]);
    let score = midi::read(&bytes, RATE).unwrap();
    assert_eq!(
        score,
        Score {
            events: vec![
                at(
                    0,
                    Event::NoteOn {
                        key: 60,
                        velocity: 1.0
                    }
                ),
                at(12_000, Event::Sustain(1.0)),
                at(24_000, Event::NoteOff { key: 60 }),
                at(
                    48_000,
                    Event::NoteOn {
                        key: 64,
                        velocity: 64.0 / 127.0
                    }
                ),
                at(96_000, Event::NoteOff { key: 64 }),
                at(120_000, Event::Sustain(0.0)),
            ],
            end: 144_000,
        }
    );
}

/// T-119: all notes off lifts the keys once and leaves the pedals; all sound off resets both.
#[test]
fn all_notes_off_and_all_sound_off() {
    let bytes = file(vec![vec![
        ev(0, cc(64, 127)),
        ev(0, on(60, 127)),
        ev(0, on(60, 127)),
        ev(96, cc(123, 0)),
        ev(0, off(60)),
        ev(0, cc(64, 127)),
        ev(96, cc(120, 0)),
        ev(0, cc(64, 127)),
        ev(0, END),
    ]]);
    let events: Vec<_> = midi::read(&bytes, RATE)
        .unwrap()
        .events
        .into_iter()
        .skip(3)
        .collect();
    assert_eq!(
        events,
        [
            at(24_000, Event::NoteOff { key: 60 }),
            at(48_000, Event::AllNotesOff),
            at(48_000, Event::Sustain(1.0)),
        ]
    );
}

/// Review L2: CC 121 (Reset All Controllers) lifts the pedals that are down without touching keys.
#[test]
fn reset_all_controllers_lifts_pedals_only() {
    let bytes = file(vec![vec![
        ev(0, cc(64, 100)),
        ev(0, cc(66, 127)),
        ev(0, cc(67, 80)),
        ev(0, on(60, 100)),
        ev(96, cc(121, 0)),
        ev(96, cc(121, 0)), // already up: no duplicate events
        ev(0, off(60)),
        ev(0, END),
    ]]);
    let events: Vec<_> = midi::read(&bytes, RATE)
        .unwrap()
        .events
        .into_iter()
        .skip(4)
        .collect();
    assert_eq!(
        events,
        [
            at(24_000, Event::Sustain(0.0)),
            at(24_000, Event::Sostenuto(false)),
            at(24_000, Event::Soft(0.0)),
            at(48_000, Event::NoteOff { key: 60 }),
        ]
    );
}

/// A key held by two voices goes up only when both let go; a note ending where the same key is
/// struck again (another track) is released first; pedals follow their values (sustain and soft
/// by travel, sostenuto on/off), and a repeated value or state gives no event (T-010).
#[test]
fn overlapping_voices_and_repeated_controllers() {
    let bytes = file(vec![
        vec![
            ev(0, on(60, 100)),
            ev(96, off(60)),
            ev(0, cc(64, 100)),
            ev(0, cc(66, 70)),
            ev(0, cc(67, 30)),
            ev(0, END),
        ],
        vec![
            ev(48, on(60, 90)),
            ev(48, on(60, 80)),
            ev(0, cc(64, 127)),
            ev(0, cc(66, 100)),
            ev(0, cc(67, 30)),
            ev(96, off(60)),
            ev(0, off(60)),
            ev(0, END),
        ],
    ]);
    let score = midi::read(&bytes, RATE).unwrap();
    let v = |x: u8| f32::from(x) / 127.0;
    assert_eq!(
        score.events,
        vec![
            at(
                0,
                Event::NoteOn {
                    key: 60,
                    velocity: v(100)
                }
            ),
            at(
                12_000,
                Event::NoteOn {
                    key: 60,
                    velocity: v(90)
                }
            ),
            // tick 96: track 0's note-off sorts first (the key stays down: two voices hold it),
            // then file order: track 0's pedals, track 1's strike, track 1's pedals: sustain
            // 100 → 127, sostenuto 70 is down and 100 no change, soft 30 the same both times
            at(24_000, Event::Sustain(v(100))),
            at(24_000, Event::Sostenuto(true)),
            at(24_000, Event::Soft(v(30))),
            at(
                24_000,
                Event::NoteOn {
                    key: 60,
                    velocity: v(80)
                }
            ),
            at(24_000, Event::Sustain(1.0)),
            at(48_000, Event::NoteOff { key: 60 }),
        ]
    );
}

/// `arrange` cuts, then lets go of every key and the pedals at the cut.
#[test]
fn arrange_cuts_and_releases() {
    let score = Score {
        events: vec![
            at(
                0,
                Event::NoteOn {
                    key: 60,
                    velocity: 0.5,
                },
            ),
            at(100, Event::Sustain(1.0)),
            at(
                500,
                Event::NoteOn {
                    key: 62,
                    velocity: 0.5,
                },
            ),
        ],
        end: 1000,
    };
    let (events, stop) = midi::arrange(&score, Some(400.0 / RATE), RATE);
    assert_eq!(stop, 400);
    assert_eq!(
        &events[..5],
        &[
            score.events[0],
            score.events[1],
            at(400, Event::Sustain(0.0)),
            at(400, Event::Sostenuto(false)),
            at(400, Event::Soft(0.0)),
        ]
    );
    assert_eq!(events.len(), 5 + 128);
    assert!(
        events[5..]
            .iter()
            .all(|e| e.sample == 400 && matches!(e.event, Event::NoteOff { .. }))
    );
    let (_, stop) = midi::arrange(&score, None, RATE);
    assert_eq!(stop, 1000);
}

/// Records how it is driven: events with their positions, and the chunk lengths.
#[derive(Default)]
struct Probe {
    pos: usize,
    events: Vec<(usize, Event)>,
    chunks: Vec<usize>,
}

impl Processor for Probe {
    fn prepare(&mut self, _: f64, _: usize) {}
    fn reset(&mut self) {}
    fn event(&mut self, event: Event) {
        self.events.push((self.pos, event));
    }
    fn render(&mut self, left: &mut [f32], _: &mut [f32]) {
        self.chunks.push(left.len());
        self.pos += left.len();
    }
    fn is_active(&self) -> bool {
        true
    }
}

#[test]
fn rendering_splits_blocks_at_events_like_a_host() {
    let events = [
        at(0, Event::Sustain(1.0)),
        at(
            10,
            Event::NoteOn {
                key: 60,
                velocity: 0.5,
            },
        ),
        at(
            10,
            Event::NoteOn {
                key: 64,
                velocity: 0.5,
            },
        ),
        at(64, Event::NoteOff { key: 60 }),
        at(130, Event::Sustain(0.0)),
        at(1000, Event::AllNotesOff), // past the end: dropped
    ];
    let mut p = Probe::default();
    let (mut l, mut r) = (vec![0.0; 200], vec![0.0; 200]);
    render_into(&mut p, &events, &mut l, &mut r);
    let expected: Vec<_> = events[..5]
        .iter()
        .map(|e| (e.sample as usize, e.event))
        .collect();
    assert_eq!(p.events, expected);
    // blocks of 64 (0, 64, 128, 192), split at 10 and 130
    assert_eq!(p.chunks, vec![10, 54, 64, 2, 62, 8]);
    assert!(p.chunks.iter().all(|&c| c <= BLOCK));
}

fn engine() -> PianoEngine {
    let model = instruments_piano::model::model().unwrap();
    let mut e = PianoEngine::new(model).unwrap();
    e.prepare(RATE, BLOCK);
    e
}

/// The same file and model give bit-identical WAV, also from a fresh engine, and it is not silent.
#[test]
fn rendering_is_deterministic() {
    let score = midi::read(&compose::test_velocity_register(), RATE).unwrap();
    let render = |e: &mut PianoEngine| {
        let (l, r) = render_score(e, &score, Some(3.0));
        wav::wav24(SAMPLE_RATE, &l, &r, 1.0)
    };
    let mut e = engine();
    let a = render(&mut e);
    let b = render(&mut e); // the same engine again: reset in between
    let c = render(&mut engine());
    assert!(a == b && a == c, "renders differ");
    assert_eq!(a.len(), 44 + 6 * (7.0 * RATE) as usize);
    assert!(a[44..].iter().any(|&x| x != 0));
}

#[test]
fn wav_header_and_samples() {
    let w = wav::wav24(48_000, &[0.5, -1.0], &[1.5, 0.0], 1.0);
    assert_eq!(&w[..4], b"RIFF");
    assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()), 36 + 12);
    assert_eq!(&w[8..16], b"WAVEfmt ");
    assert_eq!(u16::from_le_bytes([w[22], w[23]]), 2); // channels
    assert_eq!(u16::from_le_bytes([w[34], w[35]]), 24); // bits
    assert_eq!(&w[36..40], b"data");
    let s = |i: usize| i32::from_le_bytes([0, w[44 + 3 * i], w[45 + 3 * i], w[46 + 3 * i]]) >> 8;
    assert_eq!(
        [s(0), s(1), s(2), s(3)],
        [4_194_304, 8_388_607, -8_388_607, 0]
    );
}

/// The committed pieces written in the repo are what `compose` writes (run
/// `cargo run -p instruments-demos -- compose` after changing them).
#[test]
fn committed_composed_pieces_are_up_to_date() {
    for (name, piece) in compose::COMPOSED {
        let path = demos_dir().join(format!("{name}.mid"));
        let committed = std::fs::read(&path).unwrap_or_default();
        assert!(
            committed == piece(),
            "{} is stale: run render-demos compose",
            path.display()
        );
    }
}

/// Every piece of the set is committed, reads, and has notes and a sensible length.
#[test]
fn demo_set_reads() {
    for piece in SET {
        let bytes = std::fs::read(demos_dir().join(format!("{}.mid", piece.name))).unwrap();
        let score = midi::read(&bytes, RATE).unwrap();
        let notes = score
            .events
            .iter()
            .filter(|e| matches!(e.event, Event::NoteOn { .. }))
            .count();
        // what is rendered: the whole file, or the excerpt up to the cut
        let seconds = (score.end as f64 / RATE).min(piece.cut_s.unwrap_or(f64::INFINITY));
        assert!(notes > 50, "{}: {notes} notes", piece.name);
        assert!(
            (25.0..200.0).contains(&seconds),
            "{}: {seconds} s",
            piece.name
        );
    }
}
