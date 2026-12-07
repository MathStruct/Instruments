---
title: "T-051 — Experiment: Salamander's v1 and v2 as excitation layers of their own, compared with T-035's tilt law"
---
# T-051 — Experiment: Salamander's v1 and v2 as excitation layers of their own, compared with T-035's tilt law

**Status:** done · **Area:** julia, piano · **Depends on:** T-035

**Read for that:** [[t-035-velocity-timbre|T-035]] (D1, *Outcome*), [[t-050-shaped-velocity-response|T-050]] (D1 c), [[t-037-keyboard-wide-differentiable-fit|T-037]] and [[t-038-slow-tail-beyond-six-seconds|T-038]] (the refits this needs, their run times), [[t-007-modal-reference-piano|T-007]] H3.

**Why:** T-035 (D1 a) models the soft range below the model's first layer (MIDI 40) with two numbers: a level slope (T-050) and a spectral tilt per velocity step. The more faithful alternative, decided to be run later as an experiment (maintainer, 2026-12-04): fit Salamander's layers v1 (MIDI 13.5) and v2 (30.5) like the four layers the model has, and see how much the tilt law misses.

**What:** refit the excitation of v1 and v2 on the sampled keys (T-037/T-038's pipeline with the rates held at the existing fit; hours, run detached); build an experimental model with six layers (not committed as the shipped model unless the experiment says so); compare per partial and per key against the tilt-law model at v1 and v2 (onset levels per partial, T-035's tilt, T-050's band level) and in the audio (renders next to the recordings); report the model size and engine cost (+25–50 % excitation table, one more layer lookup).

**Done when:** the comparison table (per key: per-partial RMS error of both models at v1 and v2, the tilt and band-level errors) and a listening note are on this page, with a recommendation whether the six-layer model replaces the tilt law (then a follow-up task to ship it) or not.

## Method (2026-12-07; the page's *What* made concrete, no new decision)

The T-037/T-038 checkpoints (`data/t037/`, `data/t038/`) are not on every machine; the refit starts from the committed curves only.

1. **T-037 stage B0 for v1 and v2** on T-037's 30 keys (`prepare(note, vel)`, its decimation and windows): no stage A, the start is the T-006 one (`θ0`), the four laws held at T-037's final curves (`t037_curves.toml` → `curve_laws`), 150 steps.
2. **T-038 stage EB0** on those: `prepare_tail` (EDGES, the fade rule G7), the rates held at `t038_curves.toml` including G5's deviations, the level start from key 81 (H9), 150 steps; amplitudes and phases free, the onsets held at step 1's as T-038 holds them.
3. **Export** in `t038_partials.csv`'s columns to `training/results/salamander/t051_partials.csv`; T-062's step 3 (fast amplitudes of partials 1–2, its rate law held) on the new samples.
4. **The six-layer model**: layers v1, v2, v4, v8, v12, v16 at MIDI 13.5, 30.5, 40, 60.5, 92.5, 124; below v1 T-050's slope and T-035's tilt from v1; the attack (T-063), contact and dampers the same functions as the shipped model, so the two models differ only in the excitation below MIDI 40. Built to `data/t051/model/`, not committed.
5. **Comparison** at v1 and v2, per key and mic, against T-006's `partials.csv` (onset level per partial; partials above their floor): the per-partial RMS error of both models, the tilt (slope of level against log2 n relative to v4) and the band level (harmonics 1–6, T-050's measure); renders of C2, C4, A4, F#5 at velocities 13 and 30 from both models beside the recordings (`data/t051/renders/`); the model's size and the engine's excitation table growth.

Driver: `training/scripts/t051_soft_layers.jl` (`fit`, `model`, `compare`, `smoke`); checkpoints in `data/t051/`. Since T-064 `model` also writes the four-layer tilt-law model to `data/t051/four/` (version `…-t051-four`), which `compare` reads: run `model` before `compare`.

**Deviations from the method, found while running it:** EB0 holds the onsets at B0's, as T-038 does (the method first said "free"). Three soft samples needed guards: T-036's start values took the log of a negative prompt-minus-slow rate when σs < 1e-3 (fixed in `t036_fit_real_note.jl`; every earlier case gives the same value), and for A0 v1 and F#7 v1 B0 put the onset ~0.25 ms before the window, so the fast refit starts at the window. The per-partial RMS uses only the partials the model has (a recorded partial above its count would add the same floor term to both models; GLM's review).

## Result (2026-12-07)

The refit ran on this machine in ~15 min (8 threads; B0 dominates, 40–160 s per sample). Six-layer model `data/t051/model/` (not committed): **3.17 MB against 2.31 MB (+37 %)**; the engine needs no change (the layer count is read from the model, and a note still blends two layers). Tables: `t051_partials.csv`, `t051_fast.csv`, `t051_compare.csv` in `training/results/salamander/`.

