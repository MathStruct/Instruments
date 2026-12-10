---
title: "T-061 — Fit and validate (M5): differentiable refinement of the physical model and MAESTRO validation"
---
# T-061 — Fit and validate (M5): differentiable refinement of the physical model and MAESTRO validation

**Status:** done (D1–D6 accepted by the maintainer, 2026-12-10; listening check pending in `data/t022/t061-2026-12-10/`) · **Area:** julia, piano · **Depends on:** [[t-067-rust-physical-engine|T-067]] (done), [[t-060-phantom-partials|T-060]] (done), [[t-022-evaluation-protocol|T-022]] (done)

**Read for that:** [[t-022-evaluation-protocol|T-022]], [[t022-baseline|T-022 baseline]], [[t-058-physical-strings|T-058]], [[t-067-rust-physical-engine|T-067]], [[t-060-phantom-partials|T-060]], [[t-066-performance-error-measure|T-066]], [[piano-12-fitting-to-recordings|Piano 12]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[backlog-piano|Piano backlog]], [[piano-notes|Piano notes]].

**Why:** [[t-058-physical-strings|T-058]], [[t-067-rust-physical-engine|T-067]], and [[t-060-phantom-partials|T-060]] built the full physical piano model (`model = "physical"`, format v8: coupled 1–3-string unisons × V/H polarisations, 334-mode passive modal soundboard, coupled nonlinear Chaigne–Askenfelt/Hunt–Crossley hammer, real una corda, bass longitudinal phantom partials, refitted D5 residual knock, and T-057 mechanical noises) in Julia and Rust. [[t022-baseline|T-022's frozen baseline]] shows that `physical` already beats `measured-modal` on 16-layer velocity-centroid rank correlation (**0.922** vs 0.739; bass **0.974** vs 0.361) and real una corda `soft_pedal` on MAESTRO (**+0.17 / +0.06 dB** vs −1.36 / +0.57 dB), and matches/beats it on `restrike`. However, `physical` still lags `measured-modal` substantially on spectral and per-partial accuracy:

| Metric ([[t022-baseline\|T-022 baseline]]) | `measured-modal` | `physical` (T-058/T-060) |
| --- | ---: | ---: |
| Salamander held-out (116 notes) aligned MRSTFT (dB) | **4.72** | 7.52 |
| Salamander 5-key held-out slice aligned MRSTFT (dB) | **3.97** | 7.63 |
| Salamander partial envelope MAE 0–0.3 s / 0.3–2.0 s (dB) | **3.14 / 3.54** | 7.91 / 9.09 |
| Salamander early / mid decay-rate MAE (1/s) | **1.18 / 0.61** | 1.89 / 0.86 |
| Salamander 16-layer centroid MAE / bias (cents) | **122.1 / +9.5** | 376.3 / +266.9 (`C2–F#3`: **+469.9**) |
| MAESTRO 10 frozen pieces aligned MRSTFT / band MAE (dB) | **5.93 / 3.96** | 7.75 / 6.15 |

Inspection of `training/results/salamander/t058_params.toml` and `training/scripts/t058_physical.jl` pinpoints why:

1. **Degenerate Stage-1 hammer & velocity-law bounds:** `velocity_law` hit its grid floor `gamma = 0.26` with an unphysical `v_max = 19.4 m/s` (real *fff* hammer speed is ~3–5 m/s) and `v_min = 0.077 m/s`, while `width_ratio` collapsed to the lower bound `0.002` across `C3–G5` — producing ultra-short contacts and the +267 to +470 cent brightness bias.
2. **Coarse band-only soundboard scaling:** the 334 stereo modal soundboard gains `(out_re, out_im)`, `direct_gain`, and coupled low-mode `bridge_mu`/`sigma` were only rescaled smoothly in 1/3-octave bands rather than jointly optimized against recordings.
3. **Uncalibrated coupled string parameters:** `partial.sigma_int` and `partial.bridge_gamma` were copied from `measured-modal`'s uncoupled rate curves assuming flat `y0`, while `pol_angle`, `pol_detune_cents`, `gamma_h_ratio`, and unison `detune_cents` were fixed heuristics — never refined through the coupled `PhysicalPiano` simulator.
4. **Leakage hygiene:** T-058's Stage-1 fit included T-022's 5 held-out keys (`F#1, D#3, C4, A4, F#5`); T-061 must hold them out strictly so out-of-sample generalisation is real.

All of these degrees of freedom already exist inside format v8 (`PianoModelV8`). T-061 builds the differentiable refinement pipeline over `PhysicalPiano`, fits cleanly on Salamander only (CC BY 4.0, ADR-0007), refits downstream bass phantoms and residual knock, exports the refined v8 physical model, validates on Salamander + MAESTRO (10-piece T-022 and 50-piece T-066), and builds a fresh blinded T-022 listening pack.

## What (under proposed D1–D6)

1. **Differentiable physical model & exact adjoint (`InstrumentsTraining.PhysicalFit`, D2):**
   - Implement an exact discrete reverse-mode adjoint of `PhysicalPiano`'s delta-form implicit trapezoidal coupled-string + modal-soundboard recurrence (`training/src/PhysicalFit.jl`), using the **Implicit Function Theorem** for the coupled Hunt–Crossley Newton hammer contact ($\partial F / \partial \xi = -(\partial R/\partial \xi) / (\partial R/\partial F)$, storing only scalar contact quantities `(F, δ, v)` over contact samples) and reusing `NoteFit.stft_loss_grad!` for the multi-resolution STFT adjoint.
   - Verify gradients w.r.t. every active parameter class (`VelocityLaw`, `HammerParams`, `modal_mass_kg`, `freq_hz`, `sigma_int`, `bridge_gamma`, `soundboard` `out_re`/`out_im`/`direct_gain`/`bridge_mu`/`sigma`/`y0`) against central finite differences to `< 1e-6` relative error, and verify forward pass parity against `PhysicalPiano.render_physical` to `< 1e-12`.
2. **Leakage-free Salamander differentiable refinement (`training/scripts/t061_refine.jl`, D1, D3, D4):**
   - **Strict training split (CC BY 4.0 only, ADR-0007):** 24 sampled Salamander keys (`21:3:105` minus T-022's 5 frozen held-out keys `F#1=30, D#3=51, C4=60, A4=69, F#5=78` and mistuned `C8=108`) × 6 training velocity layers `{v1, v2, v4, v8, v12, v16}`, both mics (288 training recordings). Never touch T-022's 5 held-out keys, 4 held-out velocity layers `{v3, v6, v10, v14}`, MAESTRO, or MAPS during fitting.
   - **Smooth physical curve parameterisation across MIDI 21..108** (respecting Yamaha C5 string-count & wound/plain breaks):
     - Global: `VelocityLaw(v_min, v_max, gamma)` within physical hammer-speed bounds (`v_min ∈ [0.1, 0.8]`, `v_max ∈ [2.5, 7.0]` m/s, `gamma ∈ [0.4, 2.5]`), `bridge.y0`, `direct_gain[2]`, 334-mode stereo soundboard `(out_re, out_im)` + low-mode `bridge_mu[1..11]` and `sigma[1..11]` (regularised toward smooth L/R & T-012 prior).
     - Per-key smooth spline curves: `log10_f1mm`, `felt_p`, `felt_alpha`, `strike_pos`, `width_ratio`, `pol_angle`, `modal_mass_kg`, unison `detune_cents` scale, `pol_detune_cents`, `gamma_h_ratio`, plus smooth per-key deviation curves on `sigma_int` and `bridge_gamma` for partials 1–8 (penalised toward the smooth physical law, following [[piano-12-fitting-to-recordings|Piano 12]] Step 3 / [[t-038-slow-tail-beyond-six-seconds|T-038]]).
     - Joint multi-resolution STFT log-magnitude loss (512 / 2048 / 8192 Hann, 0–2.0 s, noise-floor gated, stereo L+R) + partial early/mid decay-rate term + velocity-centroid regulariser + smoothness/L2 priors, trained with Adam + cosine schedule (and closed-form/ridge polish on linear stereo radiation gains).
   - **Downstream refit & export (format v8 unchanged):** refit T-060 bass `[phantom]` modes on the refined bass keys (holding out `F#1`), refit D5 residual parametric `[attack]` knock on the 24 training keys (interpolated cleanly to the 30-key grid), attach T-057 `[noises]`, regenerate 27-event `f32`-rounded `golden.safetensors`, and export `models/piano/salamander-c5-physical/<date>/` (removing superseded `2026-12-09/`).
3. **Objective validation on Salamander & MAESTRO + blinded T-022 listening pack (D5, D6):**
   - Run `training/scripts/t022_eval.jl objective --maestro 10` on the refined physical model through the real Rust `PianoEngine`, plus a full 50-piece T-066 MAESTRO context benchmark (CC BY-NC-SA 4.0, validation only per ADR-0007).
   - Commit separated results (`training/results/salamander/t061_*`, `t022_physical_t061*` under CC BY 4.0; `training/results/maestro/t022_physical_t061*`, `t061_maestro50_*` under CC BY-NC-SA 4.0) and a three-way validation scorecard (`docs/evaluation/t061-validation.md`: `measured-modal` v8 vs `physical` T-058/T-060 baseline vs `physical` T-061 refined).
   - Generate a fresh blinded T-022 ABX + MUSHRA listening pack in gitignored `data/t022/t061-<date>/` comparing `measured-modal`, `physical-t058`, and `physical-t061` against the recordings.
   - Keep the shipped CLAP plugin on `models/piano/salamander-c5/2026-12-09/` (`measured-modal`) until the maintainer reviews the objective scorecard and blinded listening results (D6 a).

Out of scope (under proposed D1–D6): format v9 or Rust physical DSP changes, switching the shipped CLAP plugin default or refreshing shipped `demos/` (gated on maintainer listening approval), adding CLAP parameter id 20 (*Phantom partials*), fitting any shipped parameter on MAESTRO or MAPS (ADR-0007), multithreading (T-024), and quality levels (T-029).

## Decisions

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Model format & Rust engine changes | (a) **Stay on format v8 (`PianoModelV8`) with zero Rust DSP changes** — refine entirely within v8's existing physical tensors (`[velocity]`, `key.*`, `partial.*`, `soundboard.*`, `[bridge]`, refitted `[phantom]` and `[attack]`); (b) Bump to format v9 to add per-key soundboard coupling matrices or per-partial stereo gains in Rust | **(a)**: T-058 left massive headroom inside v8 (`v_max = 19.4 m/s`, `width_ratio = 0.002`, coarsely band-scaled 334-mode board, unrefined `bridge_gamma`/`sigma_int`/unisons). Exhausting pure v8 physics first keeps Rust DSP and CPU cost untouched and establishes whether any v9 extension is actually needed |
| **D2** | Differentiable engine & gradient computation | (a) **Exact discrete reverse-mode adjoint of `PhysicalPiano`'s delta-form trapezoidal recurrence (`InstrumentsTraining.PhysicalFit`) with Implicit Function Theorem hammer-contact differentiation + `NoteFit.stft_loss_grad!`** (verified `< 1e-6` rel err against central finite differences); (b) Differentiate `PhysicalPiano.step_sample!` directly through `Enzyme.autodiff` over 96,000 samples | **(a)**: avoids multi-GB Enzyme reverse tape and LLVM instability on the bracketed 30-iteration Newton loop, runs 10–50× faster with zero allocations in the backward pass, and guarantees machine-exact gradients for the exact forward recurrence |
| **D3** | Training split & regularisation (ADR-0007) | (a) **Fit exclusively on 24 Salamander training keys × 6 layers (`{v1,v2,v4,v8,v12,v16}`), strictly holding out T-022's 5 frozen keys (`F#1, D#3, C4, A4, F#5`) and 4 held-out velocity layers (`{v3,v6,v10,v14}`)** via smooth curves across MIDI 21..108 + penalised per-partial `sigma_int`/`bridge_gamma` deviation curves (partials 1–8), shipping the 24-key smooth model so the 5-key score stays 100 % out-of-sample; (b) Validate on 24 keys first, then re-fit on all 29 valid keys for export | **(a)**: smooth curves across 24 keys already span 3–6 semitones; keeping the 5 frozen keys strictly untouched on the exported model makes the T-022 held-out-key metric an honest measure of unsampled-key interpolation (we can still check (b) later only if a large 24-vs-5-key gap appears) |
| **D4** | Damper release (`sigma_damped`) & una corda (`uc_felt_scale`) | (a) **Keep T-039 `sigma_damped` and `uc_felt_scale = 0.75` fixed in the primary fit** and measure how much fixing the onset/tail balance alone improves MAESTRO `after_release` (+4.55 dB) while preserving `soft_pedal` (+0.17 / +0.06 dB); only test a Salamander-only early-drop damper refit (`harmL/S/V3` 0–0.4 s) as a controlled ablation if `after_release` stays significantly worse than `measured-modal` (+2.22 dB); (b) Aggressively refit `sigma_damped` upfront | **(a)**: preserves the C4 damped T60 (~1.5 s) relied on by `clap-validator` and plugin release tests, isolates onset-vs-damper error cleanly, and never fits on MAESTRO (ADR-0007) |
| **D5** | MAESTRO validation & listening pack scope | (a) **Run both T-022's frozen 10-piece MAESTRO suite AND T-066's full 50-piece MAESTRO context benchmark** (CC BY-NC-SA 4.0, validation only), publish the three-way table (`measured-modal` vs `physical` T-058 vs `physical` T-061) in `docs/evaluation/t061-validation.md`, and generate a blinded T-022 ABX + MUSHRA pack in `data/t022/t061-<date>/`; (b) Run T-022's 10-piece MAESTRO slice only | **(a)**: 50-piece Rust rendering takes ~2.5 min and closes the loop directly against T-066 and T-067's 50-piece context tables (`onset`, `after_release`, `pedal_down`, `half_pedal`, `soft_pedal`, `restrike`, `notes_8plus`) |
| **D6** | Shipped CLAP plugin default (`measured-modal` vs `physical`) | (a) **Keep the shipped CLAP plugin on `models/piano/salamander-c5/2026-12-09/` (`measured-modal`) in T-061**; commit the refined `models/piano/salamander-c5-physical/<date>/`, update Rust golden/physical tests to it, and gate switching the plugin default (plus demo refresh) on maintainer review of the objective scorecard and blinded T-022 listening test; (b) Switch the shipped CLAP plugin default to `physical` inside T-061 automatically if objective MRSTFT beats `measured-modal` | **(a)**: honours [[t-022-evaluation-protocol|T-022]] (blinded listening decides before changing the shipped instrument and demos) and respects Raspberry Pi 3 CPU headroom (26 % vs 6.7 % desktop core before T-024/T-029) |

## Done when

- The maintainer has approved D1–D6 before implementation starts.
- **Spec-driven unit tests (written first by an independent model family, in `training/test/physicalfit_spec.jl`):**
  - Forward-pass parity of `PhysicalFit` against `PhysicalPiano.render_physical` to `< 1e-12` (single notes, multi-string unisons, V/H polarisations, coupled + feed-forward board, coupled nonlinear hammer with `felt_alpha > 0`).
  - Exact gradient check of every parameter group (`VelocityLaw`, `HammerParams` incl. `felt_k`, `felt_p`, `felt_alpha`, `strike_pos`, `width_ratio`, `pol_angle`, `modal_mass_kg`, per-mode `freq_hz`, `sigma_int`, `bridge_gamma`, soundboard `out_re`/`out_im`/`direct_gain`/`bridge_mu`/`sigma`/`y0`) against central finite differences to `< 1e-6` relative error on both time-domain and multi-resolution STFT losses.
  - Synthetic parameter-recovery test: starting from perturbed hammer + soundboard + coupling parameters on a synthetic target note, the optimizer monotonically reduces loss and recovers the true parameters within tight tolerance.
  - Passivity & physical-bound invariants: every exported parameter satisfies format v8 validation (`felt_p > 1`, `strike_pos ∈ (0, 0.5)`, `sigma_damped >= sigma_int >= 0`, `bridge_mu[m] == 0` for `m > n_coupled`, `v_max > v_min > 0`, `gamma > 0`, non-increasing `mechanical_energy` under zero excitation).
  - Leakage guard test: verifies T-022's 5 frozen held-out keys (`30, 51, 60, 69, 78`) and 4 held-out velocity layers (`3, 6, 10, 14`) are excluded from the training key/layer lists.
- **Differentiable refinement & exported model:**
  - `training/src/PhysicalFit.jl` and `training/scripts/t061_refine.jl` refine the physical model cleanly on the 24 Salamander training keys × 6 layers (CC BY 4.0 only, ADR-0007), refit T-060 bass `[phantom]` (excluding `F#1`) and D5 residual `[attack]`, and export `models/piano/salamander-c5-physical/<date>/` (format v8, golden parity `< 1e-4` rel peak across block sizes 1, 64, 513 in Rust; superseded `2026-12-09/` removed).
  - Clear, substantial improvement over the T-058/T-060 baseline on T-022's **out-of-sample** Salamander held-out velocity set (116 notes), 5-key held-out slice (`F#1, D#3, C4, A4, F#5`), 16-layer centroid bias/MAE, and MAESTRO 10-piece & 50-piece validation (no cherry-picking; honest gap report vs `measured-modal`).
- **Validation artefacts & blinded listening pack:**
  - Separated results committed under `training/results/salamander/t061_*` / `t022_physical_t061*` (CC BY 4.0) and `training/results/maestro/t022_physical_t061*` / `t061_maestro50_*` (CC BY-NC-SA 4.0).
  - Three-way comparison written to `docs/evaluation/t061-validation.md` and linked from [[testing-and-evaluation|Testing and evaluation]].
  - Blinded T-022 ABX + MUSHRA listening pack built at gitignored `data/t022/t061-<date>/` (`0` secret leaks, ready for `python3 scripts/listening-test.py`).
- **Independent cross-family review** of `PhysicalFit.jl`, `t061_refine.jl`, exported model provenance/validation, and leakage hygiene triaged with regression tests for every reproduced finding.
- **All `AGENTS.md` gates green:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo nextest run`, `cargo test -p instruments-piano`, `julia --project=training -e 'using Pkg; Pkg.test()'`.
- **Vault updated:** [[piano-12-fitting-to-recordings|Piano 12]], [[testing-and-evaluation|Testing and evaluation]], [[piano-notes|Piano notes]], this page moved to [[done|Done]], and [[status|Status]] overwritten (with maintainer listening follow-up in *Left over from done tasks*).

## Outcome (2026-12-10)

### 1. Differentiable physical model & refinement pipeline
- **`InstrumentsTraining.PhysicalFit` (`training/src/PhysicalFit.jl`, wired into `InstrumentsTraining.jl` and `runtests.jl`):**
  - Frozen leakage-free split (`T061_TRAIN_KEYS` = 24 keys from `21:3:105` excluding `T061_HELD_OUT_KEYS = [30, 51, 60, 69, 78]` and `C8 = 108`; `T061_TRAIN_LAYERS = [1, 2, 4, 8, 12, 16]` excluding `T061_HELD_OUT_LAYERS = [3, 6, 10, 14]`) enforced by `assert_no_leakage`.
  - Exact chunk-checkpointed discrete reverse-mode adjoint of `PhysicalPiano`'s delta-form implicit trapezoidal coupled-string + modal-soundboard recurrence (`render_single_note_trace`, `backprop_single_note`, `board_forward_and_grad`, `note_stft_loss_and_grad`) with **Implicit Function Theorem** differentiation through the coupled Hunt–Crossley Newton hammer (`< 1e-12` forward parity vs `render_physical`; `4.99e-8` worst central-FD relative error across all 22 `NoteGrad` fields).
  - Smooth 11-knot keyboard curve parameterisation (`PhysicalCurveParam`, `pack_physical_param`, `unpack_physical_model`, `pullback_physical_param`, `regularization_loss_and_grad`, `refine_single_note`) guaranteeing all format-v8 physical bounds and exact passivity for any finite `θ` (verified to `±1e6`).
- **Leakage-free Salamander refinement & v8 export (`training/scripts/t061_refine.jl`, shared export/phantom hooks in `t058_physical.jl` and `t060_phantom.jl`):**
  - Three-stage 48 kHz stereo training (`120 / 280 / 180` steps, `batch = 24`, `n_dev_partials = 12`, ~10 min on 8 threads) with per-key `max_hz` + active-bin weighting, noise-floor-gated 512/2048/8192 MRSTFT loss, velocity-centroid term, and stereo per-partial envelope & decay-slope terms. Velocity law settled from T-058's degenerate `(0.077, 19.41, 0.26)` to realistic `(0.377, 6.359, 0.599)`.
  - Refitted T-060 bass `[phantom]` modes on the 7 training bass keys excluding held-out `F#1 = 30` (`t061_phantom.toml`) and D5 residual `[attack]` knock on the 24 training keys with exact linear dB interpolation to the 5 held-out keys and `C8`, attached T-057 `[noises]`, regenerated the 27-event 2.0 s `f32`-rounded golden vectors, and exported `models/piano/salamander-c5-physical/2026-12-10/` (`format_version = 8`, `CC-BY-4.0`, Salamander-only sources; superseded `2026-12-09/` removed; Rust test paths updated; shipped CLAP plugin stays on `measured-modal` per D6 a).

### 2. Validation summary ([[t061-validation|T-061 validation]])
Full tables in [[t061-validation|T-061 validation]], `training/results/salamander/t022_physical_t061*` / `t061_*` (CC BY 4.0), and `training/results/maestro/t022_physical_t061*` / `t061_maestro50*` (CC BY-NC-SA 4.0, validation only per ADR-0007):

| Metric | `measured-modal` | `physical` (T-058/T-060) | `physical` (T-061) |
| --- | ---: | ---: | ---: |
| Salamander held-out (116 notes): raw / aligned MRSTFT (dB) | **4.61 / 4.72** | 7.42 / 7.52 | **6.00 / 6.20** (−1.42 / −1.32 dB) |
| Salamander 5-key unseen slice: raw / aligned MRSTFT (dB) | **3.88 / 3.97** | 7.45 / 7.63 | **6.09 / 6.41** (−1.36 / −1.22 dB) |
| Salamander partial env MAE 0–0.3 s / 0.3–2.0 s (dB) | **3.14 / 3.54** | 7.91 / 9.09 | **5.66 / 6.50** (−2.25 / −2.59 dB) |
| Salamander 16-layer centroid MAE / bias (cents) | **122.1 / +9.5** | 376.3 / +266.9 | **164.2 / −44.3** (`A0–B1` **63.2**) |
| Salamander 16-layer centroid Spearman $r$ / monotonicity | 0.739 / 0.763 | 0.922 / 0.823 | **0.932 / 0.867** (5-key **0.980 / 0.987**) |
| MAESTRO 10 frozen pieces: raw / aligned MRSTFT / band MAE (dB) | **7.04 / 5.93 / 3.96** | 8.40 / 7.75 / 6.15 | **7.41 / 6.60 / 5.13** |
| MAESTRO 50 pieces: band MAE / `pedal_down` / `soft_pedal` / `restrike` (dB) | **3.74** / −1.11 / −0.94 / −0.37 | 6.05 / −2.46 / +0.58 / −0.02 | **5.02** / **−1.25** / **−0.22** / **+0.01** |

Generated a fresh 3-way blinded T-022 ABX + MUSHRA listening pack at gitignored `data/t022/t061-2026-12-10/` (16 ABX trials against `physical-t061` + 12 MUSHRA items comparing `measured-modal`, `physical-t058`, `physical-t061`, hidden ref, and low anchor; 120 clips, 0 label leaks, `answer_key.json` mode `0600`).

### 3. Spec tests, independent cross-family review triage & gates
- **Spec-driven tests (DeepSeek V4.1 Flash, written first from spec):** `training/test/physicalfit_spec.jl` (720 lines, 295 assertions; Codex tightened `relstep` from `1e-3` to `1e-5` to avoid O(h²) FD truncation on 3 assertions).
- **Implementation:** Codex (`gpt-6.2-sol`) in isolated worktree; main session upgraded `t061_refine.jl`'s objective (per-key `max_hz`, active-bin weighting, stereo partial-envelope frames, `n_dev_partials = 12`, 120/280/180 steps), cutting Salamander held-out MRSTFT from 7.04 → 6.20 dB and MAESTRO 10-piece aligned MRSTFT from 7.73 → 6.60 dB.
- **Independent cross-family reviews (live Julia probes):**
  - **GLM-5.3 (Part 1, Probes 1–2):** 0 genuine defects across 180+ edge-case adjoint checks (`felt_alpha == 0`, `soft == 1.0` on 1–3 strings, `width_ratio == 0`, hammer bounce, `compliance` boundary, `vel == 0`, and 4-arg vs 5-arg `board_forward_and_grad` agreement to `4e-20`).
  - **DeepSeek V4.1 Flash (Part 2, Probes 3–7):** verified DC/Nyquist `rfft` adjoint (`1.0000`), `pullback_physical_param` FD (`7.2e-7`–`2.5e-6`), extreme `±1e6` bounds, 0 mechanical-energy increases across all 88 exported keys × 44.1/48/96 kHz, exact linear `attack.power_db` interpolation, and live 144-WAV split-only export. Caught 1 low-severity conditioning defect (**L1**: `spans` decay-rate loss in `t061_refine.jl` used `+ eps()` instead of the band noise floor, causing `max|dy| = 1125.5` and FD ratio `-0.059` on notched/silent predicted partials) → reproduced, fixed with `fl_band` noise floor (`max|dy| = 0.0066`, FD ratio `1.00000008`), permanent regression test kept in `physicalfit_spec.jl`.
- **All `AGENTS.md` gates green:**
  - `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (0 warnings)
  - `cargo nextest run --no-fail-fast`: **523 passed**, 0 failed, 2 skipped
  - `cargo test -q -p instruments-piano`: **128 passed**, 0 failed, 1 ignored (`gui_x11`)
  - `julia --project=training -e 'using Pkg; Pkg.test()'`: **14,368 / 14,368 passed** (incl. 298 assertions in `physicalfit_spec.jl`).
