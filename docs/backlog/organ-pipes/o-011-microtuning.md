---
title: "O-011 — Scala and MTS-ESP tuning for the organ"
---
# O-011 — Scala and MTS-ESP tuning for the organ

**Status:** built, review pending; loading a file in the editor is missing · **Scope:** rust · **Depends on:** O-006

**What:** the organ has A4 and five temperaments. The piano also reads Scala files and follows an MTS-ESP master ([[t-049-mts-esp-and-scala|T-049]]). Use `crates/tuning` for the organ too. Pipes are retuned by scaling their coefficients; measure how far that stays in tune beyond the 415–466 Hz tested so far.

**Done when:** a Scala scale and an MTS-ESP master retune sounding pipes, with a test of the pitch.

## Built (2026-12-24)

- `crates/pipe-organ/src/tuning.rs`: a followed and connected MTS-ESP master comes first, then the loaded Scala scale, then the organ's own temperament. The audio thread reads the pitches once per block and retunes held pipes. Notes that a mapping or a master leaves out are not played.
- A key whose pitch is more than 1.3 semitones from its own pipe is played by the pipe of the rank nearest in pitch, chosen when it starts to speak. So a 19-tone scale does not stretch pipes far. A mixture then breaks by pitch, not by key.
- Scala text is saved in the project and in presets. A scale without a mapping has 1/1 on C4 and follows *A4*, as on the piano.
- New parameter *MTS-ESP* (default On), with the piano's text and translations.

**Checked:** within 3 cents from 9.4 semitones below to 5 above on a principal, a flute, a trumpet and the Subbass (F3, 48 kHz); a semitone's glide on a held principal without a click and without an allocation; precedence, left-out notes and save and restore through the instrument. 140 pipes retuned in every buffer cost 0.9 % of it on average, 3.6 % at worst (`--example retune`, 2.1 GHz Xeon, 48 kHz, 128 samples). MTS-ESP was checked with a stand-in master, not with ODDSound's library.

**Limits:** a mutation or mixture stop is transposed with its key, so its ranks do not take their notes from the scale. Keys whose pitch lies outside the rank stretch its last pipe, and are silent where that does not fit.

**Missing:** the editor cannot load a file yet. The piano's list of tuning files (`crates/piano/src/editor/tunings.rs`, `crates/piano/src/tuning.rs`) should move to a shared crate first; that is a request to the integrating session.
