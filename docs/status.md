---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-070-model-variants-and-selector|T-070]] WP1 implemented the physical engine
selector, feed-forward board, strike-knock and phantom ablations, and render
tool options. The WP1 review fixed low-mode radiation and phantom routing in
`board-ff` and added validation for replacement attack velocity knots. The fitted
path still uses the committed golden vectors.

## Next task

T-070 WP2 adds the convolution soundboard and its fitted response (I4–I6).
WP3 records the scorecard and listening results. T-078 part C is still waiting
for the Pi 3 measurement.

**Read for that:** [[t-070-model-variants-and-selector|T-070]] Decisions D3–D4 and
Implementation design I4–I6, including the feed-forward impulse-response oracle,
plus the task’s *Read for that* references.

## Hints for the next session

- `board-conv` already parses and is refused at construction. Add the board response
  and `fitted_for_board` validation when implementing format v9.
- Run the WP2 impulse-response comparison with phantoms off. The formerly
  coupled `board-ff` modes receive transverse bridge force only.
- The plugin calls `PianoEngine::new` for the fitted path. The tools choose variants
  before preparing or rendering with the engine.
- The T-090 DAW check of the editor keyboard’s right-click and Enter popup is
  still with the maintainer.
