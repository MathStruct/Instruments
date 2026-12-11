---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-075-treble-diagnosis|T-075]] is done. The downward-tuning cutoff fix in both piano engines resolved the upper-register complaint. In blinded listening the maintainer could not tell the clips from the original, so none of the experimental model edits was adopted. Results: [[t075-treble|Upper-register diagnosis]]. The demo renders also got a fixed gain per piece, so the quiet pieces are louder ([[t-040-demo-renders|T-040]]).

## Next task

[[t-077-microphone-model|T-077]]: a differentiable model of microphone position and response. It has no open dependency. [[t-076-room-response|T-076]] (the room reverb) can start offline, but it needs T-017 before it can run in real time.

**Read for that:** [[t-077-microphone-model|T-077]], [[piano-11-radiation-and-room|Piano radiation and room]], [[treble-review|Treble review]].

## Hints for the next session

- The T-075 trial clips stay on the `listening` branch under `t075/`. `scripts/publish-demos.sh` keeps them. The decode table is only in `data/t075/decode.csv`.
- The nine top keys without their own Salamander strike (MIDI 95, 97, 98, 100, 101, 103, 104, 106, 107) are still unvalidated against the same piano.
- The T-022/T-061 blinded scorecards and the T-070 model-selection decisions still need their own listening (*Left over* in [[backlog|Backlog]]).
