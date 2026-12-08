---
title: "T-067 — Format v7, Rust physical engine with coupled nonlinear hammer and real una corda"
---
# T-067 — Format v7, Rust physical engine with coupled nonlinear hammer and real una corda

**Status:** done (D1–D6 accepted by the maintainer, 2026-12-08; listening check pending) · **Area:** rust, julia, piano · **Depends on:** [[t-058-physical-strings|T-058]] (done)

**Read for that:** [[t-058-physical-strings|T-058]] (*Outcome*, *Draft Format v7 specification*), [[piano-model-file|Piano model file]], [[piano-13-real-time-implementation|Piano 13]], [[t-010-pedals|T-010]] (D4), [[t-056-sympathetic-resonance|T-056]], [[t-057-mechanical-noises|T-057]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[backlog-piano|Piano backlog]], [[piano-notes|Piano notes]].

**Why:** [[t-058-physical-strings|T-058]] built and fitted the Julia physical piano model (`InstrumentsTraining.PhysicalPiano`: unconditionally passive delta-form trapezoidal coupled strings across 1–3 strings × V/H polarisations, 334-mode passive modal soundboard from T-012, coupled nonlinear Chaigne–Askenfelt + Hunt–Crossley hammer solved by safeguarded Newton, real una corda, and D5 refitted broadband knock), and split the Rust implementation and model format out into T-067. Today, format v6 (`PianoModelV6`, `PianoModelFile.jl`) and `PianoEngine` (`crates/dsp`) only understand `model = "measured-modal"`. T-067 introduces **format v7** supporting both `measured-modal` and `physical` (T-058 D4 a), implements the real-time SIMD physical engine in Rust with the coupled nonlinear hammer (absorbing T-059 per T-058 D3 a) and real una corda (replacing T-010 D4 on physical models), exports the T-058 Salamander physical model with refitted D5 knock and golden vectors, verifies golden parity and real-time allocation safety, and benchmarks physical vs measured-modal on T-066's MAESTRO suite.

## What

