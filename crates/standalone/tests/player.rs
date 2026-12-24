use assert_no_alloc::assert_no_alloc;
use instruments_dsp::{Event, Processor};
use instruments_params::midi_map::MidiMap;
use instruments_piano::{Piano, PianoEngine};
use instruments_piano::{
    model::model,
    params::{HARDEST_TOUCH, MTS, SharedParams, VELOCITY_CURVE},
};
use instruments_standalone::{Player, Ports};

#[test]
fn player_stack_size_stays_small() {
    let bytes = std::mem::size_of::<Player<Piano>>();
    assert!(
        bytes < 8192,
        "Player<Piano> is {bytes} bytes on the stack; large tables should be boxed"
    );
}
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

fn setup(threads: usize) -> (Player<Piano>, Ports) {
    Player::with_midi_map(
        Piano::from_model(model().unwrap(), SharedParams::default()),
        48000,
        32,
        threads,
        0,
        &MidiMap::new(),
    )
    .unwrap()
}

#[test]
fn realtime_hotplug_and_channels() {
    let (mut player, mut ports) = setup(2);
    let mut a = ports.add().unwrap();
    a.send(&[0x90, 60, 110]);
    assert_no_alloc(|| player.render(&mut [], 2));
    let mut b = ports.add().unwrap();
    for key in 48..88 {
        b.send(&[0x91, key, 110]);
    }
    let mut frame = [0.; 1];
    assert_no_alloc(|| player.render(&mut frame, 1));
    drop(a);
    let mut out = [1.; 6 * 512];
    assert_no_alloc(|| player.render(&mut out, 6));
    assert!(out.as_chunks::<6>().0.iter().all(|f| f[2..] == [0.; 4]));
    assert!(out.iter().any(|&v| v != 0.));
    drop(b);
    assert_no_alloc(|| player.render(&mut [], 2));
}

#[test]
fn ninth_port_waits_for_retirement() {
    let (mut player, mut ports) = setup(1);
    let mut inputs: Vec<_> = (0..8).map(|_| ports.add().unwrap()).collect();
    assert!(ports.add().is_none());
    inputs.pop();
    player.render(&mut [], 2);
    assert!(ports.add().is_some());
}

#[test]
fn output_matches_engine() {
    let configured = || {
        let params = SharedParams::default();
        for (index, value) in [(MTS, 0.), (HARDEST_TOUCH, 104.), (VELOCITY_CURVE, -50.)] {
            params.store.cells()[index].set_from_host(value);
        }
        params
    };
    let (mut player, mut ports) = Player::with_midi_map(
        Piano::from_model(model().unwrap(), configured()),
        48000,
        32,
        1,
        0,
        &MidiMap::new(),
    )
    .unwrap();
    let mut port = ports.add().unwrap();
    let params = configured();
    params.sync_recompute();
    let mut engine = PianoEngine::new(model().unwrap()).unwrap();
    engine.activate(48000., params.recompute.clone()).unwrap();
    // The player starts at the default Gain (T-111: -6 dB), without a fade-in.
    engine.event(Event::Gain(instruments_dsp::db_to_gain(
        instruments_piano::params::GAIN_DEFAULT_DB,
    )));
    engine.reset();
    params.apply_pedal_settings(&mut engine);
    params.apply_sympathetic(&mut engine);
    params.apply_noises(&mut engine);
    params.apply_strike_variation(&mut engine);
    for channels in [2, 1, 6] {
        // With hardest touch 104 and curve -50%, MIDI 52 strikes at (52/104)^2.
        if channels == 6 {
            port.send(&[0x90, 60, 0]);
            engine.event(Event::NoteOff { key: 60 });
        } else {
            port.send(&[0x90, 60, 52]);
            engine.event(Event::NoteOn {
                key: 60,
                velocity: 0.25,
            });
        }
        let mut out = vec![0.; 128 * channels];
        player.render(&mut out, channels);
        engine.begin_block();
        for segment in out.chunks_exact(32 * channels) {
            let (mut left, mut right) = ([0.; 32], [0.; 32]);
            engine.render_segment(&mut left, &mut right);
            for ((l, r), frame) in left
                .into_iter()
                .zip(right)
                .zip(segment.chunks_exact(channels))
            {
                if channels == 1 {
                    assert_eq!(frame[0], (l + r) * 0.5);
                } else {
                    assert_eq!(&frame[..2], &[l, r]);
                }
            }
        }
        engine.end_block();
        assert!(out.iter().any(|&x| x != 0.));
    }
}

