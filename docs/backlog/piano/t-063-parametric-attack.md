---
title: "T-063 — Parametric attack: the knock and ring as filtered noise (format v5)"
---
# T-063 — Parametric attack: the knock and ring as filtered noise (format v5)

**Status:** open · **Area:** julia, rust, piano · **Depends on:** T-012 (done), T-062

**Read for that:** [[t-012-spike-soundboard-radiation-responses|T-012]] (*What 2*, *What 6*, *Decision*), [[piano-model-file|Piano model file]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[piano-13-real-time-implementation|Piano 13]], [[piano-notes|Piano notes]].

**What:** the measured model has no knock and ring after the strike: 15–35 dB below the note from A0 to F#5 but most of the attack from G5 up (T-012 What 2; attack error 9.3 dB at G5–C8). A recorded attack sample would bring it to 5.2 dB but is a recording, which ADR-0007 keeps out of the repository. Decided by the maintainer with T-012 (2026-12-07): a **parametric attack**:

1. **Fit:** per sampled key, layer and mic, the residual's (T-012 What 1, D3′) third-octave band envelopes over the first 0.5 s, masked between the partials, on a fixed time grid; dB interpolated over the keys from the 30 sampled keys.
2. **Resynthesis (Julia reference):** per note-on, filtered noise per band and mic, its level following the envelope (between the layers in dB, as the excitation), from a deterministic noise source so that the Rust engine can match the golden vectors.
3. **Re-measure** against (a) and (b) with T-012 What 6's 0–0.3 s envelope error, before the engine part; the decision whether to build it waits for that.
4. **Format v5:** the envelope table and its grids in the model file (writer, validator, Rust reader), with T-058's physical model moving to v6.
5. **Engine:** the noise filterbank per channel, shared by the notes, allocation-free on the audio thread; golden vectors; plugin gates; demo renders.

Open design questions (decided on this page before step 4): band set and time grid, the table's size (P-003), the noise source and its filters, and how the attack's level follows velocity below the first layer.

**Done when:** steps 1–3 are on this page with the comparison; if built, the v5 model is the plugin's, all gates green (Rust, Julia, bundle + clap-validator), demos refreshed, P-005 updated.
