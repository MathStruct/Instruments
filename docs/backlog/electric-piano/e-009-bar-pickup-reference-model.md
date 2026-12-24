---
title: "E-009 — Julia reference model of the Rhodes and the Wurlitzer, with models from published values"
---
# E-009 — Julia reference model of the Rhodes and the Wurlitzer, with models from published values

**Status:** in progress: one key without a model file (2026-12-24) · **Scope:** julia, epiano · **Depends on:** [[e-001-check-the-series-figures|E-001]], [[e-008-model-file-formats|E-008]]

**Read for that:** [[electric-piano-01-the-clamped-bar|Electric piano 01]]–[[electric-piano-07-dampers-pedal-and-noises|Electric piano 07]], [[electric-piano-13-real-time-implementation|Electric piano 13]] (*Stages*), [[t-007-modal-reference-piano|T-007]], [[t-096-piano-from-published-physical-measurements|T-096]].

**What:** The offline renderer the Rust engine is tested against: hammer pulse → bar modes → pickup map per key → sum → derivative → passive network, with dampers and pedal. The Rhodes may use a tine–tonebar pair; whether real keys show one is open ([[electric-piano-15-parameters-and-sources|Electric piano 15]]).

Generate a first model of each instrument from the table on [[electric-piano-15-parameters-and-sources|Electric piano 15]]: published laws and measurements only, so MIT-licensed as in T-096. They are for hearing and testing the engine early; estimated values are marked as such in the manifest and never tuned to pass a test.

**Done when:** Both models render notes, chords and velocity sweeps offline; tests cover bar modes against beam theory, the $k$-fold decay of the $k$-th harmonic at small amplitude, no intermodulation between keys, and voicing (centred: second harmonic; offset: fundamental); golden vectors are written; the maintainer has clips.

## So far (2026-12-24)

`training/src/epiano/BarPiano.jl`, the part that does not depend on the model file ([[e-008-model-file-formats|E-008]]) or on the spec: a clamped bar's modes with an optional tip mass, a half-sine hammer pulse, the bar's motion in closed form, a damper, the pickup's bell with one width per side, and a band-limited render of one key (8× and 16× agree to $10^{-3}$ for swings of 5 widths at 65 Hz, 2 at 1 kHz and 0.5 at 2.6 kHz). Tests (`training/test/bar_analysis.jl`): bar ratios against the textbook, orthogonal shapes, the mode's equation during and after the contact, a damper that leaves position and speed continuous, harmonics that decay $k$ times as fast at small swing, voicing.

**Open:** model file and golden vectors, chords and the whole keyboard, pedal, passive network, the two models from published values, clips. Hammer mass, contact time and the pickup's width are unknown ([[electric-piano-15-parameters-and-sources|Electric piano 15]]) and will have to be marked estimates.
