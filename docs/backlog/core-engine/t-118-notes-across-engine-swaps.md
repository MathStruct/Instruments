---
title: "T-118 — Notes played during an engine swap: lost under the pedal, or up to 34 dB too loud"
---
# T-118 — Notes played during an engine swap: lost under the pedal, or up to 34 dB too loud

**Status:** open (proposed) · **Scope:** rust, piano, plugin, standalone (bug) · **Depends on:** —

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Bugs* 1 and 2), [[t-107-model-selector-and-comparison-toolbox|T-107]], [[t-016-parameter-changes-and-coefficient-swap|T-016]].

**What:** Two bugs, both reproduced on 2026-12-22, in two copies of the same fade-and-replay logic.

1. **Lost notes.** During the 20 ms fade of a quality or engine-rate swap, `Event::NoteOff` clears the key's pending strike (`crates/piano/src/dsp/engine.rs`, `fade_strikes`) even if the sustain or sostenuto pedal still holds the note. A staccato note under the pedal is then silent after the swap. `crates/instrument/src/swap.rs` keeps such a strike, but decides with a fixed pedal threshold of 0.5 and ignores the sostenuto.
2. **Loud notes after a model switch.** `AudioEngineSlot::install` sends the fresh engine `Event::Gain`, which only sets the *target* of a 20 ms smoother that starts at 1.0. The replayed strikes sound at 0 dB first. Measured peak against the loudest block before the switch: +3.8 dB at *Gain* −6 dB, +34 dB at −40 dB.

Build one shared fade-and-replay type (pending strike, released flag, pedals including half-pedal and sostenuto) used by both places, and let a fresh engine start at its target gain, as `activate` already does with `reset`.

**Done when:**

- Regression tests, both failing before the fix: note-on and note-off inside the fade with the sustain pedal down, half down, and with the sostenuto, on both cores; a strike across a model switch at −6 and −40 dB stays within 0.5 dB of the same strike on a settled engine.
- One implementation is left; no allocation on the audio thread; all gates green.
