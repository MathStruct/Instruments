//! T-111: dense fortissimo playing through the plugin, at the default *Gain*, stays at or below
//! the limiter's −1 dBFS ceiling (before, the 88-key chord peaked several dB over full scale and
//! clipped wherever the output became fixed-point).

use clack_host::events::event_types::{MidiEvent, NoteOnEvent};
use clack_host::prelude::*;
use instruments_dsp::limiter::CEILING;

mod common;
use common::{HostAudio, load};

const BLOCK: usize = 64;

#[test]
fn an_88_key_fortissimo_chord_with_the_pedal_down_stays_below_the_ceiling() {
    let (_entry, mut plugin) = load();
    let config = PluginAudioConfiguration {
        sample_rate: 48_000.0,
        min_frames_count: 1,
        max_frames_count: BLOCK as u32,
    };
    let processor = plugin.activate(|_, _| HostAudio, config).unwrap();
    let mut processor = processor.start_processing().unwrap();

    let mut chord = EventBuffer::with_capacity(96);
    chord.push(&MidiEvent::new(0, 0, [0xB0, 64, 127])); // sustain pedal down
    for key in 21u16..=108 {
        chord.push(&NoteOnEvent::new(0, Pckn::new(0u16, 0u16, key, 0u32), 1.0));
    }
    let empty = EventBuffer::new();

    let (mut peak, mut finite) = (0f32, true);
    // One second: the attacks and the first part of the sustain, where the peak lies.
    for b in 0..750 {
        let mut out = [vec![0f32; BLOCK], vec![0f32; BLOCK]];
        let mut output_events = EventBuffer::with_capacity(16);
        let mut out_ports = AudioPorts::with_capacity(2, 1);
        let inputs = InputAudioBuffers::empty();
        let mut outputs = out_ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|b| b.as_mut_slice()),
            ),
            latency: 0,
        }]);
        let events = if b == 0 { &chord } else { &empty };
        processor
            .process(
                &inputs,
                &mut outputs,
                &events.as_input(),
                &mut output_events.as_output(),
                None,
                None,
            )
            .unwrap();
        for x in out.iter().flatten() {
            finite &= x.is_finite();
            peak = peak.max(x.abs());
        }
    }
    plugin.deactivate(processor.stop_processing());

    assert!(finite);
    assert!(peak <= CEILING, "peak {peak} over the ceiling {CEILING}");
    // It sounds loud, not muted: within 3 dB of the ceiling.
    assert!(peak > CEILING * 0.7, "peak {peak}");
}
