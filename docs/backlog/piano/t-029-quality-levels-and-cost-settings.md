---
title: "T-029 — Quality levels and cost settings in the engine"
---
# T-029 — Quality levels and cost settings in the engine

**Status:** done (D1–D8 implemented, reviewed by Claude Opus and GLM-5.3) · **Area:** rust, piano · **Depends on:** T-008, T-025 (and builds on T-016, T-056, T-060, T-067)

**Read for that:** [[piano-14-computational-cost|Piano 14 (computational cost)]], [[piano-13-real-time-implementation|Piano 13]], [[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]], [[t-016-parameter-changes-and-coefficient-swap|T-016]] (D6 layout swaps), [[t-025-crates-params|T-025]], [[t-055-profiling-on-the-raspberry-pi-3|T-055]], [[piano-notes|Piano notes]].

**Why:** [[piano-14-computational-cost|Piano 14]] defines four quality levels (*Ultra*, *High*, *Medium*, *Low*) plus *Custom* over individual cost controls so weaker targets (the Raspberry Pi 3, T-055) or dense sessions can trade high partials, separate unison strings/polarisations, sympathetic cost, bass phantoms, and high host sample rates for large CPU savings, while an adaptive safety net absorbs attack spikes and DAW offline bounces automatically render at *Ultra*.

## What

