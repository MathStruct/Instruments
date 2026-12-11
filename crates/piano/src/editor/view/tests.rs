use super::*;
use crate::model_file::KEYS;
use instruments_dsp::Event;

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
