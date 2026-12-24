---
title: "E-016 — Fit the Rhodes"
---
# E-016 — Fit the Rhodes

**Status:** open (proposed) · **Scope:** julia, data, epiano · **Depends on:** [[e-009-bar-pickup-reference-model|E-009]], [[e-015-note-analysis-bars-and-pickups|E-015]], [[e-003-data-survey-and-licences|E-003]] (jRhodes3d); published values from [[e-005-values-from-published-sources|E-005]]

**Read for that:** [[electric-piano-12-fitting-to-recordings|Electric piano 12]], [[electric-piano-02-the-rhodes-tine-and-tonebar|Electric piano 02]], [[electric-piano-04-the-rhodes-pickup|Electric piano 04]], [[t-037-keyboard-wide-differentiable-fit|T-037]], [[t-036-differentiable-fit-on-real-notes|T-036]].

**What:** Fit bars (a second fundamental mode only where the recording shows one), hammer pulses, pickup maps, damped rates and the passive network, first per note, then smooth over the keys with per-key deviations. Tine amplitude and pickup width trade off exactly: fix one by measurement or by a stated convention. Answer the questions at the end of [[electric-piano-12-fitting-to-recordings|Electric piano 12]] that concern the Rhodes. Export a model with its licence and attribution.

**Done when:** Errors on held-out notes, velocities and chords are reported per register beside those of the published-values model; measured, fitted and assumed parameters are listed apart; the model loads in Rust with golden parity.
