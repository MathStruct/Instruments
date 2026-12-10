---
title: "T-022 baseline — measured-modal and physical v8"
---
# T-022 baseline — measured-modal and physical v8

Frozen [[t-022-evaluation-protocol|T-022]] comparison of `salamander-c5/2026-12-09` and `salamander-c5-physical/2026-12-09`. Both ran through the Rust piano engine.

## Salamander · CC BY 4.0

There are 116 held-out notes, 20 notes in the five-key validation slice, and 464 centroid measurements. The per-note, velocity sweep, register and held-out-key results are in `training/results/salamander/t022_*`. Source recordings are Salamander Grand Piano V3 by Alexander Holm (CC BY 3.0).

| Metric | measured-modal | physical |
| --- | ---: | ---: |
| Raw MRSTFT (dB) | 4.61 | 7.42 |
| Gain-aligned MRSTFT (dB) | 4.72 | 7.52 |
| Partial frequency MAE (cents) | 5.86 | 6.46 |
| Early decay-rate MAE (1/s) | 1.18 | 1.89 |
| Mid decay-rate MAE (1/s) | 0.61 | 0.86 |
| Velocity-sweep centroid MAE (cents) | 122.07 | 376.29 |
| Five-key slice gain-aligned MRSTFT (dB) | 3.97 | 7.63 |

## MAESTRO · CC BY-NC-SA 4.0

The ten frozen performances use the T-066 velocity preset. Piece results and pooled context costs are in `training/results/maestro/t022_*`. Source recordings and MIDI are from MAESTRO v3.0.0 by Hawthorne et al.

| Metric | measured-modal | physical |
| --- | ---: | ---: |
| Gain-aligned MRSTFT (dB) | 5.93 | 7.75 |
| Third-octave envelope MAE (dB) | 3.96 | 6.15 |

## Blinded listening pack

The local pack at `data/t022/baseline-2026-12-10/` contains 16 isolated-note ABX trials against the physical candidate and 12 MUSHRA items comparing both models. It includes 108 aligned, loudness-matched PCM24 clips. The baseline listener session is pending. See [[piano-notes|Piano notes]] for playback and scoring.

Open the runner with `python3 scripts/listening-test.py data/t022/baseline-2026-12-10`.
