---
title: "T-093 — Physical reference tier (offline only) and live CPU budget gate"
---
# T-093 — Physical reference tier (offline only) and live CPU budget gate

**Status:** done (2026-12-14) · **Scope:** rust, piano · **Depends on:** [[t-087-physical-model-as-teacher|T-087]] (D1, D3 accepted), [[t-029-quality-levels-and-cost-settings|T-029]], [[t-024-multithreading-across-keys|T-024]]

**Read for that:** [[t-087-physical-model-as-teacher|T-087]], [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[t-029-quality-levels-and-cost-settings|T-029]], [[t-024-multithreading-across-keys|T-024]], [[piano-14-computational-cost|Piano 14]], [[piano-notes|Piano notes]].

## What

Implement T-087 D1 (offline-only `Reference` quality tier in the Rust engine) and D3 (the T-024 dense-passage live CPU budget as a checked desktop gate):

1. **`QualityLevel::Reference` and `QualityProfile::REFERENCE` (`crates/piano/src/dsp/quality.rs`):**
   - Add `QualityLevel::Reference` outside the live CLAP parameter index range (`QualityLevel::MIN..=QualityLevel::MAX = 0..=4`); `QualityLevel::from_index` remains clamped to `0..=4` so `Reference` is never offered in the live CLAP parameter, editor, or presets.
   - `QualityProfile::REFERENCE` disables every live shortcut:
     - **2× internal oversampling on `PhysicalEngine`** through 96 kHz host rate (including the 1% rate tolerance used by live caps; `1×` above 96.96 kHz and on `MeasuredCore`). A zero-allocation 163-tap Type I symmetric Kaiser-windowed sinc FIR `Decimator` (`β = 8.0`, cutoff `0.48` of output rate) in `crates/dsp/src/resample.rs` decimates back to host rate with exact integer `Decimator::LATENCY_HOST_SAMPLES = 40` host-sample group delay, passband flatness ≤ 0.2 dB up to 20 kHz at both 44.1 and 48 kHz output, and > 82 dB stopband alias rejection (≥ 23 kHz at 44.1 kHz, ≥ 25 kHz at 48 kHz). `PianoEngine::latency_samples()` reports the exact integer latency (`0` on all live tiers), and `instruments-demos` trims it automatically so offline Reference renders stay sample-aligned with Ultra and recordings.
     - **Full coupled Hunt–Crossley Newton hammer contact**: ignores v11 precomputed hammer pulses (`pulses = None` in `Reference`) and raises multi-key hammer/bridge Gauss-Seidel sweeps from `3` to `16` (early exit on `change < 1e-12`).
     - **All modes, strings, polarisations, sympathetic partials, and phantoms**: uncapped `partial_fmax_hz` (up to `0.49 * engine_rate`), separate strings and both polarisations for all partials, uncapped sympathetic partials/frequency (`sympathetic_partials = 64`, `sympathetic_fmax_hz = 20_000 Hz`, full rate), phantoms enabled for all 88 keys (not capped at C4), and `BoardConvolutions` supporting the 2× oversampled rate slot with zero audio-thread allocation.
     - **Longer tails, no culling**: disables per-partial trailing-chunk culling (`disable_culling = true`) and lowers retirement thresholds (`1e-12` on `PhysicalEngine`, `1e-9` on `MeasuredCore`).
     - **No adaptive quality, no engine rate cap** (`adaptive_quality = false`, `engine_rate_cap = Off`).
     - `QualityProfile::sanitized()` clamps `Custom` back to live-only values (`oversample = 1`, `reference_mode = false`, live sympathetic caps) so live `Custom` cannot smuggle offline-only settings; as of [[t-114-golden-parity-without-culling|T-114]], `disable_culling` passes through `Custom` at 1× rate for programmatic parity tests (clearing `adaptive_quality`), while `SettingsRequests` and live CLAP parameters never carry it.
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

