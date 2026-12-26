---
title: "E-009 — Julia reference model of the Rhodes and the Wurlitzer, with models from published values"
---
# E-009 — Julia reference model of the Rhodes and the Wurlitzer, with models from published values

**Status:** in progress: both models play and are written as model files; listening open (2026-12-24) · **Scope:** julia, epiano · **Depends on:** [[e-001-check-the-series-figures|E-001]], [[e-008-model-file-formats|E-008]]

**Read for that:** [[electric-piano-01-the-clamped-bar|Electric piano 01]]–[[electric-piano-07-dampers-pedal-and-noises|Electric piano 07]], [[electric-piano-13-real-time-implementation|Electric piano 13]] (*Stages*), [[t-007-modal-reference-piano|T-007]], [[t-096-piano-from-published-physical-measurements|T-096]].

**What:** The offline renderer the Rust engine is tested against: hammer pulse → bar modes → pickup map per key → sum → derivative → passive network, with dampers and pedal. The Rhodes may use a tine–tonebar pair; whether real keys show one is open ([[electric-piano-15-parameters-and-sources|Electric piano 15]]).

Generate a first model of each instrument from the table on [[electric-piano-15-parameters-and-sources|Electric piano 15]]: published laws and measurements only, so MIT-licensed as in T-096. They are for hearing and testing the engine early; estimated values are marked as such in the manifest and never tuned to pass a test.

**Done when:** Both models render notes, chords and velocity sweeps offline; tests cover bar modes against beam theory, the $k$-fold decay of the $k$-th harmonic at small amplitude, no intermodulation between keys, and voicing (centred: second harmonic; offset: fundamental); golden vectors are written; the maintainer has clips.

## So far (2026-12-24)

`training/src/epiano/BarPiano.jl`, the part that does not depend on the model file ([[e-008-model-file-formats|E-008]]) or on the spec: a clamped bar's modes with an optional tip mass, a half-sine hammer pulse, the bar's motion in closed form, a damper, the pickup's bell with one width per side, and a band-limited render of one key (8× and 16× agree to $10^{-3}$ for swings of 5 widths at 65 Hz, 2 at 1 kHz and 0.5 at 2.6 kHz). Tests (`training/test/bar_analysis.jl`): bar ratios against the textbook, orthogonal shapes, the mode's equation during and after the contact, a damper that leaves position and speed continuous, harmonics that decay $k$ times as fast at small swing, voicing.

## Both instruments from published values (2026-12-24)

`training/src/epiano/PublishedPianos.jl`: `tine_piano()` (73 keys) and `reed_piano()` (64 keys), and `render_notes` for notes, chords, repeated notes and the sustain pedal. No recording enters them. `values` lists every figure as sourced, derived or estimate with its source:

| | Tine Piano | Reed Piano |
| --- | --- | --- |
| Sourced or derived | range, tuning, strike point, decay of the fundamental, the bell's form, passive network (2.27 kHz) | range, passive network (1.05 kHz) |
| Estimated | tip mass, upper modes' decay, contact time, tip swing (25 to 0.5 mm, from a range in [SW11]), bell width (5 to 2 mm), rest position, damper, velocity law | everything else |

How strongly the upper modes sound follows from beam theory and the contact time. Only the ratio of swing to bell width counts, so that one estimate decides most of the timbre.

The hammer does not feel the bar, so a repeated note adds its pulse to the motion that is left. Striking a held key again ends the earlier note.

**Checked** (`training/test/published_pianos.jl`): the motion in segments against the closed form; keys add up without modulating each other; 8× and 16× computing rate agree to $10^{-3}$ at the hardest strike; louder is brighter; dampers and pedal. Reviewed by one other model family (Codex): no error in the physics; six findings (overlapping notes, a pedal pressed at the moment of its lift, an empty score, a bar in step with the pulse, a missing rate check, two values labelled *derived* that are estimates), all fixed.