**The metric's floor.** The per-partial onset RMS compares the model with T-006's own onset estimates, which disagree with the T-037/T-038 fits even on a layer the model was fitted on: the shipped model at **v4** gives 15.5 / 11.0 / 5.2 / 5.6 dB (registers below). A soft layer modelled as well as the fitted layers should land there.

Medians per register (both mics; RMS and band error in dB, tilt error in dB per octave; tilt law = the shipped model):

| Register | v4 floor | v1 RMS tilt law / six | v2 RMS tilt law / six | v1 tilt err | v2 tilt err | v1 band err | v2 band err |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| A0–G#2 | 15.5 | 17.6 / 14.5 | 14.3 / 15.1 | −0.5 / 0.8 | −0.4 / 0.6 | −2.4 / −0.3 | −0.3 / −0.1 |
| A2–B3 | 11.0 | 17.1 / 9.9 | 9.9 / 6.9 | 2.1 / 0.8 | 0.1 / −0.5 | −1.6 / −0.6 | 0.2 / −0.1 |
| C4–F#5 | 5.2 | 9.6 / 6.0 | 9.3 / 5.3 | 0.8 / −0.6 | 1.5 / −1.5 | −3.6 / −2.0 | −2.0 / −2.1 |
| G5–C8 | 5.6 | 8.8 / 6.6 | 7.6 / 7.2 | −1.9 / −0.3 | −6.4 / −7.2 | 0.9 / −1.6 | 0.9 / −2.4 |

- **The six layers reach the fitted layers' accuracy at v1 and v2** (at most 1.6 dB above the v4 floor in any register, below it in A2–B3). Against the six layers, the tilt law is 3.6–7.2 dB worse at v1 from A2 to F#5, 3–4 dB worse at v2 there, 2.2 / 0.4 dB worse in the treble, and in the low bass 3 dB worse at v1 and 0.8 dB *better* at v2.
- **Tilt and band level** are close for both. The six layers are better at v1 below C6 (band level −2.4 → −0.3 dB in the bass, −3.6 → −2.0 in the middle) and worse in the treble (band level +0.9 → −1.6/−2.4 dB). The treble v2 tilt error (−6 to −7) is the same in both models, so it comes from the v4 reference and the few partials there, not from either law.

Per key (mean of the two mics, tilt law / six):

