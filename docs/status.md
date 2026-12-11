---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-077-microphone-model|T-077]] is done: a differentiable microphone model (geometry and $r_0$ gauge, 48-tap fractional delay, first-order directivity, image-source reflections, bounded capsule colour normalised at 1 kHz). Julia `InstrumentsTraining.MicModel` with a synthetic calibration (`training/scripts/t077_mic.jl`), Rust `instruments_dsp::mic` with golden parity. It is not wired into the piano: the shipped models already contain the Salamander microphones and room (the task page says which tensors).

## Next task

[[t-076-room-response|T-076]]: the differentiable stereo room reverb, offline in Julia first. Its gain and delay conventions now come from T-077 ($r_0$ gauge, 24-sample latency). Real-time convolution waits for T-017.

**Read for that:** [[t-076-room-response|T-076]], [[t-077-microphone-model|T-077]] (*Design* and *Result*), [[piano-11-radiation-and-room|Piano radiation and room]].

## Hints for the next session

- T-077's held-out scores are near-circular: the reference shares the coefficient code with the fit. Do not read them as a real calibration. Enzyme reverse mode aborts on objectives over all colour sections; use forward mode as `t077_mic.jl` does.
- The T-075 trial clips stay on the `listening` branch under `t075/`. The decode table is only in `data/t075/decode.csv`.
- The T-022/T-061 blinded scorecards and the T-070 model-selection decisions still need their own listening (*Left over* in [[backlog|Backlog]]).
