---
title: "T-092 — Physical piano variant: uncoupled strings with fitted two-stage decay"
---
# T-092 — Physical piano variant: uncoupled strings with fitted two-stage decay

**Status:** open · **Scope:** julia, rust, piano · **Depends on:** [[t-070-model-variants-and-selector|T-070]] (done), [[t-055-profiling-on-the-raspberry-pi-3|T-055]] (the Pi measurement decides whether this is needed)

**Read for that:** [[t-070-model-variants-and-selector|T-070]] (inventory, D2, D6), [[t-058-physical-strings|T-058]] D2, [[t-070-variants|T-070 variants]]

**What:** T-058 D2 (b) was turned down. Under it, the unison strings run uncoupled, each with fitted fast and slow decays, and the bridge only carries the sympathetic resonance. T-070 showed that the strings dominate the physical model's CPU; no soundboard variant changed the real-time factor by more than 2%. This is the largest CPU reduction left among the turned-down options. Its known loss is real una corda. Fit it as a model variant (T-070 D2) on T-061's split and score it with T-070's D5 table.

**Done when:** the variant renders through the tools; its row is in [[t-070-variants|T-070 variants]] with the Pi column filled; and its D6 outcome is recorded.
