---
title: "T-066 — Measure the model on performances: where notes in context sound wrong, before fitting anything to them"
---
# T-066 — Measure the model on performances: where notes in context sound wrong, before fitting anything to them

**Status:** open · **Scope:** julia, piano · **Depends on:** T-014, T-048

**Read for that:** [[piano-12-fitting-to-recordings|Piano 12]] (*Data*, *Step 4*), [[t-012-spike-soundboard-radiation-responses|T-012]] (*What 6*: the band-envelope error), [[t-048-maestro-velocity-calibration|T-048]] (MAESTRO data, the velocity preset), [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[piano-notes|Piano notes]].

**Why:** every parameter is fitted on Salamander's single notes. What music adds is not measured yet: overlapping and repeated notes, the sustain pedal, sympathetic resonance, releases in context. Fitting the per-note tables on performances would make them worse, since overlapping notes share partials and cannot be separated. And MAESTRO is a different piano, room and set of mics. Its audio can still show *where* the model goes wrong in context, and by how much. That should be known before T-056 (sympathetic resonance), T-058 (physical strings) and T-061 (fit and validate, M5) decide what to build and fit.

**What:**

1. **Render:** a few MAESTRO performances (T-048's subset; MIDI with pedals) through the current engine with the MAESTRO velocity preset, at 48 kHz.
2. **Error over time:** T-012 *What 6*'s band-envelope error between render and recording, in short frames, after aligning levels per band over the whole piece. The aim is not to match MAESTRO's instrument, only to see where the error changes.
3. **Split by context:** label each frame from the MIDI:
   - isolated note (nothing else sounding);
   - overlapping notes;
   - same key re-struck while it still sounds;
   - sustain pedal down or up;
   - half-pedal;
   - after a release.

   Report each context's error *minus* the isolated notes' error on the same recording. The piano, the room and the mics are common to both, so what remains is what context costs the model.
4. **Listen:** short excerpts of the worst contexts, render beside recording, for the maintainer.
5. **Outcome:** a table of context against excess error, and which task each finding goes to (T-056, T-057, T-058, T-061, or a new one). Nothing is fitted and no model is changed in this task.

**Licence:** MAESTRO audio stays in `data/` and is never committed. Renders and excerpts of MAESTRO pieces are CC BY-NC-SA 4.0 (ADR-0007, point 5): kept out of `main`, or on `listening` beside the demos with that licence.

**Done when:** the context-against-excess-error table is on this page for at least three performances, with excerpts for the worst two contexts. The maintainer has listened to them, and each finding names its follow-up task.
