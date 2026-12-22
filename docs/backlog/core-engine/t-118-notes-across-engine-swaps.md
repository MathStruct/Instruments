---
title: "T-118 — Notes played during an engine swap: lost under the pedal, or up to 34 dB too loud"
---
# T-118 — Notes played during an engine swap: lost under the pedal, or up to 34 dB too loud

**Status:** implemented 2026-12-22, second-family review pending · **Scope:** rust, piano, plugin, standalone (bug) · **Depends on:** —

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Bugs* 1 and 2), [[t-107-model-selector-and-comparison-toolbox|T-107]], [[t-016-parameter-changes-and-coefficient-swap|T-016]].

**What:** Two bugs, both reproduced on 2026-12-22, in two copies of the same fade-and-replay logic.

1. **Lost notes.** During the 20 ms fade of a quality or engine-rate swap, `Event::NoteOff` clears the key's pending strike (`crates/piano/src/dsp/engine.rs`, `fade_strikes`) even if the sustain or sostenuto pedal still holds the note. A staccato note under the pedal is then silent after the swap. `crates/instrument/src/swap.rs` keeps such a strike, but decides with a fixed pedal threshold of 0.5 and ignores the sostenuto.
2. **Loud notes after a model switch.** `AudioEngineSlot::install` sends the fresh engine `Event::Gain`, which only sets the *target* of a 20 ms smoother that starts at 1.0. The replayed strikes sound at 0 dB first. Measured peak against the loudest block before the switch: +3.8 dB at *Gain* −6 dB, +34 dB at −40 dB.

Build one shared fade-and-replay type (pending strike, released flag, pedals including half-pedal and sostenuto) used by both places, and let a fresh engine start at its target gain, as `activate` already does with `reset`.

**Done when:**

- Regression tests, both failing before the fix: note-on and note-off inside the fade with the sustain pedal down, half down, and with the sostenuto, on both cores; a strike across a model switch at −6 and −40 dB stays within 0.5 dB of the same strike on a settled engine.
- One implementation is left; no allocation on the audio thread; all gates green.

## Result (2026-12-22)

- `instruments_dsp::fade_strikes::FadeStrikes` is the one implementation, used by `PianoEngine` and `AudioEngineSlot` ([[plugin-formats|Plugin formats]], *Notes across an engine swap*). The engine says whether a released note rings on, so the half-pedal zone, the sostenuto and **keys without a damper** count. The last were lost as well, even without a pedal.
- `AudioEngineSlot` now also replays the soft pedal as it was at the strike and lets the sostenuto hold the notes it had caught.
- A new engine starts at the set gain (`Engine::set_gain`).
- Tests (`crates/piano/tests/engine_swap_strikes.rs`, failing before the fix): level after the swap against a settled engine. Quality change, both cores (held, sustain, half pedal, sostenuto, no damper): equal to 0.01 dB. Model switch at −6 and −40 dB: equal to 0.01 dB; with the sustain pedal 0.06 dB and half pedal 0.16 dB off. The replay does not allocate (`model_switch.rs`, `engine/tests.rs`).
- `clap-validator`: 38 passed, 0 failed, 6 skipped; `vst3-validator`: 47 of 47.
- The shared type makes the player about 512 bytes larger. In debug builds that overflowed the standalone's audio setup thread, whose 2 MiB stack was already nearly full (CI's GUI smoke test caught it); the thread now has 8 MiB.

**Left:** the review by a second family (real-time change: two), and a listen in a DAW. A key held down *before* a model switch is not known to the new engine, so a sostenuto pressed or held across the switch does not catch it; its old note is silent anyway, as before.
