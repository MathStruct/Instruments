---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-076-room-response|T-076]], first step (in progress): Julia `InstrumentsTraining.RoomModel` (T-077's microphone model for the direct and early part, plus an energy-normalised late tail of seeded noise in eight LR4 octave bands with positive decay times, levels gauged at 1 kHz and a faded onset; Enzyme gradients), a calibration against an independent shoebox image-source room (`training/scripts/t076_room.jl`), and Rust `instruments_dsp::room` (identical response, golden parity 9e-10, direct-form streaming without allocation; not real-time for long tails). Fitted placement A passes 42 of 48 limits, held-out B 35 of 48.

## Next task

[[t-076-room-response|T-076]] stays open on B's misses (mostly C50; *Open* on the task page lists the candidates). Ask the maintainer whether to continue it or close it with the misses recorded and go on; real-time convolution is T-017.

**Read for that:** [[t-076-room-response|T-076]] (*Design*, *Result*, *Open*), [[t-077-microphone-model|T-077]] (*Design*), [[piano-11-radiation-and-room|Piano radiation and room]].

## Hints for the next session

- T-076 calibration uses an independent image-source shoebox (`training/scripts/t076_room.jl calibrate`), fitting placement A and scoring B. The remaining misses are mostly clarity (C50), see the task page's *Open*. The dry/wet clips are local in `data/t076/` (`t076_room.jl demo` rewrites them).
- T-077's held-out scores mostly measure optimiser convergence and fractional delay. Use forward mode for microphone and room calibration.
- The T-075 trial clips stay on the `listening` branch under `t075/`. The decode table is only in `data/t075/decode.csv`.
- The T-022/T-061 blinded scorecards and the T-070 model-selection decisions still need their own listening (*Left over* in [[backlog|Backlog]]).
