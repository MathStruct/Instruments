---
title: "T-091 — Physical piano variant: precomputed hammer contact pulses instead of the Newton hammer"
---
# T-091 — Physical piano variant: precomputed hammer contact pulses instead of the Newton hammer

**Status:** open · **Scope:** julia, rust, piano · **Depends on:** [[t-070-model-variants-and-selector|T-070]] (done), [[t-055-profiling-on-the-raspberry-pi-3|T-055]] (Pi measured 2026-12-14)

**Read for that:** [[t-070-model-variants-and-selector|T-070]] (inventory, D2, D6), [[t-058-physical-strings|T-058]] D3, [[t070-variants|T-070 variants]], [[piano-model-file|Piano model file]]

**Pi evidence (2026-12-14).** In [[t070-variants|T-070 variants]], fitted contact blocks reached 11.873 ms at p99.9 against 1.333 ms. Even uncoupled without phantoms took 5.521 ms at p99.9 and exceeded real time after contact. Measure the effect on attack separately from sustained cost.

**What:** T-058 D3 (b) was turned down. Under it, Julia exports per-key, per-velocity-layer force pulses from the coupled hammer, and Rust plays them instead of solving the Newton contact per sample. On the desktop, blocks inside a contact window cost 1.7× those after contact (`pi_passage`, 2026-12-13), and the slowest block of the dense passage is the 40-key strike at block 0. Build the variant as a model variant (T-070 D2): a format addition `hammer.pulse`, resampled at `activate`, with the velocities between layers interpolated. Score it with T-070's D5 table, with special attention to the treble above C4, where single-width pulses failed in T-035.

**Done when:** the variant renders through `--variant` or its own model directory; its row is in [[t070-variants|T-070 variants]] with Pi timings; and its D6 outcome is recorded.