#[test]
fn mapped_midi_cc_changes_player_parameter() {
    use instruments_params::midi_map::{Mapping, Source};
    use instruments_piano::params::{GAIN, GAIN_ID, GAIN_MAX_DB};

    let mut map = MidiMap::new();
    map.insert(GAIN_ID, Mapping::new(Source::Cc(11), 2));
    let piano = Piano::from_model(model().unwrap(), SharedParams::default());
    let params = std::sync::Arc::clone(piano.params());
    let (mut player, mut ports) = Player::with_midi_map(piano, 48000, 32, 1, 0, &map).unwrap();
    let mut port = ports.add().unwrap();
    port.send(&[0xb2, 11, 127]);
    assert_no_alloc(|| player.render(&mut [], 2));
    assert_eq!(params.store.cells()[GAIN].applied_value(), GAIN_MAX_DB);
}

#[test]
fn ble_midi_packets_strike_notes_and_drive_mapped_parameters() {
    use instruments_params::midi_map::{Mapping, Source};
    use instruments_piano::params::{GAIN, GAIN_ID, GAIN_MAX_DB};
    use instruments_standalone::ble_midi::Decoder;

    let mut map = MidiMap::new();
    map.insert(GAIN_ID, Mapping::new(Source::Cc(11), 2));
    let piano = Piano::from_model(model().unwrap(), SharedParams::default());
    let params = std::sync::Arc::clone(piano.params());
    let (mut player, mut ports) = Player::with_midi_map(piano, 48000, 32, 1, 0, &map).unwrap();
    let mut port = ports.add().unwrap();
    // Feed BLE-MIDI packets exactly like ble_bluez does on a WriteValue call:
    // decode on the D-Bus thread, hand complete MIDI to the ring buffer.
    let mut decoder = Decoder::new();
    // First packet: Note On plus a running-status Note On on the same
    // timestamp; second packet: the mapped CC 11.
    decoder.decode(&[0x80, 0x81, 0x90, 60, 100, 62, 100], |m| port.send(m));
    decoder.decode(&[0x80, 0x81, 0xB2, 11, 127], |m| port.send(m));
    // Nothing in the MIDI drain allocates, locks or does I/O.
    assert_no_alloc(|| player.render(&mut [], 2));
    assert_eq!(params.store.cells()[GAIN].applied_value(), GAIN_MAX_DB);
    // The notes sound: render real audio and find energy in it.
    let mut out = [0.; 1024 * 2];
    player.render(&mut out, 2);
    assert!(out.iter().any(|&v| v != 0.));
    // Shutting the BLE server down drops the input and retires the slot.
    drop(port);
    player.render(&mut [], 2);
    assert!(ports.add().is_some());
}

#[test]
fn concurrent_remote_updates_are_realtime_safe() {
    use instruments_instrument::Instrument;
    let (mut player, _) = setup(1);
    let piano = player.instrument().clone();
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            barrier.wait();
            for i in 0..10000 {
                piano.store().cells()[Piano::GAIN].set_from_host(-(i % 12) as f32);
                piano.store().cells()[VELOCITY_CURVE].set_from_host(1.0);
            }
        });
        barrier.wait();
        assert_no_alloc(|| {
            for _ in 0..128 {
                player.render(&mut [0.; 128], 2);
            }
        });
    });
}

/// *Setup* switches rate and buffer (T-112 C): the same player in a new engine. Parameters,
/// MIDI inputs, transpose and telemetry stay; it renders without allocating.
#[test]
fn reconfigured_player_keeps_inputs_and_parameters() {
    use instruments_instrument::Instrument;
    let (mut player, mut ports) = setup(1);
    let mut keys = ports.add().unwrap();
    player.set_transpose(5);
    let gain = <Piano as Instrument>::GAIN;
    player.instrument().store().cells()[gain].set_from_host(-9.);
    let mut out = [0.; 2 * 32];
    player.render(&mut out, 2);
    let telemetry = player.telemetry().clone();
    let transpose = player.transpose().clone();

    let mut player = match player.reconfigure(44_100, 256, 2, 0) {
        Ok(player) => player,
        Err((error, _)) => panic!("{error}"),
    };
    assert!(std::sync::Arc::ptr_eq(player.telemetry(), &telemetry));
    assert!(std::sync::Arc::ptr_eq(player.transpose(), &transpose));
    assert_eq!(transpose.load(std::sync::atomic::Ordering::Relaxed), 5);
    assert_eq!(player.instrument().store().cells()[gain].value(), -9.);
    // The rate reaches the engine; a block of the new buffer size renders in one piece.
    let mut out = vec![0.; 2 * 256];
    player.render(&mut out, 2);
    assert_eq!(telemetry.engine.read().sample_rate_hz, 44_100);
    // The input from before the switch still plays.
    keys.send(&[0x90, 60, 110]);
    assert_no_alloc(|| player.render(&mut out, 2));
    assert!(out.iter().any(|&v| v != 0.));
    // And back, as when a new device fails and the old one plays again.
    let mut player = match player.reconfigure(48_000, 32, 1, 0) {
        Ok(player) => player,
        Err((error, _)) => panic!("{error}"),
    };
    let mut out = [0.; 2 * 32];
    assert_no_alloc(|| player.render(&mut out, 2));
    assert_eq!(telemetry.engine.read().sample_rate_hz, 48_000);
}