1. **Format v7 in Julia and Rust (D1):** bump `PianoModelFile.jl` and `crates/model-format` to `format_version = 7` (`PianoModelV7`), supporting both `model = "measured-modal"` (unchanged v6 tables/semantics) and `model = "physical"` (100 % sample-rate independent, zero sampled tables, matching T-058's draft spec plus self-contained `[attack]` velocity grid and extended `golden.safetensors` event kinds for continuous sustain, soft, and sostenuto). Keep Rust and Julia validation lists strictly equal.
2. **Physical model export & v7 measured model (D2, D5):**
   - Bump `models/piano/salamander-c5/2026-12-08/` to format v7 (`model = "measured-modal"`, bit-identical audio; shipped plugin stays on it until T-061 closes the partial-error gap).
   - Add an export driver in Julia (`training/scripts/t058_physical.jl export`) that fits the D5 residual parametric knock on Salamander's 30 keys × 6 layers (CC BY 4.0 only, ADR-0007), attaches T-057's release/pedal noises, renders `golden.safetensors` (notes across the keyboard, chord, re-strike during contact, half-pedal, sostenuto, real una corda, knock & noises), and writes `models/piano/salamander-c5-physical/2026-12-08/` (format v7, `model = "physical"`).
3. **Rust physical engine (`crates/dsp/src/piano/physical/`, D3, D4):**
   - Unconditionally passive delta-form trapezoidal string bank in `pulp` runtime-dispatched SIMD `f32` (~15,930 modes across 88 keys on `salamander-c5-physical`, SoA padded to `PAD = 16` per key).
   - `f64` scalar bridge solve, `n_coupled` (11) two-way coupled board modes, and safeguarded Newton–Raphson coupled nonlinear hammer (`solve_hammer_force`, `tol = 1e-12`, `max_iter = 30`, 1–3 Gauss–Seidel sweeps for simultaneous chords; zero allocations).
   - Block-wise `pulp` SIMD `f32` feed-forward soundboard bank (323 of 334 modes with `bridge_mu == 0`, 4 vectors in flight across the 64-sample block).
   - Real una corda (latched at strike: per-string strike weights + `uc_felt_scale` stiffness scaling), continuous half-pedalling (`coeff!` exact blend per chunk), sostenuto, sympathetic bridge coupling, activity tracking (separating `struck` keys for `sounding` from sympathetically ringing keys), and shared `AttackBank` for D5 knock + T-057 noises.
   - Internal dispatch inside `PianoEngine` (`MeasuredCore` | `PhysicalCore`) so `Processor`, `Worker`/`SettingsRequests` (tuning, sustain, release, brightness, contact, note edits), `PedalSettings`, `EngineView`, and `instruments-demos` work seamlessly on both model kinds while keeping `MeasuredCore` untouched and bit-identical.
4. **Benchmarks, T-066 MAESTRO A/B & listening (D6):**
   - Add `--model <dir>` to `instruments-demos` (`measure` and `render`).
   - Benchmark physical vs measured CPU cost on a dense pedalled passage (`cargo run --release -p instruments-dsp --example ...`).
   - Run T-066's 50-piece MAESTRO comparison on `salamander-c5-physical` vs `salamander-c5` (validation only, ADR-0007) and write A/B listening clips to `data/t067/`.

Out of scope: editor *String* scope UI and `STRG` overrides (T-068), switching the shipped CLAP plugin default away from `measured-modal` (T-061), phantom partials (T-060), differentiable refinement of physical parameters (T-061), multithreading (T-024), quality levels (T-029), and refreshing shipped `demos/` (shipped plugin sound does not change under D2 a).

## Decisions (accepted by the maintainer, 2026-12-08)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Format v7 schema (`measured-modal` + `physical`, `[attack]`, `[noises]`, `golden`) | (a) **Single `format_version = 7` (`PianoModelV7` with `ModelData::Measured \| Physical`)**: `measured-modal` keeps v6's exact tables/semantics; `physical` adds `[velocity]`, `[bridge]`, `soundboard_modes`, `coupled_soundboard_modes`, and T-058's physical string/hammer/board tensors (zero sampled tables). Optional `[attack]` on `physical` adds `attack.velocities [Va] f32` + `below_first_db_per_velocity` in `[attack]` (playing with `L = 0`, no `hann_contact` envelope, matching `t058_physical.jl`); `[noises]` keeps v6's 6 tensors (`pedal_breath_excite_db` silent `<= -199 dB` on `physical` until T-061). `golden.safetensors` extends `events.kind` backwards-compatibly: `1` note-on, `2` note-off, `3` sustain down, `4` sustain up, `5` sustain travel (`0..1`), `6` soft travel (`0..1`), `7` sostenuto (`>= 0.5`); (b) Separate format `piano-physical` v1 alongside `piano-modal` v6; (c) Format v7 is `physical` only, dropping `measured-modal` | **(a)**: matches T-058 D4 (a), shares manifest/golden/attack/noise validation between both models without duplicating formats, keeps v6 `measured-modal` golden events 100 % compatible, and lets `physical` golden tests cover half-pedalling, real una corda, and sostenuto |
| **D2** | Committed models & shipped plugin default | (a) **Keep shipped CLAP plugin on `models/piano/salamander-c5/2026-12-08/` (bumped to v7 `measured-modal`, bit-identical audio) and commit `models/piano/salamander-c5-physical/2026-12-08/` (v7 `physical`, CC BY 4.0, with D5 knock, T-057 noises, golden)**; add `--model <dir>` to `instruments-demos` for A/B and T-066; (b) Compile both models into `crates/piano` with a plugin model-switch parameter now; (c) Switch the shipped plugin to `salamander-c5-physical` immediately | **(a)**: enforces T-058 D4 (a) (zero sound regression or plugin binary bloat while T-060/T-061 close the remaining per-partial gap), requires no demo refresh, and gives full Rust A/B + T-066 benchmarking immediately |
| **D3** | Precision & SIMD kernel for the physical engine | (a) **Hybrid `f32` SIMD + `f64` scalar core**: `pulp` runtime-dispatched SIMD `f32` for the ~15,930 string modes (`PAD = 16` SoA, delta-form velocity-scaled `(u, p)`, precomputed free/damped sets + zero-alloc exact `coeff!` half-pedal blend) and block-wise SIMD `f32` for the 323 feed-forward board modes (4 vectors in flight across the 64-sample block); `f64` for the scalar bridge solve, the 11 two-way coupled board modes, and `solve_hammer_force` Newton (`tol = 1e-12`, `max_iter = 30`, 1–3 Gauss–Seidel sweeps); verified against a pure-`f64` Rust oracle and Julia golden (`<= 1e-4` rel peak) plus a 20 s A0 precision/passivity test at 44.1/48/96 kHz; (b) Full `f64` SIMD everywhere; (c) Full `f32` everywhere including hammer Newton | **(a)**: keeps string memory in L2 (~640 KB) and preserves AVX-512/AVX2/NEON throughput (critical for Raspberry Pi 3 headroom), while `f64` on the cheap scalar bridge/hammer path eliminates `f32` underflow on treble `K·δ^p` (`K ~ 1e12, δ ~ 1e-5`) and preserves exact discrete passivity |
| **D4** | `PianoEngine` integration & parameter mapping on `physical` | (a) **Internal dispatch inside `PianoEngine` (`MeasuredCore \| PhysicalCore`)** keeping the existing `Processor` / `Worker` / `SettingsRequests` / `EngineView` API untouched. On `PhysicalCore`: **real una corda** (`Event::Soft` latched at strike → string weights + `uc_felt_scale`; `soft_depth_db` ignored); **tuning** (`a4_hz`, `tuning`, `stretch`, `temperament`, `root`, `mts`, `NoteField::Tune`) scales `partial.freq_hz` via `tuning.rs` + `Worker`; **sustain / release** scale `sigma_int` / `sigma_damped` (`>= sigma_int`); **voicing** (`NoteField::Level` scales strike speed `v_H` by `10^(dB/20)` and noise level; `Contact` scales `felt_k` by `contact^(-(felt_p+1))`; `Brightness` scales `felt_k` by `10^(0.25·b)`); **sympathetic** (`amount == 0` excludes un-struck keys from the bridge while keeping struck keys' own unisons/board coupled; `amount > 0` runs the exact passive global bridge); **activity** separates `struck` (`sounding` on keyboard) from sympathetic ringing (`is_active()`); (b) Separate `PhysicalPianoEngine` type outside `PianoEngine` | **(a)**: one engine interface across `crates/dsp`, `crates/piano`, `crates/demos`, T-066, and T-068; `MeasuredCore` stays completely isolated and bit-identical; every existing parameter has a physically consistent, passive meaning |
| **D5** | D5 refitted parametric knock & T-057 noises in `salamander-c5-physical` | (a) **Fit & include the D5 residual parametric knock (`[attack]`) and T-057 release/pedal noises (`[noises]`)** in `models/piano/salamander-c5-physical/2026-12-08/` (reusing `t058_physical.jl`'s missing-power rule so the modal board ring is not double-counted; CC BY 4.0 only); (b) Export the physical model without `[attack]` / `[noises]` | **(a)**: T-058 measured attack error dropping from 9.23 dB to 4.59 dB (treble 13.37 → 6.26 dB) with the refitted knock; including both `[attack]` and `[noises]` exercises the full v7 `AttackBank` path in golden tests and gives realistic T-066 A/B comparison |
| **D6** | CPU benchmark & T-066 MAESTRO A/B validation | (a) **Run both** a release CPU benchmark comparing physical vs measured on a dense pedalled passage AND a 50-piece T-066 MAESTRO A/B render/measure (`salamander-c5-physical` vs `salamander-c5`, validation only per ADR-0007, table in `training/results/maestro/`, excerpts in `data/t067/`); (b) Run the CPU benchmark only, defer T-066 MAESTRO A/B to T-061 | **(a)**: gives immediate quantitative visibility into real-time cost and real-performance strengths/weaknesses (especially `pedal_down`, `soft_pedal`, `restrike`) before T-060/T-061 |

## Done when

- The maintainer has approved D1–D6 before implementation starts.
- **Format v7 (`training/src/PianoModelFile.jl`, `crates/model-format`):**
  - Both `model = "measured-modal"` and `model = "physical"` round-trip and validate identically in Julia and Rust; v1–v6 and invalid manifests/tensors (every range, positivity, Nyquist, shape, `bridge_mu`, `n_strings`, `n_partials`, `felt_p > 1`, `strike_pos`, `attack.velocities`, `golden` event kinds 1–7) are refused with clear errors.
  - `models/piano/salamander-c5/2026-12-08/` (v7 `measured-modal`) and `models/piano/salamander-c5-physical/2026-12-08/` (v7 `physical` with D5 knock, T-057 noises, golden) both load and validate cleanly.
- **Tests (written first from specification, independent model family):**
  - **Golden parity:** `PianoEngine` matches Julia's `golden.safetensors` within `max_abs_error_rel_peak` (`1e-4`) at block sizes 1, 64, and 513 for **both** `salamander-c5` (measured-modal) and `salamander-c5-physical` (physical: single notes, chord, re-strike during contact, half-pedal, sostenuto, real una corda, knock & noises).
  - **Physics & numerical invariants in Rust:**
    - Hybrid `f32` SIMD matches a pure-`f64` scalar oracle across free, damped, half-pedal blended, contact, and simultaneous-chord blocks.
    - Exact passivity & 20 s A0 frequency/decay precision at 44.1, 48, and 96 kHz (no energy growth, no NaN/Inf under 88-key vel-127 stress with sustain + extreme `Sustain`/`Release`/`Brightness`/`Contact`).
    - Block-size independence (1 / 64 / 513 samples agree within `f32` rounding).
    - Coupled nonlinear hammer: velocity raises centroid and shortens contact; re-strike during contact and moving-string interaction; simultaneous multi-key chord Gauss–Seidel convergence.
    - Real una corda: soft pedal down excites unstruck string(s) solely via bridge, lowers onset loudness, shifts aftersound ratio, latches at strike without altering ringing notes.
    - Sympathetic resonance, silent-key holding, sostenuto, half-pedalling, undamped treble, `sounding` vs `is_active()`.
    - Live `Worker` coefficient swap (tuning, A4, stretch, temperament, Scala, `NoteEdits`) on a physical model without audio-thread allocation or state blow-up.
  - **Real-time safety:** `no_alloc` passes on both `measured-modal` (existing plugin test) and `physical` (notes, simultaneous chords, all three pedals, noises, live `CoeffSet` swaps).
- **Benchmarks & A/B validation:**
  - Release CPU timing of `PhysicalCore` vs `MeasuredCore` on a dense pedalled passage recorded in *Outcome*.
  - T-066 50-piece MAESTRO A/B comparison recorded in *Outcome* and `training/results/maestro/` (ADR-0007 compliant), with A/B listening clips in `data/t067/` (untracked).
- **Independent cross-family review(s)** of critical sections (format v7 validation, SIMD physical kernel, coupled Newton hammer, real-time safety) triaged and every reproduced finding backed by a regression test.
- **All gates of `AGENTS.md` green:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo nextest run`, `cargo test -p instruments-piano`, `julia --project=training -e 'using Pkg; Pkg.test()'`, `cargo xtask bundle piano --release`, `clap-validator validate "target/bundled/Instruments Piano.clap"`, and `scripts/gui-smoke-test.sh` in `.#gui-test` (if plugin/GUI touched).
- **Vault updated:** [[piano-model-file|Piano model file]] (v7 spec), [[piano-13-real-time-implementation|Piano 13]], [[piano-notes|Piano notes]], this page moved to [[done|Done]], and [[status|Status]] overwritten.

## Outcome

### 1. Format v7 (`measured-modal` + `physical`) & committed models

- **Julia (`training/src/PianoModelFile.jl`, `training/src/ReferencePiano.jl`) & Rust (`crates/model-format/src/{lib,piano}.rs`):** bumped to `format_version = 7` (`PianoModelV7`, `ModelData::Measured(Box<MeasuredModel>) | Physical(Box<PhysicalModel>)`, `ManifestKind::Measured | Physical`). Strict `deny_unknown_fields` per model kind, matching validation rules on both sides, `RoundNearestTiesAway` golden sample counts, and extended `golden.safetensors` event kinds 1–7 (adding `5` sustain travel, `6` soft travel, `7` sostenuto). v1–v6 are refused naming the version.
- **`models/piano/salamander-c5/2026-12-08/`:** bumped to `format_version = 7` (`model = "measured-modal"`, bit-identical audio; shipped CLAP plugin stays on it per D2 a, so no demo refresh needed).
- **`models/piano/salamander-c5-physical/2026-12-08/`:** exported by `training/scripts/t058_physical.jl export` (CC BY 4.0 only, ADR-0007): 15,930 physical string modes (1–3 strings × V/H polarisations), 334 modal soundboard modes (11 two-way coupled), D5 refitted residual parametric knock across 30 Salamander keys × 6 layers (`[attack]`, played with `L = 0`), T-057 key-release and pedal noises (`[noises]`, `pedal_breath_excite_db` silent `≤ −199 dB`), `curve.log10_B` and `curve.cents_et`, and a 2.0 s 25-event golden rendered from exact `f32`-rounded tables (covering single notes, chords, re-strike during contact, half-pedal, sostenuto, real una corda, knock, and release/pedal noises). Size: 2.8 MB `model.safetensors`, 751 KB `golden.safetensors`.

### 2. Rust physical engine (`crates/dsp/src/piano/physical/`)

- **Architecture:** internal dispatch inside `PianoEngine` (`physical: Option<Box<PhysicalEngine>>`), keeping `MeasuredCore` untouched and bit-identical while sharing `Processor`, `Worker<T>` / `AudioExchange<T>`, `tuning.rs` (`key_cents_from`), `edits.rs`, `attack.rs`, `noises.rs`, and `EngineView`.
- **Hybrid SIMD + scalar kernel (`hammer.rs`, `coeffs.rs`, `kernel.rs`, `engine.rs`):**
  - `pulp` runtime-dispatched `f32` SIMD for all ~15,930 string modes (`PAD = 16` SoA, delta-form velocity-scaled `(u, p)`, exact `coeff_trapezoid_f32` contractive rounding guaranteeing `det ≤ 1` for all `σ ≥ 0`, precomputed free/damped + zero-alloc half-pedal blend) and block-wise SIMD `f32` (4 vectors in flight across 64 samples) for the 323 feed-forward soundboard modes.
  - Single hoisted `pulp::Arch::dispatch` (`StepChunk`) per 64-sample chunk over merged contiguous active-key runs.
  - `f64` scalar bridge solve, 11 coupled board modes, and safeguarded Hunt–Crossley Newton hammer (`tol = 1e-12`, `max_iter = 30`, 1–3 Gauss–Seidel sweeps).
  - Real una corda latched at strike (per-string strike weights + `uc_felt_scale`), continuous half-pedalling, sostenuto, passive global sympathetic bridge (`sympathetic_amount == 0` excludes unstruck keys), `struck` vs `is_active()` separation, `#![deny(unsafe_code)]`, zero audio-thread allocations.
- **Golden parity & spec suite:**
  - Spec-driven suite (`crates/dsp/tests/piano_physical_spec.rs`, 45 tests written independently by Claude Sonnet): all 45 pass, including golden parity `< 1e-4` rel peak at block sizes 1, 64, and 513 (and split `begin_block`/`render_segment`), 20 s A0 pitch/decay across 44.1/48/96 kHz, 88-key vel-127 stress, coupled hammer, real una corda, half-pedal, sostenuto, sympathetic resonance, live `Worker` swaps, noises, and `assert_no_alloc`.
  - `--model DIR` added to `instruments-demos` (`render` and `measure`).

### 3. Desktop CPU benchmark & T-066 MAESTRO 50-piece A/B (D6)

**Release CPU timing** (`target/release/instruments-demos render --no-ogg`, 8 demo pieces = 594.5 s stereo 48 kHz, 64-sample blocks, single thread; renders in gitignored `data/t067/bench_{measured,physical}/`):

| Model | Wall time (594.5 s audio) | % of 1 desktop core | Real-time factor |
| --- | --- | --- | --- |
| `salamander-c5` (`measured-modal`) | 40.0 s | **6.7 %** | 14.9× |
| `salamander-c5-physical` (`physical`, before SIMD dispatch hoist) | 173.2 s | 29.1 % | 3.4× |
| `salamander-c5-physical` (`physical`, hoisted single-dispatch `StepChunk`) | 148.0 s | **24.9 %** | **4.0×** |

**T-066 MAESTRO 50-piece A/B** (CC BY-NC-SA 4.0, validation only per ADR-0007; full table in `training/results/maestro/t067_physical_context.txt`, renders in gitignored `data/t067/maestro/`):

| Context | `measured-modal` (T-066) signed / `\|dB\|` | `physical` (T-067) signed / `\|dB\|` | Notes |
| --- | --- | --- | --- |
| Overall mean `\|err\|` | **3.74 dB** (overlap) | **6.05 dB** (all frames) | Confirms D2 (a): keep plugin on `measured-modal` until T-061 refines per-partial levels |
| `restrike` | −0.37 / +0.09 dB | **−0.02 / −0.22 dB** | Coupled nonlinear hammer eliminates restrike bias (`on-prt` −0.29 → +0.08 dB) |
| `soft_pedal` | −0.94 / +0.36 dB | **+0.58 / −0.15 dB** | Real una corda cuts `\|dB\|` cost; slight +0.58 dB warmth gives exact `uc_felt_scale` target for T-061 |
| `notes_8plus` (`on-prt`) | −1.15 dB | **−0.07 dB** | On-partial polyphony tracks Disklavier closely |
| `onset` | +2.62 / −1.44 dB | +3.51 / −2.28 dB | `<250 Hz` +4.36 dB (bass attack hot pre-T-061), while `≥4 kHz` improved +0.81 → −0.32 dB |
| `pedal_down` | −1.11 / +0.13 dB | −2.46 / +0.95 dB | Bridge admittance / radiation balance + pedal breath on physical → T-061 |
| `after_release` | +2.02 / −1.15 dB | +2.99 / −1.73 dB | Shared T-039 damper rates + hotter bass onset |

### 4. Independent reviews & gates

- **Implementation:** GLM-5.3 (`vibe --model glm-5-3`) in isolated worktree; main session fixed padding-lane `muted = true`, mid-chunk hammer release `in_contact` guard, 5 unit-test typos, and hoisted `StepChunk` single-dispatch SIMD.
- **Review 1 — Claude Opus (`claude -p --model opus`, read-only):** 0 high, 0 medium, 8 low/minor. Reproduced as failing tests and fixed all 4 actionable engine/numerical defects (kept as regression tests in `physical/{engine,coeffs}.rs`): same-sample strike+release damped contact geometry (#2), held-key ageing while silent (#3), tiny half-pedal step drift (#4), and `coeff_trapezoid_f32` `det > 1` by 2.1e-7 at `σ = 0` (#5, fixed via `next_down()` ULP nudge); plus Julia `RoundNearestTiesAway` (#6) and uniform `n_partials` assert (#8).
- **Review 2 — Mistral Large 4.0 (`vibe --model mistral-large-4-0`, live probes + cargo):** 0 high, 0 medium, 1 low, 1 minor. Confirmed 100k `coeff_trapezoid_f32` contractivity, 200k single-mode passivity, 20k Newton vs bisection oracle (`3.7e-14` max rel err), RT safety, format v7 parity, and `MeasuredCore` isolation. Reproduced and fixed the 1 low finding (`PhysicalModelData::velocity_weights(&[], ...)` empty-slice underflow panic, with regression test); minor `sympathetic_amount == 0` note is intentional per D4 (a).
- **All `AGENTS.md` gates green:**
  - `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (0 warnings)
  - `cargo nextest run` (439 workspace tests passed)
  - `cargo test -p instruments-piano` (112/112 single-process passed, 1 ignored GUI test)
  - `julia --project=training -e 'using Pkg; Pkg.test()'` (13,557/13,557 passed)
  - `cargo xtask bundle piano --release` + `clap-validator validate "target/bundled/Instruments Piano.clap"` (38 passed, 0 failed, 0 warnings, 6 skipped)
  - `nix develop .#gui-test -c scripts/gui-smoke-test.sh` (1/1 passed)
- **Listening renders (untracked):** 8 full demo pairs (`measured` vs `physical`) in `data/t067/bench_measured/wav/` and `data/t067/bench_physical/wav/`, plus 50 MAESTRO physical renders in `data/t067/maestro/`.
