---
title: "H-002 — The engine, stage 1: from the wheels to the Leslie's microphones"
---
# H-002 — The engine, stage 1: from the wheels to the Leslie's microphones

**Status:** in progress: built and tested (2026-12-23), reviewed, listening pending ([[h-003-review-and-listening|H-003]]) · **Scope:** rust, dsp · **Depends on:** H-001

**Read for that:** [[spec-004-hammond-organ|Spec 004]], [[hammond-organ-13-real-time-implementation|Hammond organ 13]].

**What:** `crates/tonewheel-organ` (`instruments-tonewheel-organ`), framework-free, uses only `instruments-dsp`. It changes no other crate and is in neither the plugin nor the app yet ([[h-005-plugin-and-app|H-005]]).

| File | Stage | How |
| --- | --- | --- |
| `model.rs` | constants | each with its provenance |
| `generator.rs` | wheels, leakage | twelve integer gear angles; a wheel's phase is an integer multiple |
| `contacts.rs` | key contacts | conductance as band-limited steps at sub-sample instants, bouncing as measured on a C-3 |
| `console.rs` | busbars, drawbars, percussion | Millman's theorem per busbar and sample; the 1′ contacts discharge the percussion |
| `scanner.rs` | vibrato, chorus | the published B-3 circuit (Werner, Dunkel, Germain 2016) stepped by leapfrog at 88.2 kHz or more, 16 plates read with crossfade |
| `preamp.rs` | response of the preamplifier | the AO-28 circuit as four second-order sections, a fifth for the percussion |
| `valve.rs` | expression, tone control, two amplifiers | biased tanh with supply sag, 2× oversampling and first-order ADAA |
| `rotary.rs` | rotors, microphones | direct path and three wall reflections per microphone, two directed bands |
| `settings.rs` | names, ranges and defaults of what can be changed | [[h-008-settings-to-experiment\|H-008]] |
| `engine.rs` | events, chain | `TonewheelOrgan::{new, event, render}` |

## Checked

- Wheel frequencies against [[hammond-organ-01-the-tonewheel-generator|page 01]]; key map against rows of the service manual's tables for manuals and pedals; shared wheels and chords against Millman's theorem.
- Vibrato line, for vibrato and chorus, against the circuit solved in the frequency domain at 44.1–192 kHz: every tap within 0.04 of the input up to 5 kHz, once the time step's calculated frequency shift (below 0.6 % there) is allowed for; also the paper's divider gains and the edge near 7075 Hz.
- Doppler shift from the output's zero crossings against ±2πΩr/c; rotor ramps against the published times.
- Preamplifier sections against the circuit at 44.1–192 kHz within 0.4 dB; wheels 1–43 and preamplifier together against the factory's voltages (1.3 dB rms); wheels, contact wires and preamplifier against four measurements through the keys ([[h-009-key-resistances|H-009]]).
- Percussion trigger, decay and freedom from vibrato, aliases of the highest wheel below −50 dB (up to drive 0.6; at full drive −43 dB at 48 kHz, open, [[t-133-assemble-the-instruments|T-133]]), both microphones equal within 0.5 dB.
- No allocation; bit-identical for blocks of 1, 64, mixed and unlimited length; finite at 22.05–192 kHz.

These tests show that the code does what the model says. They do **not** show that it sounds like a Hammond: nothing was compared with a recording.

## Speed

Cloud container (x86-64, shared, not target hardware), 48 kHz, one thread: pieces 3–4 % of one core; all 147 keys with all drawbars, 64-sample blocks: median 13 %, 99.9th percentile 18–21 %, the block in which all keys are struck 48 % of its time. No real-time run, so no count of missed deadlines. **Raspberry Pi 3: not measured** ([[h-006-raspberry-pi-3|H-006]]).

## Listen

`cargo run --release -p instruments-tonewheel-organ --example render -- target/tonewheel-organ` writes `stages.wav` (one stage added every 2.5 s), `jazz.wav` and `gospel.wav`.
