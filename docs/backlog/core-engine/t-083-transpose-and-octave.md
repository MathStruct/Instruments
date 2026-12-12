---
title: "T-083 — Transpose and octave buttons: shift incoming notes by semitones and octaves"
---
# T-083 — Transpose and octave buttons: shift incoming notes by semitones and octaves

**Status:** open (D1–D4 decided by the maintainer 2026-12-12, as proposed) · **Area:** rust, plugin, gui, standalone · **Depends on:** —

**Read for that:** `crates/plugin/src/audio.rs` (note and CC events), `crates/instrument/src/lib.rs` (`accepts_key`), [[t-046-keys-from-the-editor|T-046]] (the editor's keyboard), [[t-049-mts-esp-and-scala|T-049]] (tunings map keys to pitches), [[t-086-keys-outside-the-instruments-range|T-086]].

**Why:** the maintainer wants a transpose / octave control (2026-12-12): a small keyboard (49 or 61 keys) reaches the piano's ends, and a piece can be played in another key with the same fingering.

## What

A plugin-level **Transpose** in semitones and two **Octave −/+** buttons beside it in the editor's top bar (an octave button moves Transpose by 12). Incoming notes (host, MIDI, the standalone's keyboard) are shifted before they reach the instrument; the editor's keyboard lights the key that sounds.

## Decisions (decided by the maintainer 2026-12-12: the proposals)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | What Transpose is | (a) **a remap of keys (key 60 played → key 62 sounds), so the real string of that key sounds and a Scala tuning moves with it**; (b) a pitch shift of the same key | **(a)**: what a keyboard's transpose does, and the only one that keeps the physical model honest |
| **D2** | Range and parameter | (a) **−48…+48 semitones, a stepped parameter, not automatable (changing it is a performance choice, not a mix one), saved with the project**; (b) automatable | **(a)**: hosts that automate a remap mid-note leave stuck notes in some plugins; here held notes stay safe anyway (D3) but automation adds nothing |
| **D3** | Held notes when Transpose changes | (a) **a note-off goes to the key its note-on started (a 128-entry table per channel), so held notes ring on and release correctly; new notes use the new shift** | (a) |
| **D4** | Notes shifted past the instrument's keys | (a) **dropped unless the instrument plays out-of-range keys ([[t-086-keys-outside-the-instruments-range|T-086]])**; (b) folded back by octaves | **(a)**: folding plays notes the player did not ask for |

Instrument-free: it lives in `crates/plugin` and the standalone app's event path, so every instrument gets it ([[adr-0010-interchangeable-model-kinds|ADR-0010]]).

## Done when

- Tests: note-on/off pairs across a Transpose change release the right keys; shifted keys outside the range are dropped; sustain and sostenuto act on the sounding keys.
- In a DAW: octave buttons, a held chord while transposing, a Scala tuning transposed.
