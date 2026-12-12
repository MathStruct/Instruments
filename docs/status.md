---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-078-room-in-the-products|T-078 part A]] is done: each demo piece has a full-tail, RMS-matched room version (T-076 selected room, FFT overlap-add) beside the unchanged dry render, published on `listening` in `demos/current/room/`. Parts B and C depend on T-017.

## Next task

T-017, zero-latency partitioned convolution for the real-time room and other convolution responses. Start with its task page in `backlog/core-engine/`.

**Read for that:** [[backlog-core-engine|Core engine backlog]] (T-017), [[t-076-room-response|T-076]] (*Design* and *Conclusion*), [[t-078-room-in-the-products|T-078]], [[plugin-formats|Plugin formats]].

## Hints for the next session

- `RoomSetup::parse` reads the Julia `rust-setup` export. The demo embeds placement A at 48 kHz in `crates/demos/data/room-t076.txt`. The offline renderer uses FFT overlap-add.
- T-076's fresh holdout E meets 30 of 48 limits. Decay times and curves transfer, with the largest errors in the early-to-late balance. See its *Conclusion*.
- Use Enzyme forward mode for microphone and room calibration. Evaluate room Jacobians serially.
- The T-075 trial clips are on the `listening` branch under `t075/`. The decode table lives in `data/t075/decode.csv`.
- The T-022/T-061 blinded scorecards and the T-070 model-selection decisions still need their own listening (*Left over* in [[backlog|Backlog]]).