| Key | v1 RMS tilt / six | v1 tilt err tilt / six | v1 band err tilt / six | v2 RMS tilt / six | v2 tilt err tilt / six | v2 band err tilt / six |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| A0 | 19.9 / 22.4 | nan / nan | -2.0 / 0.7 | 17.1 / 15.6 | nan / nan | 1.9 / 1.1 |
| C1 | 27.8 / 25.9 | 3.8 / 8.9 | -12.0 / -10.9 | 15.8 / 16.9 | -0.8 / 2.8 | -5.8 / -10.6 |
| D#1 | 18.2 / 16.7 | -2.2 / 0.9 | -9.9 / -3.4 | 37.7 / 37.3 | 1.4 / 2.3 | -5.0 / 2.0 |
| F#1 | 14.3 / 13.1 | 3.0 / 3.1 | -0.1 / 0.1 | 15.0 / 15.7 | -1.3 / -1.3 | -0.3 / -1.7 |
| A1 | 29.1 / 26.4 | -1.8 / -2.0 | -1.8 / 3.4 | 12.9 / 10.1 | -2.1 / -1.1 | 1.2 / 1.7 |
| C2 | 16.5 / 21.9 | -0.5 / 0.5 | -0.4 / -2.6 | 16.6 / 17.8 | -1.2 / 0.3 | -0.5 / -3.1 |
| D#2 | 20.3 / 14.5 | -1.4 / 0.7 | -5.8 / 5.4 | 59.1 / 58.1 | 0.9 / 1.2 | -0.6 / 1.0 |
| F#2 | 10.6 / 8.2 | 2.4 / 2.6 | -1.9 / -0.5 | 12.0 / 11.3 | 1.1 / 2.1 | -0.4 / -1.4 |
| A2 | 11.9 / 7.7 | 5.8 / -0.3 | -1.6 / -7.4 | 15.6 / 14.6 | -0.7 / -0.3 | -0.6 / 5.9 |
| C3 | 14.4 / 6.2 | 2.1 / 2.6 | -0.6 / -0.5 | 10.0 / 9.8 | 1.2 / 0.3 | 0.1 / -0.8 |
| D#3 | 20.1 / 11.1 | -4.0 / -1.8 | -2.2 / 1.1 | 13.7 / 13.6 | 0.1 / -1.5 | 0.2 / 0.8 |
| F#3 | 18.4 / 10.2 | -1.6 / 1.1 | -5.7 / -1.8 | 6.0 / 4.1 | 0.2 / -0.2 | -3.2 / -2.2 |
| A3 | 17.3 / 15.3 | 7.9 / 4.8 | -0.0 / 0.2 | 9.9 / 6.1 | 2.3 / -1.5 | 1.4 / -0.3 |
| C4 | 9.1 / 3.6 | -2.0 / -0.1 | -6.3 / -3.0 | 9.6 / 8.8 | 0.1 / -0.6 | -3.4 / -3.1 |
| D#4 | 11.5 / 10.1 | 0.0 / 0.8 | -2.1 / 1.8 | 4.2 / 3.4 | -0.4 / -0.9 | -0.9 / 0.7 |
| F#4 | 17.4 / 19.2 | -3.2 / -5.9 | -0.4 / 1.0 | 14.3 / 12.2 | 1.7 / -3.7 | 1.7 / 0.1 |
| A4 | 11.6 / 12.3 | -0.2 / -2.6 | -5.0 / -3.5 | 8.5 / 5.3 | 2.5 / -0.2 | -3.6 / -3.1 |
| C5 | 8.7 / 8.2 | 1.7 / -0.4 | -2.2 / -2.2 | 11.3 / 5.3 | 1.3 / -2.4 | -1.4 / -3.0 |
| D#5 | 7.9 / 3.2 | -0.3 / -3.0 | -7.2 / -2.3 | 8.6 / 4.2 | 0.2 / -4.7 | -2.3 / -2.0 |
| F#5 | 11.0 / 7.3 | 4.1 / 3.1 | -3.1 / -3.2 | 8.7 / 7.6 | -0.4 / -2.7 | -2.2 / -3.5 |
| A5 | 7.1 / 6.3 | 1.0 / 1.5 | 4.4 / 1.3 | 10.3 / 9.5 | -6.4 / -7.3 | 4.5 / 2.3 |
| C6 | 8.6 / 6.0 | 2.4 / -0.4 | -6.9 / -2.6 | 10.1 / 8.4 | -5.6 / -5.4 | -5.6 / -3.9 |
| D#6 | 9.3 / 9.1 | -6.0 / -2.3 | 1.9 / -1.5 | 12.4 / 10.5 | -8.7 / -5.5 | 3.6 / -1.0 |
| F#6 | 11.2 / 11.7 | -3.3 / -0.2 | 3.3 / -1.8 | 6.9 / 7.8 | nan / nan | -0.3 / -3.5 |
| A6 | 21.6 / 20.8 | nan / nan | -7.2 / -4.1 | 8.0 / 7.9 | nan / nan | -4.2 / -3.7 |
| C7 | 8.3 / 8.7 | nan / nan | -3.4 / -3.4 | 14.1 / 14.0 | nan / nan | 1.3 / -2.5 |
| D#7 | 10.6 / 7.4 | nan / nan | 1.7 / -4.7 | 7.2 / 6.2 | nan / nan | -4.6 / -4.2 |
| F#7 | 12.4 / 11.2 | nan / nan | 0.4 / -0.8 | 7.1 / 6.0 | nan / nan | 2.3 / -0.0 |
| A7 | 24.8 / 3.8 | nan / nan | 17.8 / 2.0 | 2.9 / 5.5 | nan / nan | 4.3 / -2.2 |
| C8 | 1.5 / 2.0 | nan / nan | 13.3 / 12.6 | 4.2 / 5.1 | nan / nan | 13.2 / 13.0 |

**Listening** (open, the maintainer's): `data/t051/renders/` in the `Instruments-codex` worktree, C2, C4, A4 and F#5 at MIDI 13 and 30 from both models, beside the recordings v1/v2 (`<note>_midi<v>_{shipped,six}.wav`, `<note>v<l>_recording.wav`).

**Recommendation (pending the listening):** replace the tilt law with the six layers in a follow-up task. They bring v1 and v2 to the accuracy the model has where it was fitted, at +37 % model size and no engine change. The tilt law is not far off in the low bass and at v2; its error is largest at v1 from A2 to F#5. The follow-up would commit the model (format unchanged, new model directory), refresh golden vectors and demos, and decide whether T-035's tilt stays below v1 (it acts only below MIDI 13.5 then).

## Decision (maintainer, 2026-12-07)

Listened to the renders: **ship the six layers.** Follow-up [[t-064-ship-six-layers|T-064]].
