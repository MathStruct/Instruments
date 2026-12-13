---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-070-model-variants-and-selector|T-070]] WP2 refitted the v9 convolution
soundboard and D5 strike knock from whole Salamander training notes. The
review fixes preserve the live board tail across same-rate quality swaps,
speed up rate conversion, and cap the offline oracle at 10 seconds.
Both model readers now reject a convolution-fitted attack without its board
response, and the Julia tests cover the correction bounds and gain anchor.

## Next task

T-070 WP3 runs the scorecard and prepares the blinded listening pack. T-078
part C still awaits the Pi 3 measurement.

**Read for that:** [[t-070-model-variants-and-selector|T-070]] Decisions D5–D6,
Implementation design I8, and WP2 implementation, then
[[t-022-evaluation-protocol|T-022]] and [[t-066-performance-error-measure|T-066]].

## Hints for the next session

- The convolution model is `models/piano/salamander-c5-physical-conv/2026-12-13/`.
  Its `fitted` and `board-conv` selections use the same path.
- Score the original model and its ablations from `salamander-c5-physical/2026-12-10/`.
  Use the frozen keys and layers for evaluation. The WP2 fit used only the training split.
- The T-090 DAW check of the editor keyboard’s right-click and Enter popup is with the maintainer.
