---
title: "E-011 — Rust engine stage 1: a playable Tine Piano and Reed Piano through a DI"
---
# E-011 — Rust engine stage 1: a playable Tine Piano and Reed Piano through a DI

**Status:** in progress: built and measured on the desktop; Raspberry Pi 3 and a second reviewing family open (2026-12-26) · **Scope:** rust, dsp, epiano · **Depends on:** [[e-006-spike-pickup-map|E-006]], [[e-009-bar-pickup-reference-model|E-009]], T-122

**Read for that:** [[electric-piano-model-file|Electric piano model file]], [[electric-piano-13-real-time-implementation|Electric piano 13]], [[e-006-spike-pickup-map|E-006]] (outcome), [[overview|Overview]], [[plugin-formats|Plugin formats]] (audio-thread rules), [[t-016-parameter-changes-and-coefficient-swap|T-016]].

**What:** A new instrument crate on the shared parts that T-122 moves out of `crates/piano`: one state per key, modal bars, hammer pulses by velocity, the pickup map with the anti-aliasing of [[e-006-spike-pickup-map|E-006]], dampers and half-pedalling, one differentiator, the passive network, tuning. Mono core, no voice stealing; restrikes continue from the bar's current motion.

**Done when:** The golden vectors of both models match within the stated tolerance per stage; output independent of block size; correct at 44.1, 48 and 96 kHz; no allocation on the audio thread; CPU measured on the desktop and the Pi 3.

## Outcome (2026-12-26)

`instruments_electric_piano::bars::BarEngine` (`crates/electric-piano/src/bars.rs`), a `Processor` that plays both models as the direct signal. It is **not in the plugin or the app yet**: that is [[e-013-choose-the-instrument|E-013]], with the parameters of [[e-014-parameters-editor-and-presets|E-014]].

**How it differs from the plan**

- **No differentiator.** Each key gives the slope of its pickup's curve times the speed of its tip, as the Julia reference does. A difference of two nearly equal `f32` values is avoided, and so is a differentiator's error in the treble.
- **Exact steps.** A mode is a place and a speed; one step is the exact solution of its equation, with or without the damper. The hammer's half sine enters by its integral over each step, so contacts may begin and end anywhere, even within one step.
- **No worker.** Pedal, tuning and dampers change a few numbers per sounding key, which the audio thread computes itself (against [[t-016-parameter-changes-and-coefficient-swap|T-016]], made for the piano's thousands).
- **The passive network** is exact for an input that runs along a cubic through four samples; a bilinear transform would bend it by 0.3 dB at 10 kHz.
- Decimation by the short half-band filter shared with the organs: 7 samples of delay at 44.1 and 48 kHz, none from 88.2 kHz up and at *Low*.

**Against the reference** (largest deviation over the peak, after the delay): at 48 kHz, the golden vectors of 3 s, 3.5·10⁻⁵ (Tine Piano) and 5.6·10⁻⁵ (Reed Piano). At 44.1 and 96 kHz, six notes rendered in Julia for a single comparison, at most 7.8·10⁻⁵. The tests allow 2·10⁻⁴ for the whole chain; the modes and the network have tests of their own against a numerical integration and the circuit's response. Blocks of 1, 64, 256 and 1000 samples give the same bits.

**Physics of Spec 006 that is tested:** harmonics 2 and 3 of a small swing fall two and three times as fast; a centred rest position gives the octave, one aside the fundamental; two keys do not modulate each other. Also half pedal, sostenuto, a new strike on a moving bar, tuning under a sounding note, and no allocation.

**Cost** (`cargo run --release -p instruments-electric-piano --example cost`; Ryzen 7 7800X3D, one thread, governor *powersave*, 20 s each, pedal down; mean share of real time, slowest block):

| Piano | Playing | 48 kHz, 64 samples | 48 kHz, 256 | 96 kHz, 64 | *Low*, 48 kHz, 256 |
| --- | --- | --- | --- | --- | --- |
| Tine | all 73 keys each second | 1.87 %, 119 of 1333 µs | 1.86 %, 204 of 5333 | 1.84 %, 88 of 667 | 0.92 %, 124 of 5333 |
| Tine | ten-note chords twice a second | 1.47 %, 38 µs | 1.47 %, 209 | 1.44 %, 23 | 0.72 %, 161 |
| Reed | all 64 keys each second | 1.52 %, 103 µs | 1.52 %, 167 | 1.50 %, 77 | 0.75 %, 105 |
| Reed | ten-note chords twice a second | 1.40 %, 37 µs | 1.39 %, 190 | 1.37 %, 22 | 0.69 %, 122 |

No block took longer than it lasts. This renders as fast as it can, without an audio device, and is one run; two runs of an earlier version differed by up to 0.3 points in the mean. Spec 006 asks for under 5 % with all keys. The code was changed slightly afterwards (the tail of the filters, overdamped modes), not its inner loop. E-006's kernel was several times cheaper per key; computing the groups of keys in turn for each sample instead of one after the other is the next thing to try if the Raspberry Pi needs it.

**Raspberry Pi 3: not measured** (not reachable from here). Run the same command there.

**Limits**

- A key let go while the hammer still touches is damped from the end of that step: up to 10 µs late, 21 µs at *Low* and 48 kHz.
- A strike while the hammer still touches ends the earlier push. The reference refuses such notes.
- Half pedal is linear in the pedal's travel between 0.35 and 0.65, as on the piano: an assumption, without a measurement.
- Two rules were added to the model file: at most 16 stages, and at most 1 s of contact at velocity 1.

**Review.** One other model family (Codex, gpt-6.2-sol), three rounds: thirteen findings, none in the core formulas, and none left at the end. Fixed with tests: a filter tail lost after a very short note, a pulse that went on driving the old pitch after retuning, a quiet note cut off at high gain, overdamped modes after tuning down, and overflows and endless contacts at the limits of the format. Accepted: the damper's delay above. **A second family has not reviewed it**, which the project asks for before `main`.
