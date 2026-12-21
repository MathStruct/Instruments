use assert_no_alloc::assert_no_alloc;
use instruments_dsp::{Event, Processor};
use instruments_piano::PianoEngine;
use instruments_piano::dsp::{QualityLevel, QualityProfile, QualitySettings, Settings};
use instruments_piano::model_file::{EventKind, PianoGolden};

/// Ultra quality with trailing-chunk culling turned off at 1× host rate (T-114).
#[allow(dead_code)]
pub fn no_cull_settings() -> Settings {
    Settings {
        quality: QualitySettings {
            level: QualityLevel::Custom,
            custom: QualityProfile {
                disable_culling: true,
                ..QualityProfile::ULTRA
            },
        },
        ..Settings::default()
    }
}

pub type Stereo = [Vec<f32>; 2];
pub fn note_on(key: u8, midi_velocity: f32) -> Event {
    Event::NoteOn {
        key,
        velocity: midi_velocity / 127.0,
    }
}

pub fn note_off(key: u8) -> Event {
    Event::NoteOff { key }
}

/// Renders `len` samples in blocks of `block`, applying events (sorted by sample) exactly at
/// their samples; everything on the "audio thread" runs with allocation forbidden.
pub fn render_with(
    e: &mut PianoEngine,
    block: usize,
    len: usize,
    events: &[(usize, Event)],
    segmented: bool,
) -> Stereo {
    let (mut left, mut right) = (vec![0.0; len], vec![0.0; len]);
    let mut next = 0;
    let mut pos = 0;
    while pos < len {
        let end = (pos + block).min(len);
        let mut start = pos;
        assert_no_alloc(|| {
            if segmented {
                e.begin_block();
            }
            while next < events.len() && events[next].0 < end {
                let at = events[next].0.max(start);
                if segmented {
                    e.render_segment(&mut left[start..at], &mut right[start..at]);
                } else {
                    e.render(&mut left[start..at], &mut right[start..at]);
                }
                e.event(events[next].1);
                start = at;
                next += 1;
            }
            if segmented {
                e.render_segment(&mut left[start..end], &mut right[start..end]);
            } else {
                e.render(&mut left[start..end], &mut right[start..end]);
            }
        });
        pos = end;
    }
    [left, right]
}

pub fn peak(x: &Stereo) -> f32 {
    x.iter().flatten().fold(0.0, |m, v| m.max(v.abs()))
}

pub fn events_from_golden(golden: &PianoGolden) -> Vec<(usize, Event)> {
    golden
        .events()
        .iter()
        .map(|g| {
            let ev = match g.kind {
                EventKind::NoteOn => note_on(g.key, g.velocity),
                EventKind::NoteOff => note_off(g.key),
                EventKind::PedalDown => Event::Sustain(1.0),
                EventKind::PedalUp => Event::Sustain(0.0),
                EventKind::SustainTravel => Event::Sustain(g.velocity),
                EventKind::SoftTravel => Event::Soft(g.velocity),
                EventKind::Sostenuto => Event::Sostenuto(g.velocity >= 0.5),
            };
            (g.sample as usize, ev)
        })
        .collect()
}

pub fn stereo_from_golden(golden: &PianoGolden) -> Stereo {
    let out = golden.output();
    assert_eq!(out.shape()[1], 2);
    let n = out.shape()[0];
    [0, 1].map(|ch| (0..n).map(|t| out.at(&[t, ch])).collect())
}