1. **Quality profile & presets in `crates/dsp`** (`QualityLevel::{Ultra, High, Medium, Low, Custom}`, `QualitySettings`, `QualityProfile`): embedded in `Settings` (with `Settings::default()` = `QualityLevel::Ultra`, preserving existing default sound and golden tests). Both the `measured-modal` and `physical` cores read the resolved `QualityProfile`.
2. **Layout-changing coefficient swap (T-016 D6):** both cores preallocate mode/scratch storage for the maximum model layout at `prepare`/`activate` (or carry fresh preallocated state with the swapped set, retired back to the worker). When a swap keeps the exact mode layout (`layout_hash` equal, same internal rate), ringing states stay untouched as before. When quality changes the active mode layout or internal engine rate, a silent engine swaps immediately; a sounding engine applies a linear 20 ms fade-out on the old set before swapping and clearing states — zero audio-thread allocation or deallocation, zero click.
3. **Per-partial culling (`cull_db`, −100…−60 dB):**
   - `measured-modal`: sort each key's `rest` modes by ascending free decay rate $\sigma$ (slowest first, fastest last) and track a `PAD`-aligned `active_rest_len[k]` per key; in `check_activity`, once hammer contact has finished, shrink trailing `PAD`-sized chunks whose contribution falls below `(key_peak_bound * 10^(cull_db/20)) / n_chunks` (clamped by `ACTIVITY_THRESHOLD`), zeroing their state. Re-striking restores the full span.
   - `physical`: modes are already ordered by ascending partial number; track a `PAD`-aligned `active_len[k]` per key, shrinking trailing `PAD`-sized chunks below threshold (and updating the key's active bridge admittance `gs_active[k]` so exact unconditional passivity holds).
4. **Partial frequency cap ($f_\text{max}$) & separate low partials (`partial_fmax_hz`, `separate_string_partials`, `second_polarisation_partials`):**
   - `partial_fmax_hz` in `2000..=20000` Hz (20,000 Hz = uncapped up to Nyquist: `< fs / 2` measured, `< 0.49 fs` physical). Modes above the cap are omitted from the packed bank; on `physical`, feed-forward soundboard modes above a finite cap are also omitted.
   - `separate_string_partials` (`0..=64`, 64 = all) and `second_polarisation_partials` (`0..=64`, 64 = all):
     - `physical`: for `partial > second_polarisation_partials`, fold `pol_idx == 1` into `pol_idx == 0` with `pol_gain = 1.0` ($\cos^2\phi + \sin^2\phi = 1$, preserving strike energy); for `partial > separate_string_partials`, merge the key's unison strings of that partial into one resonator (`freq` = mean, `sigma` = mean, `bridge_gamma = sqrt(sum gamma_s^2)`, `base_g *= sqrt(n_strings)` — preserving hammer compliance, strike cross-term, and bridge admittance exactly).
     - `measured-modal`: keep `s`/`q` indices per mode in `KeyModel`; drop `q > 0` for `partial > second_polarisation_partials`, and for `partial > separate_string_partials` keep the primary component (lowest `s`) per partial while summing dropped components' linear excitation power into it (capped cleanly) so loudness is preserved.
5. **Sympathetic resonance cost settings & ¼-rate multirate (`sympathetic_partials`, `sympathetic_fmax_hz`, `sympathetic_rate_div`):**
   - `sympathetic_partials = 0` disables sympathetic coupling completely in both cores (`symp_total = 0` in measured; unstruck keys never woken in physical).
   - `measured-modal`: `is_sympathetic` filters by `partial <= sympathetic_partials && freq < sympathetic_fmax_hz`. When `sympathetic_rate_div == 4` (guarded against aliasing so `symp_fmax_hz < fs / (2.5 * 4)`), the sympathetic prefix runs at `fs / 4` (one bridge step every 4 samples, `h_symp = 4 / fs`, contact shares at `fs / 4`) with linear interpolation into `(left, right)`, keeping phase continuity across arbitrary segment lengths (including 1-sample splits).
   - `physical`: when `sympathetic_partials == 0`, bridge coupling to unstruck keys is off; when `sympathetic_partials < 16 || sympathetic_fmax_hz < 4000`, unstruck sympathetic keys run only their prefix of modes with `partial <= sympathetic_partials && freq < sympathetic_fmax_hz` (at Ultra `16 / 4000 Hz`, unstruck keys keep full span to match the Julia reference golden bit-identically).
6. **Phantom partials cap (`phantom_max_key`):** stepped `Off / A1 (33) / C3 (48) / C4 (60)`; in `PhysicalCoeffSet::build`, phantom resonators are built only for keys with MIDI ≤ `phantom_max_key` (`Off` omits all phantom resonators).
7. **Engine rate cap (`engine_rate_cap_hz`):** stepped `Off / 96 kHz / 48 kHz`. When host `sample_rate > cap * 1.01`, the engine runs internally at `host_rate / factor` where `factor = ceil(host_rate / cap).clamp(1, 4)` (e.g. 96 kHz host with 48 kHz cap → 48 kHz internal, `factor = 2`; 192 kHz with 48 kHz cap → 48 kHz internal, `factor = 4`), upsampling the stereo output back to host rate with a zero-allocation polyphase windowed-sinc FIR filter (`factor == 1` bypasses completely). Rebuilding coefficients and `AttackBank` for a changed internal rate happens off the audio thread in the worker; swapping carries the new `AttackBank` and retires the old one to the worker.
8. **Adaptive quality (`adaptive_quality`):** measures block render duration against block deadline (`frames / host_rate`) only when enabled and not offline, smoothing with EMA and hysteresis (`high_water = 0.70`, `low_water = 0.45`, hold `0.25 s`, fast attack `+3 dB/block` or immediate on `>= 1.0`, slow release `6 dB/s`, max boost `+30 dB`, effective cull capped at `−40 dB`). Deterministic `observe_block_load(load_ratio, block_seconds)` entry point for tests.
9. **Offline Ultra via CLAP `render` extension (`crates/piano`):** register `clack_extensions::render::PluginRender` and implement `PluginRenderImpl` on `PianoMainThread` (`has_hard_realtime_requirement() -> false`). `set(RenderMode::Offline)` sets an `offline` flag on `SettingsRequests` (overriding effective quality to `QualityProfile::ULTRA` without altering user parameters), wakes the coefficient worker immediately, and synchronises with the worker on the main thread when active so the very first offline `process()` block renders at Ultra. `set(RenderMode::Realtime)` restores the user's quality.
10. **Plugin parameters, presets, state & editor (`crates/piano`):** add IDs `20..=30` in `DESCRIPTIONS` under group `"Quality"` (added to `EDIT_GROUPS`, so Play tab stays compact while Edit tab and Wide Play expose them; individual cost controls dimmed via `is_inactive` whenever `Quality != Custom`, and sympathetic cap/rate also dimmed when `Sympathetic partials == 0`). State v3 and `.inpiano` presets round-trip all 30 parameters; existing states/presets load at `Quality = Ultra`.

## Decisions

| | Question | Decision | Rationale |
| --- | --- | --- | --- |
| **D1** | Default quality & Ultra $f_\text{max}$ | **Default = `Ultra`, with Ultra `partial_fmax_hz = 20000 Hz` (uncapped up to Nyquist)** | Desktop runs Ultra with room to spare (Piano 14). Both committed Salamander models have modes up to 18.0–19.6 kHz, so uncapped Ultra keeps default sound and golden tests identical. |
| **D2** | Interaction between `Quality` and individual cost parameters | **`Quality` ∈ `{Ultra, High, Medium, Low, Custom}`**: preset levels govern directly (individual controls dimmed via `is_inactive`); `Custom` activates the 10 individual controls | Avoids mutating 10 CLAP parameters from inside `process()`, makes state/preset load order-independent, and matches `Tuning`/`MTS-ESP` conventions in `params.rs`. |
| **D3** | Soundboard IR & hammer mode knobs from Piano 14 | **Deferred** (no dead parameters); `physical` FF soundboard modes follow `partial_fmax_hz` | T-017 (zero-latency convolution) is not built yet, `measured-modal` already uses precomputed Hann contact, and `physical` keeps coupled Newton hammer. |
| **D4** | Layout & rate changes while playing | **T-016 D6**: immediate swap when silent; 20 ms linear fade-out then swap & state clear when sounding; worker carries new `AttackBank` when internal rate changes and drops retired sets/banks off the audio thread | Zero allocation/free on audio thread, zero click, handles both quality changes and `Realtime ↔ Offline` rate-cap transitions cleanly. |
| **D5** | Per-partial culling without breaking SIMD | **Sort `rest` modes by ascending $\sigma$ (measured; physical already sorted by partial) and shrink trailing `PAD`-aligned chunks** when chunk bound `< (peak * cull_ratio) / n_chunks` | Zero branching inside pulp SIMD loops; mathematically bounds total culled error to `< cull_ratio * peak`; updates `gs_active` on physical for exact passivity. |
| **D6** | Engine rate cap resampling | **Integer factor `1..=4` with constant-coefficient polyphase windowed-sinc FIR** (bypass at factor 1) | Zero allocation, flat passband, > 70 dB image rejection, exact phase continuity across arbitrary block splits, ~0.002% CPU. |
| **D7** | Offline Ultra synchronisation | **`SettingsRequests::set_offline(bool)` wakes worker immediately (Condvar/mpsc) and waits boundedly on main thread for the build** when active | Guarantees a fast offline bounce immediately after `PluginRender::set(Offline)` never renders its opening blocks at a lower quality. |
| **D8** | Editor placement | **Group `"Quality"` in `EDIT_GROUPS`** | Keeps Play tab clean; appears automatically on Edit tab and Wide Play view with zero custom widget code; all text strictly Latin-1. |

## Preset table

| Setting | Ultra (0) | High (1) | Medium (2) | Low (3) |
| --- | --- | --- | --- | --- |
| `partial_fmax_hz` | 20000 Hz (Full) | 10000 Hz | 6000 Hz | 4000 Hz |
| `cull_db` | −100 dB | −90 dB | −75 dB | −60 dB |
| `separate_string_partials` | 64 (All) | 24 | 12 | 4 |
| `second_polarisation_partials` | 64 (All) | 16 | 8 | 0 (None) |
| `sympathetic_partials` | 16 | 8 | 4 | 0 (Off) |
| `sympathetic_fmax_hz` | 4000 Hz | 2000 Hz | 1000 Hz | 1000 Hz |
| `sympathetic_rate_div` | 1 (Full) | 1 (Full) | 4 (¼ rate) | 1 (Full) |
| `phantom_max_key` | C4 (60) | C3 (48) | A1 (33) | Off (0) |
| `engine_rate_cap_hz` | Off | 96 kHz | 48 kHz | 48 kHz |
| `adaptive_quality` | Off | On | On | On |

## Done when

Tests first.

- **Spec-driven DSP tests** (`crates/dsp/tests/quality_spec.rs`):
  - Default `Ultra` matches existing golden vectors on both `measured-modal` and `physical` within tolerance at block sizes 1, 64, 513.
  - Monotonic active resonator counts: `Ultra >= High >= Medium >= Low` on both `measured-modal` and `physical`, and `Low` has strictly fewer resonators than `Ultra`.
  - Per-partial culling: after a sustained note decays, trailing `PAD` chunks drop (`active_resonators` shrinks over time); harsher `cull_db` (−60 vs −100 dB) shrinks faster; re-striking restores full partial count; physical passivity holds (energy monotonically non-increasing after strike release, finite output).
  - $f_\text{max}$ cap: setting `partial_fmax_hz = 4000 Hz` removes all spectral energy above ~4.5 kHz while keeping low fundamentals intact (both cores).
  - Separate low partials: reducing `separate_string_partials` / `second_polarisation_partials` reduces resonator count on triple-strung/2-pol keys while preserving approximate attack RMS level (both cores).
  - Sympathetic settings & ¼-rate multirate: `sympathetic_partials = 0` gives zero sympathetic excitation on unstruck keys; `sympathetic_rate_div = 4` produces finite, passive sympathetic resonance consistent across block sizes 1, 7, 64, 513.
  - Phantom cap: `phantom_max_key = Off` matches `phantom_amount = 0.0`; `A1` enables phantoms on A0–A1 and suppresses them on C2–G#2.
  - Engine rate cap: at 96 kHz host with `48 kHz` cap, internal `engine_sample_rate()` is 48 kHz, a 440 Hz tone stays at 440 Hz (±1 cent), output is finite and consistent across block sizes 1, 13, 64, 513, and live cap switching (Off ↔ 48 kHz) allocates nothing and produces no click/NaN.
  - Layout swap (T-016 D6): switching `Ultra → Medium → Ultra` mid-chord produces finite output with no click spike and zero audio-thread allocations (`assert_no_alloc`).
  - Adaptive quality: feeding load > 0.70 raises `adaptive_boost_db()` up to max; deadband 0.45..0.70 does not pump; load < 0.45 decays smoothly back to 0 after hold; `Ultra` and `offline` keep boost at 0.
- **Spec-driven plugin tests** (`crates/piano/tests/quality_plugin_spec.rs` + `no_alloc.rs` + `host.rs` + `settings_io_spec.rs`):
  - All 30 parameters exist with stable IDs 1..=30, Latin-1 text, `is_inactive` dims individual quality controls unless `Quality == Custom`, Edit tab / Wide Play exposes `"Quality"`.
  - State v3 and `.inpiano` presets round-trip `Quality` and custom values; legacy state without IDs 20..=30 loads at `Ultra`.
  - CLAP `PluginRender`: `has_hard_realtime_requirement() == false`; setting `Quality = Low` then `PluginRender::set(Offline)` renders at `Ultra` (high-frequency content & sympathetic resonance present, adaptive boost 0) without mutating the `Quality` parameter value; `set(Realtime)` restores `Low`. Works both before `activate` and while active.
  - `no_alloc` exercises quality changes, rate-cap changes, adaptive quality, and offline toggle on the audio thread with zero allocations.
- **CPU measurement**: release benchmark comparing Ultra / High / Medium / Low on a dense pedalled passage confirms clear monotonic CPU savings.
- **Gates**: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo nextest run`, `cargo test -p instruments-piano`, `julia --project=training -e 'using Pkg; Pkg.test()'`, `cargo xtask bundle piano --release` + `clap-validator validate`, and GUI smoke test all pass.

## Outcome (done, 2026-12-11)

Implemented across `crates/dsp`, `crates/params`, and `crates/piano` with **zero new crate dependencies** and **default sound unchanged** (`QualityLevel::Ultra` preserves both `measured-modal` and `physical` golden vectors).

- **DSP (`crates/dsp/src/piano/`):**
  - `quality.rs`: `QualityLevel`, `EngineRateCap`, `PhantomKeyCap`, `SympatheticRate`, `QualityProfile` (`ULTRA` / `HIGH` / `MEDIUM` / `LOW`), `QualitySettings::resolve(offline)`, and `AdaptiveController` (per-host-block measurement via `end_block()`, EMA + hysteresis, fast attack / slow release, capped at `−40 dB`, skipped on `Ultra` and offline).
  - `resample.rs`: zero-allocation Kaiser-windowed sinc polyphase upsamplers (`Upsampler`: 32 taps/phase ×2/×3/×4, flat to ≤ 0.2 dB to 18 kHz and > 70 dB image rejection; `SympUpsampler`: 16 taps/phase ×4 for ¼-rate sympathetic prefix, > 70 dB image rejection; pre-initialized off audio thread via `resample::init()`).
  - `exchange.rs`: wait-free `rtrb` incoming (capacity 4, audio thread pops latest) and retire rings; worker holds unsent builds locally and wakes immediately on main-thread `set_offline_sync(offline, timeout)` via `Condvar` (audio thread remains strictly wait-free).
  - `coeffs.rs` & `engine.rs` (`measured-modal`): $f_\text{max}$ cap, component/polarisation folding, `rest` sorted by ascending free decay $\sigma$ with trailing `PAD`-chunk culling (`ACTIVITY_THRESHOLD` still governs whole-key retirement), sympathetic partial/frequency cap & ¼-rate Kaiser multirate, T-016 D6 layout/rate swap (immediate when silent or offline; 20 ms linear fade-out when sounding, preserving pedals/held/caught keys, replaying strikes during fade, and smooth ramp-back if reverted mid-fade).
  - `physical/{coeffs,engine}.rs`: $f_\text{max}$ cap (strings + FF soundboard modes), string/polarisation folding applying `StringEdits` before merge and RMS una corda weight on merged modes, trailing `PAD`-chunk culling with per-key normalized `cull_weight`, sympathetic prefix floor `symp_len` preserving sympathetic response and exact `gs_*` passivity, and `phantom_max_key` cap.
- **Params & CLAP plugin (`crates/params`, `crates/piano`):**
  - `Scale::Integer` in `crates/params` (snaps both `clamp` and `parse` to whole numbers).
  - Parameters IDs `20..=30` (`PARAM_COUNT = 30`) under group `"Quality"` in `EDIT_GROUPS`; `is_inactive` dims IDs `21..=30` unless `Quality == Custom` (and dims IDs `26..=27` when `Sympathetic partials == 0`). State v3 and `.inpiano` presets round-trip all 30 parameters; legacy states/presets default to `Ultra`.
  - `clack_extensions::render` (`PluginRender` / `PluginRenderImpl` on `PianoMainThread`): `has_hard_realtime_requirement() == false`; `set(RenderMode::Offline)` forces effective `Ultra` immediately (without changing the `Quality` parameter) and synchronises with the worker on the main thread; `set(RenderMode::Realtime)` restores user quality.

### Measured release CPU (desktop, 40-key dense pedalled passage, 2 s @ 48 kHz, block 64, median of 5 runs)

| Engine / model | Level | Bank modes | Time per 2 s | RTF | Speed-up vs Ultra |
| --- | --- | --- | --- | --- | --- |
| `measured-modal` (`salamander-c5`) | Ultra | 7,400 | 145.4 ms | 7.3 % | 1.0× |
| `measured-modal` (`salamander-c5`) | High | 5,363 | 122.9 ms | 6.1 % | 1.2× |
| `measured-modal` (`salamander-c5`) | Medium | 3,936 | 102.0 ms | 5.1 % | 1.4× |
| `measured-modal` (`salamander-c5`) | Low | 2,618 | 91.2 ms | 4.6 % | 1.6× |
| `physical` (`salamander-c5-physical`) | Ultra | 15,930 | 625.1 ms | 31.3 % | 1.0× |
| `physical` (`salamander-c5-physical`) | High | 7,741 | 586.9 ms | 29.3 % | 1.1× |
| `physical` (`salamander-c5-physical`) | Medium | 4,912 | 327.4 ms | 16.4 % | 1.9× |
| `physical` (`salamander-c5-physical`) | Low | 2,346 | 110.1 ms | 5.5 % | **5.7×** |

### Gates

- `cargo fmt --check`: pass
- `cargo clippy --all-targets -- -D warnings`: pass
- `cargo nextest run`: **628 passed, 0 failed, 2 skipped** (including 33 tests in `quality_spec.rs` and 8 tests in `quality_plugin_spec.rs` plus regression tests)
- `cargo test -p instruments-piano` (single-process): **182 passed, 0 failed**
- `julia --project=training -e 'using Pkg; Pkg.test()'`: **14,368 passed, 0 failed**
- `cargo xtask bundle piano --release` + `clap-validator validate "target/bundled/Instruments Piano.clap"`: **38 passed, 0 failed, 0 warnings, 6 skipped**
- X11 GUI smoke (`edit` and `play` tabs): **2 passed, 0 failed**

## Review triage

### Review 1 — Claude Opus (read-only, 2026-12-11)

| # | Point | Right? | Done |
| --- | --- | --- | --- |
| **H1** | Layout swap called `reset()`, losing pedals and `held`/`caught` keys | yes | Added `clear_for_layout_swap` preserving pedals, pedal tracker, `held`/`caught`, rescaling `hold_samples`; regression tests on both cores |
| **H2** | Strikes during 20 ms fade lost; offline bounce faded instead of immediate Ultra | yes | Offline swaps immediately; realtime fade records `fade_strikes` and replays after swap; regression tests added |
| **M1** | `crossbeam_queue::ArrayQueue::pop` can spin on SCHED_FIFO audio thread | yes | Removed `crossbeam-queue`; back on wait-free `rtrb` (incoming cap 4, worker local unsent slot); regression test added |
| **M2** | Reverting layout change mid-fade jumped gain back to 1.0 in 1 sample | yes | Smooth ramp-back (`Fade::In`) from current fade position; regression test added |
| **M3** | Struck physical keys could cull to 0 and lose sympathetic response | yes | Floored undamped culling at `symp_len[k]` and restored prefix; regression test added |
| **M4** | Measured cull threshold retired whole keys instead of trailing chunks only | yes | Kept `ACTIVITY_THRESHOLD` for whole-key retirement, cull level for trailing chunks only; regression test added |
| **M5** | Adaptive load observed per segment instead of per host block | yes | Accumulated per block and observed once in `end_block()` (called by `audio.rs` and `render`); regression test added |
| **M6** | 8-tap Blackman upsampler only reached −13 dB image rejection at 19 kHz | yes | Replaced with 32-tap Kaiser ($\beta = 8$) polyphase FIR (> 70 dB rejection, ≤ 0.2 dB to 18 kHz); frequency-response tests added |
| **M7** | ¼-rate sympathetic linear interpolation left −42 dB image at 11 kHz | yes | Replaced with 16-tap Kaiser 4× polyphase FIR (> 70 dB rejection); spectral test added |
| **M8** | Merged physical strings applied only string 0's `StringEdits` | yes | Applied `StringEdits` per source mode before merging; regression test added |
| **M9** | Merged physical strings used `uc_w[0] = 1` under una corda | yes | Scaled merged modes by RMS una corda weight (matching compliance/strike energy); unit + integration tests added |
| **L1** | `PluginRenderImpl::set` returned `Err` on 250 ms timeout while `offline` stayed set | yes | Returns `Ok(())` so host and plugin agree |
| **L2** | Missing regression tests for above + physical energy passivity after culling | yes | Added all regression tests including physical energy passivity test |
| **L3** | `ParamDesc::parse` didn't round fractional text for `Scale::Integer` | yes | Rounded in `parse` for `Scale::Integer`; unit test added |
| *Guess* | Physical cull bound mixed `gamma` and `slope_weight` magnitudes | yes | Normalized per-key `cull_weight` in `0..=1`; unit test added |

### Review 2 — GLM-5.3 (2026-12-11)

| # | Point | Right? | Done |
| --- | --- | --- | --- |
| **O1** | Unison partial straddling `partial_fmax_hz` could merge non-prefix strings while `merged_weight` indexes `uc_w[..merged_count]` | minor edge case (no crash/passivity break; audible only under soft pedal on a single straddling partial) | Recorded; defer unless a per-string mask is needed |
| — | `exchange.rs`, `engine.rs`, `resample.rs`, `physical/{coeffs,engine}.rs`, `piano` + `params` | 0 defects verified | — |