## Outcome (done, 2026-12-14)

Implemented across `crates/dsp`, `crates/piano`, and `crates/demos` with zero new crate dependencies and bit-identical live `Ultra` output (verified bit-for-bit across 24,576 `f32` samples on `measured-modal`, `physical`, `uncoupled`, and `pulse` at 48 and 96 kHz).

- **Decimator (`crates/dsp/src/resample.rs`):** zero-allocation 163-tap Type I Kaiser FIR (`Decimator`, `LATENCY_HOST_SAMPLES = 40`, `is_active()` exact across `DECIMATE_TAPS - 2` stored samples), flat ≤ 0.2 dB through 20 kHz at both 44.1 and 48 kHz output and > 82 dB alias rejection.
- **Offline-only `Reference` tier (`crates/piano/src/dsp/{quality,exchange,engine}.rs`, `physical/{coeffs,board,engine,engine/uncoupled}.rs`):**
  - `QualityLevel::Reference` (`= 5`) stays strictly outside live `MIN..=MAX` (`0..=4`) and CLAP parameter ID 20 (`max == 4.0`); `QualityProfile::sanitized()` strips `oversample` and `reference_mode` and clamps sympathetic caps back to live maxima (as of [[t-114-golden-parity-without-culling|T-114]], `disable_culling` passes through `Custom` at 1× rate for programmatic parity tests while `SettingsRequests` never carries it).
  - `QualitySettings::resolve(true)` and `SettingsRequests::build_settings()` resolve `RenderMode::Offline` to `QualityProfile::REFERENCE` without mutating the `Quality` parameter; `RenderMode::Realtime` restores the user's live setting with zero audio-thread allocation.
  - Physical `Reference` runs 2× oversampled (≤ 96 kHz host), ignores v11 precomputed pulses (full coupled Newton contact with up to 16 Gauss-Seidel sweeps), couples all sympathetic partials/frequencies and all-88-key phantoms, disables per-partial culling, retires tails at `1e-12` (`1e-9` on `MeasuredCore`), and adds the 5th rate slot in `BoardConvolutions` for zero-alloc `board-conv` transitions.
  - `PianoEngine::oversample_factor()` and `PianoEngine::latency_samples()` expose internal rate multiplier and integer host latency (`0` on all live tiers).
- **CLI & live CPU budget gate (`crates/demos`, `crates/piano/examples/pi_passage.rs`, `crates/piano/tests/live_budget_spec.rs`):**
  - `instruments-demos` (`eval-notes`, `render`, `measure`) accepts `--quality ultra|high|medium|low|reference` (default `ultra`) and trims `engine.latency_samples()` leading frames so Reference WAVs stay sample-aligned with Ultra.
  - Structural live-budget assertions run in every `cargo nextest run` (bank mode ceilings `8,000` / `16,500` / `6,430` and culling checks). Release desktop budgets pass in both `cargo test --release -p instruments-piano --test live_budget_spec -- --ignored --test-threads=1` and `cargo run --release -p instruments-piano --example pi_passage -- --check-budget`:

| Desktop case (40-key dense passage, 48 kHz, block 64, Ultra) | `live_budget_spec` RTF / warm block 0 | `pi_passage --check-budget` RTF / warm block 0 | Budget |
| --- | ---: | ---: | --- |
| `measured-modal`, 1 thread | 0.045 / 0.370 ms | 0.0451 / 0.3597 ms | RTF ≤ 0.25, block 0 ≤ 1.333 ms |
| `physical`, 1 thread | 0.285 / — | 0.2851 / 1.6155 ms | RTF ≤ 0.50 |
| `physical`, 4 threads | 0.162 / 1.161 ms | 0.1586 / 1.1492 ms | RTF ≤ 0.35, block 0 ≤ 1.333 ms |
| `uncoupled`, 1 thread | 0.094 / 0.708 ms | 0.0927 / 0.6656 ms | RTF ≤ 0.25, block 0 ≤ 1.333 ms |

