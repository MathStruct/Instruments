---
title: "T-114 — Golden parity measured with culling off; culling's cost pinned by its own test"
---
# T-114 — Golden parity measured with culling off; culling's cost pinned by its own test

**Status:** done (2026-12-21) · **Scope:** rust, piano · **Depends on:** [[t-096-piano-from-published-physical-measurements|T-096]] (done), [[t-029-quality-levels-and-cost-settings|T-029]]

**Read for that:** [[t-029-quality-levels-and-cost-settings|T-029]] (quality profiles, culling), T-096's *Review and triage* and `docs/evaluation/t096-literature-pianos.md` (the parity note), `crates/piano/src/dsp/quality.rs`, `crates/piano/src/dsp/physical/engine.rs` (culling loop and `set_active_len`), `crates/piano/tests/literature_models_spec.rs`.

**What:** The golden test compares Julia (never culls) with Rust at Ultra (culls a released note's quiet partials, and with them their share of the bridge load). On T-096's MIT plates that differs by up to ~3e-3 of peak (≈ −50 dB), so those four manifests carry a 5e-3 golden budget instead of 1e-4. The engine's behaviour stays (decided 2026-12-19): dropping a culled resonator together with its load keeps the reduced system consistent and passive; keeping only its load would add a memoryless resistor. What changes is the test, which mixes two questions:

1. **Parity with culling off.** `QualityProfile` has `disable_culling`, but outside Reference the settings code forces it to false (`quality.rs`, sanitize, ≈ line 252), and Reference also oversamples 2×. Let `disable_culling` through at Ultra/Custom (default stays false; no change for anyone who does not set it), render every model's golden with it, and hold all models to **1e-4**; set the four MIT manifests (and the generator, `t096_literature_piano.jl`) back to 1e-4.
2. **Culling's cost, its own test.** Ultra against culling-off on the same events, bounded (e.g. ≤ 5e-3 of peak), for the MIT models and `salamander-c5-physical`.

Tests first; the audio thread rule holds (a settings flag only).

**Done when:** every committed physical model passes golden parity at 1e-4 with culling off at block sizes 1/64/513; the culling-cost test passes; MIT manifests at 1e-4; T-096's parity note and this page updated; gates green.

## Implementation (2026-12-21)

- **`crates/piano/src/dsp/quality.rs`:** `QualityProfile::sanitized()` now preserves `disable_culling` (clearing `adaptive_quality` when `disable_culling` is set, while still stripping offline-only `oversample`, `reference_mode`, and elevated sympathetic caps). Default `QualityProfile::ULTRA`, `QualitySettings::default()`, and the plugin's `SettingsRequests` mailbox all keep `disable_culling = false` (documented on the field and pinned by tests).
- **Golden parity with culling off (`1e-4`, 1× rate, block sizes 1 / 64 / 513):** updated all 11 committed piano models' golden tests (`literature_models_spec.rs`, `piano_physical_spec.rs`, `piano_phantom_spec.rs`, `piano_uncoupled_spec.rs`, `piano.rs`) to prepare with `QualityLevel::Custom` + `disable_culling: true` (`..QualityProfile::ULTRA`). Tightened the four MIT manifests (`models/piano/{german-classical-piano-1,japanese-jazz-piano-1,parlour-grand-piano-1,studio-upright-piano-1}/2026-12-21/manifest.toml`) and `training/scripts/t096_literature_piano.jl` to `max_abs_error_rel_peak = 1e-4`, pinned in `training/test/literaturepiano_spec.jl`. Measured culling-off golden errors (identical across block sizes 1, 64, and 513 on the 48 kHz, 2 s, 27-event vectors):
  - `german-classical-piano-1`: `2.92e-6`
  - `japanese-jazz-piano-1`: `3.35e-6`
  - `parlour-grand-piano-1`: `2.67e-6`
  - `studio-upright-piano-1`: `2.36e-6`
  - `salamander-c5-literature`: `2.33e-6`
- **Culling-cost tests (`crates/piano/tests/literature_models_spec.rs`):** six parallel per-model tests (`culling_cost_*`) compare default `Ultra` against culling-off on the 27 golden events (48 kHz, block 64), asserting both finite, non-zero diff (culling ran), and bounded relative peak error (`<= 5e-3` for MIT models, `<= 1e-4` for Salamander physical models). Measured relative diffs on `2026-12-21` / `2026-12-10`:
  - `german-classical-piano-1`: `4.06e-5`
  - `japanese-jazz-piano-1`: `6.25e-5`
  - `parlour-grand-piano-1`: `4.55e-5`
  - `studio-upright-piano-1`: `1.01e-4` (still just above `1e-4` with Ultra culling on)
  - `salamander-c5-literature`: `7.78e-6`
  - `salamander-c5-physical`: `1.93e-6`
- **`crates/piano/tests/reference_tier_spec.rs`:** updated `sanitized_strips_the_offline_only_fields` for T-114 (including `adaptive_quality` cleared when `disable_culling = true`) and added `custom_disable_culling_keeps_all_partials_at_1x_rate` covering both `Measured` and `Physical` cores.

## Review and triage (2026-12-21, Codex `gpt-6.2-sol` + Claude Opus)

Two independent read-only cross-family reviews (0 High, 0 Medium):

| Reviewer | # | Finding | Right? | Done |
| --- | --- | --- | --- | --- |
| Codex (`gpt-6.2-sol`) | 1 | `SettingsRequests::request` silently drops `disable_culling`; define and test the boundary | yes | Documented on `QualityProfile::disable_culling` that the flag is programmatic/offline-only and never carried by `SettingsRequests`, CLAP parameters, or saved state; pinned `req.request(no_cull_settings())` in `literature_models_spec.rs` |
| Codex (`gpt-6.2-sol`) | 2 | Pre-existing `b.0 > a.0` fold in `piano.rs` could hide NaN output | yes | Added explicit `is_finite()` assertions on both measured-modal golden tests in `piano.rs` |
| Claude Opus | L1 | T-093 vault lines 22 and 52 still said `sanitized()` forces `disable_culling = false` | yes | Updated T-093, T-096, and `docs/evaluation/t096-literature-pianos.md` |
| Claude Opus | L2 | `Custom` with both `disable_culling` and `adaptive_quality` left adaptive controller running with no effect | yes | Cleared `adaptive_quality = false` in `QualityProfile::sanitized()` when `disable_culling` is true, pinned in `reference_tier_spec.rs` |
| Claude Opus | L3 | No doc comment marking `disable_culling` programmatic/test-only; `request()` untested | yes | Fixed together with Codex #1 |
| Claude Opus / Codex | M1–M2 / note | Minor test deduplication, double `prepare` in `piano.rs` & `piano_phantom_spec.rs`, and explicit 27-event / 1× assertions in `check_culling_cost` | yes | Cleaned up in `piano.rs`, `piano_phantom_spec.rs`, and `literature_models_spec.rs` |
| Claude Opus | M3 | `peak_vel` skipped when culling off (pre-existing from T-093; only read by culling) | noted | No change needed |
