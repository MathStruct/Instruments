---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-076-room-response|T-076]], identifiable octave wall amplitudes. An A-only ridge toward the broadband wall logits removes the iteration-cap artefacts. B+C now selects third-order images, octave walls and a fixed fade (78/96 combined).

## Next task

[[t-076-room-response|T-076]] remains in progress. The selected fit passes 41/48 on A, 43/48 on B, 35/48 on C and 40/48 on D. D is a second look after its 37/48 score in the distance-gauge step. The misses left are mostly C50 at the placements away from A. The maintainer decides what the piano keeps of the three options (the pipe organ will reuse the model); a fresh fifth placement would be needed for a clean holdout score again. Real-time convolution is T-017.

**Read for that:** [[t-076-room-response|T-076]] (*Design*, *Result*, *Open*), [[t-077-microphone-model|T-077]] (*Design*), [[piano-11-radiation-and-room|Piano radiation and room]].

## Hints for the next session

- `t076_room.jl calibrate` fits eight options on A and ranks on B+C. It renders D only for the selected fit. The A-only ridge is 0.0035 and the octave wall regression verifies convergence under tighter steps and longer runs.
- Use Enzyme forward mode for microphone and room calibration. Evaluate room Jacobians serially.
- The demo uses the selected fit and lives locally in `data/t076/`. The T-075 trial clips stay on the `listening` branch under `t075/`. The decode table is only in `data/t075/decode.csv`.
- The T-022/T-061 blinded scorecards and the T-070 model-selection decisions still need their own listening (*Left over* in [[backlog|Backlog]]).
