---
title: "T-085 — Piano models fitted from MAPS and MAESTRO, with the keys the recordings lack filled in"
---
# T-085 — Piano models fitted from MAPS and MAESTRO, with the keys the recordings lack filled in

**Status:** open (D1–D5 proposed, waiting for the maintainer) · **Area:** julia, data, piano · **Depends on:** [[t-061-fit-and-validate|T-061]] (done), [[t-014-dataset-download-scripts|T-014]] (done); part B after part A; [[t-070-model-variants-and-selector|T-070]] for which model kinds get fitted

**Read for that:** [[t-014-dataset-download-scripts|T-014]] (what of MAPS and MAESTRO is on disk), [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[t-061-fit-and-validate|T-061]] (fit with held-out keys, `PhysicalCurveParam`), [[t-007-modal-reference-piano|T-007]] (H3: interpolation over keys and layers), [[t-048-maestro-velocity-calibration|T-048]], [[t-066-performance-error-measure|T-066]] (MAESTRO notes by context), [[piano-model-file|Piano model file]], [[piano-notes|Piano notes]].

**Why:** every piano model so far is fitted from Salamander, one instrument. The maintainer wants models from MAPS and MAESTRO too (2026-12-12): two more pianos (MAPS's two Disklavier setups `ENSTDkCl` close and `ENSTDkAm` ambient) and MAESTRO's Disklaviers at the Piano e-Competition, with many velocities. Neither covers every key at every velocity in isolation, so the keys and velocities that were not played must come from the model.

## What

- **Part A — MAPS:** fit from `ISOL` (isolated notes, the repeated and chromatic subsets) of both setups, check on `RAND`/`UCHO` chords and `MUS` pieces with T-022/T-066's measures. Two model directories, e.g. `maps-enstdkcl-physical` and `maps-enstdkam-physical`.
- **Part B — MAESTRO:** notes cut from performances where they sound alone long enough (T-066's context split: onset, no other onset for > 0.5 s, pedal state known), per recording year (one setup per year). One model per chosen year (D3).
- **Filling the gaps** (D2): the physical model's per-key parameters are smooth curves over the key (T-061), so a key never recorded gets its parameters from the curves; velocities between and beyond the recorded ones come from the hammer model. Measured: leave-key-out and leave-velocity-out errors as in T-007 and T-061.
- **Shipping:** CC BY-NC-SA, so separate downloads, never compiled into the plugin (ADR-0007); the plugin and standalone already load a model directory. A preset per model naming it (T-019 format) so players choose it from the preset list.

## Decisions (proposed, waiting for the maintainer)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Which model kind | (a) **`physical` first (it fills keys and velocities from its structure), `measured-modal` only if T-070 keeps it**; (b) both always | **(a)**: `measured-modal` interpolates partial amplitudes over keys, which T-007 measured as poor over 6 semitones |
| **D2** | How missing keys are filled | (a) **the physical fit over all keys at once with curve parameters (T-061), unrecorded keys from the curves**; (b) fit recorded keys alone, interpolate parameters afterwards; (c) render missing keys from the Salamander model scaled to the target piano | **(a)**: it already worked on Salamander's 58 unsampled keys; (c) mixes two pianos and two licences |
| **D3** | Which MAESTRO pianos | (a) **one year first (the one with most clean isolated notes and a lossless file), more if it works**; (b) all ten years | **(a)**: one piano proves the note extraction; MAESTRO audio beyond T-014's subset is read from the zip by range requests |
| **D4** | Room and microphones | (a) **the room and mic set-up of each recording stays in the model as it is for Salamander (per-mic gains), the T-076 room left off for these models by default**; (b) dereverberate | **(a)**: MAPS `ENSTDkAm` and MAESTRO are already reverberant; adding our room counts it twice |
| **D5** | Order | (a) **A (MAPS) is its own step and commit; B starts after A's scores** | (a) |

## Done when

- Model directories for both MAPS setups (part A) and at least one MAESTRO year (part B) pass format checks and golden vectors.
- Scores in `docs/evaluation/t085-maps-maestro.md`: held-out keys and velocities, T-066's contexts on held-out pieces, compared with the Salamander model on the same measures.
- A blinded T-022 pack with the new models; each model's licence and sources in its manifest; a download page in [[releases|Releases]].
