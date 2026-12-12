---
title: "T-086 — Keys outside the instrument's range: an option to play MIDI keys below A0 and above C8"
---
# T-086 — Keys outside the instrument's range: an option to play MIDI keys below A0 and above C8

**Status:** open (D1–D5 proposed, waiting for the maintainer) · **Area:** julia, rust, piano, plugin · **Depends on:** [[t-061-fit-and-validate|T-061]] (done); fits well after [[t-085-models-from-maps-and-maestro|T-085]] part A and with [[t-083-transpose-and-octave|T-083]]

**Read for that:** [[piano-model-file|Piano model file]] (K = 88 from MIDI 21), [[t-061-fit-and-validate|T-061]] (curves over the key), [[t-058-physical-strings|T-058]], [[t-056-sympathetic-resonance|T-056]], [[t-029-quality-levels-and-cost-settings|T-029]], [[adr-0003-julia-trains-rust-infers-via-safetensors|ADR-0003]].

**Why:** the maintainer wants an option to render keys outside the recorded range (2026-12-12), especially for the models filled in by the physical model (T-085). MIDI has 128 keys; the piano plays 88 and drops the rest (`accepts_key`). A physical model can extend its strings: longer, heavier strings below A0, shorter ones above C8.

## What

1. The model file may hold keys beyond the 88, marked as extrapolated (D2).
2. A parameter **Key range**: *Instrument* (88 keys, default) or *Extended* (every key the model holds); the editor's keyboard shows the extra keys in a different shade.
3. Physics at the ends: above C8, partials above 0.45 fs dropped (MIDI 127 is 12.5 kHz), no dampers (like the top of a real piano); below A0 the lowest keys (MIDI 0 is 8.2 Hz) are mostly partials and phantoms. Cost of the extra keys in sympathetic resonance (D4).

## Decisions (proposed, waiting for the maintainer)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Which model kinds | (a) **`physical` only; other kinds refuse *Extended* (the control is greyed out with a hover text saying why)**; (b) every kind, `measured-modal` holding the edge key's spectrum and shifting it | **(a)**: (b) plays a stretched A0 that sounds like a sample being pitched |
| **D2** | Who extrapolates | (a) **Julia, at export: the curves over the key evaluated beyond the 88, written to the model file (format v9, `keys = { first_midi = 0, count = 128 }`, `keys.extrapolated` mask)**; (b) Rust at load time | **(a)**: modelling belongs to Julia (ADR-0003); the Rust engine stays a reader of tables and golden vectors cover the new keys |
| **D3** | How far | (a) **all 128 keys, with a check per key that the string is physically sane (positive tension, inharmonicity in range, stable at the engine's step); keys that fail are left out**; (b) a fixed margin (e.g. an octave each side) | **(a)** with the sanity check deciding |
| **D4** | Sympathetic resonance of extra keys | (a) **extra keys only ring when played (not as sympathetic strings)**; (b) full members of the bridge | **(a)**: no cost and no change to the 88-key sound when *Extended* is on but unused |
| **D5** | Is it the plugin's option or the instrument's | (a) **the instrument declares the keys it can play (`accepts_key` from the model's key set and the parameter); `crates/plugin` stays instrument-free** | (a), per [[adr-0010-interchangeable-model-kinds|ADR-0010]] |

## Done when

- Tests: *Instrument* plays exactly 21–108 (bit-identical to before); *Extended* plays the model's extra keys; a non-physical model refuses it; golden vectors for some extrapolated keys from Julia.
- Renders of a chromatic run across both ends, listened to by the maintainer.
