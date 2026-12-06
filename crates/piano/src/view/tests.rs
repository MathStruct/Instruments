use super::*;
use instruments_dsp::{Event, Processor};
use instruments_model_format::piano::KEYS;

#[test]
fn view_tracks_each_key_and_the_pedal() {
    let model = crate::model::model().unwrap();
    let mut engine = PianoEngine::new(model).unwrap();
    let view = EngineView::new(model);
    let at_rest = view.keys();
    for index in 0..KEYS {
        assert_eq!(
            at_rest.undamped.contains(index),
            model.has_damper().at(&[index]) == 0
        );
    }

    for index in 0..KEYS {
        let key = 21 + index as u8;
        let mut expected = KeyBits::default();
        expected.0[index / 64] = 1 << (index % 64);

        engine.event(Event::NoteOn { key, velocity: 0.7 });
        view.publish_keys(&engine);
        let struck = view.keys();
        assert_eq!(struck.held, expected);
        assert_eq!(struck.sounding, expected);
        assert!(struck.undamped.contains(index));
        assert_eq!(struck.pedals, PedalView::default());

        engine.event(Event::Sustain(1.0));
        engine.event(Event::NoteOff { key });
        view.publish_keys(&engine);
        let released = view.keys();
        assert_eq!(released.held, KeyBits::default());
        assert_eq!(released.sounding, expected);
        assert_eq!(released.undamped.0, [u64::MAX, (1 << (KEYS - 64)) - 1]);
        assert_eq!(released.pedals.sustain, 100);

        engine.event(Event::Sustain(0.0));
        engine.choke(key);
        view.publish_keys(&engine);
        assert_eq!(view.keys(), at_rest);
    }
}

#[test]
fn view_shows_each_pedal_in_whole_percent() {
    let model = crate::model::model().unwrap();
    let mut engine = PianoEngine::new(model).unwrap();
    let view = EngineView::new(model);
    engine.event(Event::Sustain(0.424));
    engine.event(Event::Sostenuto(true));
    engine.event(Event::Soft(1.0));
    view.publish_keys(&engine);
    assert_eq!(
        view.keys().pedals,
        PedalView {
            sustain: 42,
            sostenuto: true,
            soft: 100,
        }
    );
}

#[test]
fn block_peaks_are_independent_and_accumulate_until_read() {
    let view = EngineView::new(crate::model::model().unwrap());
    view.publish_peaks(&[-0.75, 0.25], Some(&[0.125]));
    view.publish_peaks(&[0.5], Some(&[-1.5]));
    assert_eq!(view.take_peaks(), [0.75, 1.5]);
    assert_eq!(view.take_peaks(), [0.0, 0.0]);
    view.publish_peaks(&[-0.25], None);
    assert_eq!(view.take_peaks(), [0.25, 0.0]);
}

#[test]
fn peak_is_taken_by_this_frame_or_the_next_when_publication_races() {
    use std::sync::Barrier;

    let view = EngineView::new(crate::model::model().unwrap());
    let barrier = Barrier::new(2);
    let received = std::thread::scope(|scope| {
        scope.spawn(|| {
            for _ in 0..128 {
                barrier.wait();
                view.publish_peaks(&[-1.5], Some(&[0.75]));
                barrier.wait();
            }
        });
        std::array::from_fn::<_, 128, _>(|_| {
            barrier.wait();
            let first = view.take_peaks();
            barrier.wait();
            let second = view.take_peaks();
            [first[0] + second[0], first[1] + second[1]]
        })
    });
    assert_eq!(received, [[1.5, 0.75]; 128]);
}