### Gates

- `cargo fmt --check`: pass
- `cargo clippy --all-targets -- -D warnings`: pass
- `cargo nextest run`: **901 passed, 0 failed, 7 skipped**
- `cargo test -p instruments-piano` (single-process): **439 passed, 0 failed, 5 ignored**
- `cargo test --release -p instruments-piano --test live_budget_spec -- --ignored --test-threads=1`: **3 passed, 0 failed**
- `cargo run --release -p instruments-piano --example pi_passage -- --check-budget`: **4 PASS, exit 0**
- `cargo xtask bundle --release` + `clap-validator validate target/bundled/Instruments.clap`: **38 passed, 0 failed, 0 warnings, 6 skipped**
- `julia --project=training -e 'using Pkg; Pkg.test()'`: **23,157 passed, 0 failed**

## Review triage

### Review 1 — Claude Opus (read-only, 2026-12-14)

| # | Point | Right? | Done |
| --- | --- | --- | --- |
| **M1** | 64-tap decimator introduced uncompensated fractional 15.75-sample lag in Reference renders | yes (reproduced: 17-sample lag in `eval-notes`) | Switched to 163-tap Type I Kaiser FIR with exact integer `LATENCY_HOST_SAMPLES = 40`, exposed `PianoEngine::latency_samples()`, trimmed in `eval-notes`/`render`/`measure`; regression tests in `resample.rs`, `reference_tier_spec.rs`, and `eval_notes_spec.rs` |
| **M2** | 64-tap `22/48` decimator drooped −0.3/−4.9 dB at 18–20 kHz and only rejected 41.9 dB at 23 kHz on 44.1 kHz output | yes (reproduced: `decimator_44k1_passband_and_stopband` failed at −0.300 dB) | 163-tap `cutoff = 0.48` achieves ≤ 0.034 dB droop through 20 kHz and > 84 dB rejection from 23 kHz upward at 44.1 kHz; regression test kept |
| **L1** | `SettingsRequests::request` clamps `Reference` via `from_index` to `Custom` | yes | Documented: `SettingsRequests` carries live parameter snapshots only; offline callers use `set_offline(true)` or `prepare_with_settings` |
| **L2** | `eval-notes` `manifest.csv` does not record `--quality` | noted | `manifest.csv` has a frozen T-022 schema (`eval_notes_spec.rs` asserts exact header); T-094 records teacher quality/variant in the student model's `manifest.toml` |
| **L3** | Pulse-bypass test did not verify Ultra pulse vs coupled actually diverge | yes | Added discriminating `live_err > 1e-2` Ultra assertion to `reference_ignores_the_v11_pulse_table` |
| **L4** | Test coverage gaps: CLI Reference WAV render (a), odd-offset block splits (e), sympathetic > 4 kHz (c), 16-sweep convergence (b) | yes | Added `eval_notes_reference_matches_ultra_alignment_and_is_finite` (a) and odd-offset events `7/13/517/1029` in `physical_reference_matches_across_block_sizes` (e) |
| **L5** | Live tiers ignore `phantom_live` in `is_active` | pre-existing | Left unchanged on live tiers for bit-identity; recorded |
| **L6** | `pi_passage.rs` and `live_budget_spec.rs` duplicate the 40-key passage loop | minor | Kept standalone example + integration test synchronized with identical budgets |

### Review 2 — GLM-5.3 (live cargo probes on DSP core, 2026-12-14)

- Verified 14 static and live probes (P1–P14, 0 defects found): exact tap-boundary `Decimator::is_active()` flip, NaN input drain without wedging `is_active`, 4-thread `RealTimePool` at Reference (`assert_no_alloc`), mid-note Reference-to-live 20 ms fade at 48 & 96 kHz, and `BoardConvolutions` 48↔96 kHz host-rate slot migration.
