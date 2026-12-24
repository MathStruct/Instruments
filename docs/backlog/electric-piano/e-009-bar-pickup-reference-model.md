---
title: "E-009 — Julia reference model of the Rhodes and the Wurlitzer, with models from published values"
---
# E-009 — Julia reference model of the Rhodes and the Wurlitzer, with models from published values

**Status:** open (proposed) · **Scope:** julia, epiano · **Depends on:** [[e-001-check-the-series-figures|E-001]], [[e-008-model-file-formats|E-008]]

**Read for that:** [[electric-piano-01-the-clamped-bar|Electric piano 01]]–[[electric-piano-07-dampers-pedal-and-noises|Electric piano 07]], [[electric-piano-13-real-time-implementation|Electric piano 13]] (*Stages*), [[t-007-modal-reference-piano|T-007]], [[t-096-piano-from-published-physical-measurements|T-096]].

**What:** The offline renderer the Rust engine is tested against: hammer pulse → bar modes → pickup map per key → sum → derivative → passive network, with dampers and pedal. The Rhodes may use a tine–tonebar pair; whether real keys show one is open ([[electric-piano-15-parameters-and-sources|Electric piano 15]]).

Generate a first model of each instrument from the table on [[electric-piano-15-parameters-and-sources|Electric piano 15]]: published laws and measurements only, so MIT-licensed as in T-096. They are for hearing and testing the engine early; estimated values are marked as such in the manifest and never tuned to pass a test.

**Done when:** Both models render notes, chords and velocity sweeps offline; tests cover bar modes against beam theory, the $k$-fold decay of the $k$-th harmonic at small amplitude, no intermodulation between keys, and voicing (centred: second harmonic; offset: fundamental); golden vectors are written; the maintainer has clips.
