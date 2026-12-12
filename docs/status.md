---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-076-room-response|T-076]] is done: the differentiable stereo room (T-077's microphone model with up to third-order wall images and octave-dependent walls, plus an energy-normalised octave-band noise tail; wet gain gauged at 1 m), fitted to an independent shoebox and chosen on two placements. The fresh holdout E meets 30 of 48 limits: decay times and curves transfer, the early-to-late balance (C50) does not (*Conclusion* on its page). Rust `instruments_dsp::room` has golden parity but streams in direct form (8.9 ms peak per 128-frame block). New: [[t-078-room-in-the-products|T-078]] and [[t-079-ssm-reverb|T-079]].

## Next task

[[t-078-room-in-the-products|T-078]] part A: room versions of the demo renders at best quality (offline), beside the dry ones. Parts B (plugin, reverb off by default) and C (standalone, latency/quality compromise as default) wait for T-017, which comes next after part A.

**Read for that:** [[t-078-room-in-the-products|T-078]], [[t-076-room-response|T-076]] (*Design*, *Conclusion*), [[t-040-demo-renders|T-040]].

## Hints for the next session

- T-076's selected room: `training/results/t076/parameters.csv` (A fit, third order, octave walls, 10 ms fade); `t076_room.jl rust-setup` writes it for Rust (`crates/dsp/tests/support/room_setup.rs` reads it).
- Use Enzyme forward mode for microphone and room calibration. Evaluate room Jacobians serially.
- The demo uses the selected fit and lives locally in `data/t076/`. The T-075 trial clips stay on the `listening` branch under `t075/`. The decode table is only in `data/t075/decode.csv`.
- The T-022/T-061 blinded scorecards and the T-070 model-selection decisions still need their own listening (*Left over* in [[backlog|Backlog]]).
