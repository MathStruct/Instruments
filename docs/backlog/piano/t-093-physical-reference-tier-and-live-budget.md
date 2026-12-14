---
title: "T-093 — Physical reference tier (offline only) and live CPU budget gate"
---
# T-093 — Physical reference tier (offline only) and live CPU budget gate

**Status:** in progress · **Scope:** rust, piano · **Depends on:** [[t-087-physical-model-as-teacher|T-087]] (D1, D3 accepted), [[t-029-quality-levels-and-cost-settings|T-029]], [[t-024-multithreading-across-keys|T-024]]

**Read for that:** [[t-087-physical-model-as-teacher|T-087]], [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[t-029-quality-levels-and-cost-settings|T-029]], [[t-024-multithreading-across-keys|T-024]], [[piano-14-computational-cost|Piano 14]], [[piano-notes|Piano notes]].

## What

Implement T-087 D1 (offline-only `Reference` quality tier in the Rust engine) and D3 (the T-024 dense-passage live CPU budget as a checked desktop gate):

1. **`QualityLevel::Reference` and `QualityProfile::REFERENCE` (`crates/piano/src/dsp/quality.rs`):**
   - Add `QualityLevel::Reference` outside the live CLAP parameter index range (`QualityLevel::MIN..=QualityLevel::MAX = 0..=4`); `QualityLevel::from_index` remains clamped to `0..=4` so `Reference` is never offered in the live CLAP parameter, editor, or presets.
   - `QualityProfile::REFERENCE` disables every live shortcut:
     - **2× internal oversampling on `PhysicalEngine`** when `host_rate <= 96_000 Hz` (`oversample = 2`, capped so `engine_rate <= 192_000 Hz`; `1` on `MeasuredCore`), decimated back to `host_rate` with a zero-allocation 64-tap Kaiser-windowed sinc FIR `Decimator` in `crates/dsp/src/resample.rs` (flat to ≤ 0.2 dB to 18 kHz at 48 kHz, > 70 dB alias rejection, exact consistency across arbitrary block sizes).
     - **Full coupled Hunt–Crossley Newton hammer contact**: ignores v11 precomputed hammer pulses (`pulses = None` in `Reference`) and raises multi-key hammer/bridge Gauss-Seidel sweeps from `3` to `16` (early exit on `change < 1e-12`).
     - **All modes, strings, polarisations, sympathetic partials, and phantoms**: uncapped `partial_fmax_hz` (up to `0.49 * engine_rate`), separate strings and both polarisations for all partials, uncapped sympathetic partials/frequency (`sympathetic_partials = 64`, `sympathetic_fmax_hz = 20_000 Hz`, full rate), phantoms enabled for all 88 keys (not capped at C4), and `BoardConvolutions` supporting the 2× oversampled rate slot with zero audio-thread allocation.
     - **Longer tails, no culling**: disables per-partial trailing-chunk culling (`disable_culling = true`) and lowers retirement thresholds (`1e-12` on `PhysicalEngine`, `1e-9` on `MeasuredCore`).
     - **No adaptive quality, no engine rate cap** (`adaptive_quality = false`, `engine_rate_cap = Off`).
     - `QualityProfile::sanitized()` clamps `Custom` back to live-only values (`disable_culling = false`, `oversample = 1`, live sweeps/tails) so live `Custom` cannot smuggle offline-only settings.
   - Live tiers (`Ultra`, `High`, `Medium`, `Low`, `Custom`) remain bit-identical to before (`Ultra` preserves all golden vectors).
2. **Offline bounces & CLI wiring:**
   - DAW offline render (`PluginRender::set(RenderMode::Offline)` → `SettingsRequests::set_offline(true)` / `QualitySettings::resolve(true)`) resolves to `QualityProfile::REFERENCE` without mutating the CLAP `Quality` parameter; returning to `RenderMode::Realtime` restores the user's live quality with zero audio-thread allocation.
   - `instruments-demos` (`eval-notes`, `render`, `measure`) accepts `--quality ultra|high|medium|low|reference` (default `ultra`), enabling T-094's Julia teaching driver to render with `Reference`.
3. **Checked desktop live CPU budget gate (T-087 D3):**
   - Deterministic structural budget assertions in `crates/piano/tests/live_budget_spec.rs` (run in `cargo nextest run` on every push): default live quality is `Ultra`, `Reference` is unreachable from live indices, bank/active resonator counts on the 40-key dense passage stay within budget and cull strictly on live tiers while `Reference` keeps all modes.
   - Checked release wall-clock gate (`pi_passage --check-budget` and `#[ignore]` release test in `live_budget_spec.rs`): verifies the T-024 40-key dense pedalled passage at default `Ultra` meets the desktop budgets (`measured-modal` 1-thread RTF ≤ 0.25 and warm block 0 ≤ 1.333 ms; `physical` 1-thread RTF ≤ 0.50, 4-thread RTF ≤ 0.35 and warm block 0 ≤ 1.333 ms; `uncoupled` 1-thread RTF ≤ 0.25 and warm block 0 ≤ 1.333 ms). Pi 3 measurements stay in [[t-055-profiling-on-the-raspberry-pi-3|T-055]].

## Done when

Tests first.

- Spec-driven tests (`crates/dsp/src/resample.rs` decimator frequency-response/aliasing tests, `crates/piano/tests/reference_tier_spec.rs`, `crates/piano/tests/live_budget_spec.rs`, `crates/plugin/tests/quality_plugin_spec.rs`, `crates/plugin/tests/no_alloc.rs`, `crates/demos`):
  - `QualityLevel::Reference` is unreachable via live indices `0..=4` and CLAP parameter ID 20 (`max == 4.0`).
  - `PhysicalEngine` at `Reference` runs at 2× host rate (`<= 96 kHz` host → `2×`, `> 96 kHz` → `1×`), matches across block sizes `1, 7, 13, 64, 513`, stays unconditionally passive and finite, disables per-partial culling and retires tails strictly deeper than `Ultra`, ignores v11 precomputed pulses (uses coupled Newton hammer), couples all sympathetic partials/frequencies and phantoms across all 88 keys, and converges multi-key chord contacts tightly.
  - `MeasuredCore` at `Reference` keeps `oversample = 1`, disables culling, and retires tails deeper than `Ultra`.
  - Default `Ultra` golden vectors on `measured-modal`, `physical`, `uncoupled`, and `pulse` stay green and bit-identical.
  - CLAP `RenderMode::Offline` upgrades to `Reference` (including on `physical` with `use_physical_model(true)`) without mutating `Quality`, restores live quality on `RenderMode::Realtime`, and allocates zero bytes on the audio thread (`no_alloc`).
  - `instruments-demos eval-notes --quality reference` renders finite WAVs at `Reference` quality and rejects unknown quality names.
  - `live_budget_spec` structural assertions pass in `cargo nextest run`, and `pi_passage --check-budget` + `cargo test --release -p instruments-piano --test live_budget_spec -- --ignored` pass on desktop.
- Independent cross-family review triaged with regression tests for every confirmed finding.
- All gates green: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo nextest run`, `cargo test -p instruments-piano`, `julia --project=training -e 'using Pkg; Pkg.test()'`, `cargo xtask bundle --release` + `clap-validator validate target/bundled/Instruments.clap`.
