---
title: "E-015 — Note analysis that tells bar modes from pickup harmonics"
---
# E-015 — Note analysis that tells bar modes from pickup harmonics

**Status:** open (proposed) · **Scope:** julia, epiano · **Depends on:** [[e-003-data-survey-and-licences|E-003]]; to finish, [[e-009-bar-pickup-reference-model|E-009]] (synthetic notes), and [[e-010-clavinet-reference-model|E-010]] for the Clavinet

**Read for that:** [[electric-piano-12-fitting-to-recordings|Electric piano 12]] (steps 1–2), [[electric-piano-02-the-rhodes-tine-and-tonebar|Electric piano 02]], [[t-006-per-note-analysis-of-salamander|T-006]].

**What:** The piano's analysis takes every partial for a string mode. Here harmonics come from the pickup and the inharmonic ping from the bar. Extend the shared `NoteAnalysis` so that it finds per note: onset and level, $f_0$, the two-stage or beating fundamental, upper bar modes, and harmonic envelopes against the fundamental's (the scan of the pickup curve). For the Clavinet: stiff-string partials, the pickup comb, and the release.

**Done when:** On synthetic notes from the reference models the true parameters come back within stated errors, with noise and hum added; the piano's results are unchanged; tables and plots exist for the chosen recordings.