**Beside free recordings**, for information; nothing is tuned to them. Harmonics 2 and 3 in dB over the first, 0.2–0.6 s after the strike, hardest strike against the loudest layer (`training/scripts/e009_clips.jl` prints the rest). Both recordings have an unknown chain.

| Tine Piano | F1 | E2 | D3 | B3 | F4 | E5 |
| --- | --- | --- | --- | --- | --- | --- |
| model | 24, 15 | 19, 12 | 13, 8 | 7, 2 | 3, −2 | −5, −12 |
| jRhodes3d | 11, 9 | 14, 10 | 12, 6 | 2, 2 | −10, −9 | −19, −25 |

| Reed Piano | A1 | E3 | G♯3 | C♯4 | C♯5 | C♯6 |
| --- | --- | --- | --- | --- | --- | --- |
| model | 12, 7 | 0, −7 | −2, −11 | −5, −15 | −13, −29 | −23, −47 |
| Sullivan's EP200 | 16, 16 | 6, 4 | −3, −2 | −8, −3 | −13, −26 | −24, −51 |

- The Tine Piano has too much of the upper harmonics in the lowest octave and from F4 up: a smaller swing or a wider bell there, or a chain that darkens the recording.
- The Reed Piano's second harmonic is within 6 dB at every note of the table. The recording has more of the third up to C♯4, which would fit a curve with harder edges ([[electric-piano-06-the-wurlitzer-pickup|page 06]]) or an amplifier in its chain.
- Soft notes lack the high harmonics (4 and 5) that the recordings have; noise, the chain or a rougher curve may be the reason.

**Clips:** `julia -t4 --project=training training/scripts/e009_clips.jl` writes six WAV files to `data/e009/`: keyboard, loudness and chords for each instrument. The maintainer has them; the verdict is open.

**Model files:** `models/electric-piano/tine-piano-published/2026-12-26/` and `…/reed-piano-published/2026-12-26/` (the first were of 2026-12-24) with golden vectors, written by `training/scripts/e008_export.jl` ([[e-008-model-file-formats|E-008]]).

**Found after the models were made:** the manual's chart of tine lengths implies a tip mass that falls from about 0.18 bar masses in the bass to almost none in the treble ([[electric-piano-21-what-the-sources-contain|Electric piano 21]]), where the model assumes 0.21 everywhere. A better first model would use it; it changes the ratios of the upper modes.

## Very soft notes in the top octaves (2026-12-26)

**Defect** of the versions of 2026-12-24, found in [[e-016-fit-the-rhodes|E-016]]: in the top two octaves a very soft strike could sound louder than a less soft one, and in between a note nearly vanished (Tine Piano E7: a dip around velocity 28, somewhat softer strikes louder). The contact time is an estimate that grows as strikes get softer. At 1.5 periods of the note a half-sine pulse leaves the undamped fundamental without any swing (the upper modes still sound), and the estimates passed that place.

**Mended** in the versions of 2026-12-26: the hardest strike touches the bar for at most 0.3 periods of the fundamental, so the softest stays at 1.41 periods. That limit is an estimate as well, chosen for this reason and not from a measurement; no contact time of either instrument is published. It takes effect from E4 up in the Tine Piano and from F4 up in the Reed Piano. The swing at the hardest strike, and with it the level there, is as before (within 0.1 dB); softer notes up there are louder than they were: at velocity 60 by 0.2 dB at A4, 1.3 dB at C6 and 6 dB at E7, at velocity 30 by 0.5, 3.5 and 27 dB (Tine Piano). A hammer that feels the bar would replace the limit.

Tests: every key and velocity in Julia (`published_pianos.jl`), four keys and thirteen velocities through the Rust engine (`bars.rs`); both fail with the old versions. Reviewed by one other model family (Codex): no error in the code; one overstatement on this page and on E-016's, corrected.

The old versions stay in the repository, but the plugin carries only the new ones. No release had the *Electric Piano*; a project saved from the branch before names the old version and opens with the Tine Piano and a notice.

**Open:** listening; a hammer that feels the bar (repeated notes, treble); a second reviewing family.
