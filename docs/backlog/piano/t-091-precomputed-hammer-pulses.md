---
title: "T-091 — Physical piano variant: precomputed hammer contact pulses instead of the Newton hammer"
---
# T-091 — Physical piano variant: precomputed hammer contact pulses instead of the Newton hammer

**Status:** done (2026-12-14, listening pending) · **Scope:** julia, rust, piano · **Depends on:** [[t-070-model-variants-and-selector|T-070]] (done), [[t-055-profiling-on-the-raspberry-pi-3|T-055]] (Pi measured 2026-12-14)

**Read for that:** [[t-070-model-variants-and-selector|T-070]] (inventory, D2, D6), [[t-058-physical-strings|T-058]] D3, [[t070-variants|T-070 variants]], [[piano-model-file|Piano model file]]

**Pi evidence (2026-12-14).** In [[t070-variants|T-070 variants]], fitted contact blocks reached 11.873 ms at p99.9 against 1.333 ms. Even uncoupled without phantoms took 5.521 ms at p99.9 and exceeded real time after contact. Measure the effect on attack separately from sustained cost.

**What:** T-058 D3 (b) was turned down. Under it, Julia exports per-key, per-velocity-layer force pulses from the coupled hammer, and Rust plays them instead of solving the Newton contact per sample. On the desktop, blocks inside a contact window cost 1.7× those after contact (`pi_passage`, 2026-12-13), and the slowest block of the dense passage is the 40-key strike at block 0. Build the variant as a model variant (T-070 D2): a format addition `hammer.pulse`, resampled at `activate`, with the velocities between layers interpolated. Score it with T-070's D5 table, with special attention to the treble above C4, where single-width pulses failed in T-035.

**Done when:** the variant renders through `--variant` or its own model directory; its row is in [[t070-variants|T-070 variants]] with Pi timings; and its D6 outcome is recorded.

## Result

Keep the model for renders under T-070 D6. On the Pi 3 the median 10-note attack fell 24% (32.700 to 24.909 ms). After contact the same 256 frames took 24.048 ms, still 4.5 times the budget. The soft-pedal context worsened by 0.95 dB. Player defaults stay unchanged. See [[t070-variants|the scorecard]] for treble, listening and CPU results.

Rebuild with `julia --project=training -t 8 training/scripts/t091_pulses.jl models/piano/salamander-c5-physical/2026-12-10 OUT`. Pass `--model models/piano/salamander-c5-physical-pulse/2026-12-14` to the render tools or `pi_passage`. The [[piano-model-file|v11 contract]] fixes the grid for this experiment. All 1,496 traces finish inside the window (last nonzero sample index 297). The exported model preserves the fitted string, board and knock tensors so the comparison isolates the hammer.

### Review

Gemini and GLM reviewed the diff. Restricted direct construction of the pulse table, guarded the final resampling tap and isolated the wrong-shape test from the nonfinite-value test. The strike rejects nonfinite velocity before layer selection. Checked that level applies once and that the pulse branch skips only the hammer integration. Julia reference audio matched Rust at blocks 1, 64 (four threads) and 513 under the allocation guard.

Two extra opt-level 1 measured-engine thread comparisons exceeded 1e-5 on both this change and unmodified `aea5cb3` (`measured_every_quality_level_matches_one_thread`, `measured_sympathetic_on_and_off_match_one_thread`). The standard suite passed. No tolerance changed.
