---
title: "T-114 — Golden parity measured with culling off; culling's cost pinned by its own test"
---
# T-114 — Golden parity measured with culling off; culling's cost pinned by its own test

**Status:** open · **Scope:** rust, piano · **Depends on:** [[t-096-piano-from-published-physical-measurements|T-096]] (done its exports), [[t-029-quality-levels-and-cost-settings|T-029]]

**Read for that:** [[t-029-quality-levels-and-cost-settings|T-029]] (quality profiles, culling), T-096's *Review and triage* and `docs/evaluation/t096-literature-pianos.md` (the parity note), `crates/piano/src/dsp/quality.rs`, `crates/piano/src/dsp/physical/engine.rs` (culling loop and `set_active_len`), `crates/piano/tests/literature_models_spec.rs`.

**What:** The golden test compares Julia (never culls) with Rust at Ultra (culls a released note's quiet partials, and with them their share of the bridge load). On T-096's MIT plates that differs by up to ~3e-3 of peak (≈ −50 dB), so those four manifests carry a 5e-3 golden budget instead of 1e-4. The engine's behaviour stays (decided 2026-12-19): dropping a culled resonator together with its load keeps the reduced system consistent and passive; keeping only its load would add a memoryless resistor. What changes is the test, which mixes two questions:

1. **Parity with culling off.** `QualityProfile` has `disable_culling`, but outside Reference the settings code forces it to false (`quality.rs`, sanitize, ≈ line 252), and Reference also oversamples 2×. Let `disable_culling` through at Ultra/Custom (default stays false; no change for anyone who does not set it), render every model's golden with it, and hold all models to **1e-4**; set the four MIT manifests (and the generator, `t096_literature_piano.jl`) back to 1e-4.
2. **Culling's cost, its own test.** Ultra against culling-off on the same events, bounded (e.g. ≤ 5e-3 of peak), for the MIT models and `salamander-c5-physical`.

Tests first; the audio thread rule holds (a settings flag only).

**Done when:** every committed physical model passes golden parity at 1e-4 with culling off at block sizes 1/64/513; the culling-cost test passes; MIT manifests at 1e-4; T-096's parity note and this page updated; gates green.
