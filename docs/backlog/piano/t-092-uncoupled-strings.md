---
title: "T-092 — Physical piano variant: uncoupled strings with fitted two-stage decay"
---
# T-092 — Physical piano variant: uncoupled strings with fitted two-stage decay

**Status:** done (2026-12-13; Pi 3 CPU column and blinded listening pending) · **Scope:** julia, rust, piano · **Depends on:** [[t-070-model-variants-and-selector|T-070]] (done), [[t-055-profiling-on-the-raspberry-pi-3|T-055]] (the Pi measurement decides whether this is needed)

**Read for that:** [[t-070-model-variants-and-selector|T-070]] (inventory, D2, D6), [[t-058-physical-strings|T-058]] D2, [[t-070-variants|T-070 variants]]

**What:** T-058 D2 (b) was turned down. Under it, the unison strings run uncoupled, each with fitted fast and slow decays, and the bridge only carries the sympathetic resonance. T-070 showed that the strings dominate the physical model's CPU; no soundboard variant changed the real-time factor by more than 2%. This is the largest CPU reduction left among the turned-down options. Its known loss is real una corda. Fit it as a model variant (T-070 D2) on T-061's split and score it with T-070's D5 table.

## Implementation design (2026-12-13)

- **I1 — Format v10 (backwards-compatible with v8 and v9).** Add an optional top-level manifest field `strings = "coupled" | "uncoupled"` on `model = "physical"` (absent = `"coupled"`; requires `format_version >= 10`; forbidden on `measured-modal` and on v8/v9). When `strings = "uncoupled"`, `coupled_soundboard_modes` must be `0` (so all `soundboard.bridge_mu == 0`). Both Rust (`crates/piano/src/model_file.rs`) and Julia (`training/src/piano/PianoModelFile.jl`) accept `format_version ∈ {8, 9, 10}` with identical validation. `[board_response]` and `attack.fitted_for_board` remain valid on v9 and v10. No new tensors are added; `salamander-c5-physical-uncoupled` uses `max_strings = 1`, `key.n_strings = 1`, `polarisations = 2` (`q = 0` fast/prompt, `q = 1` slow/aftersound), cutting total string modes from 15,930 to 6,184 (3,420 vs 10,020 in the 40-key passage).
- **I2 — Uncoupled string physics & self-term-subtracted passive sympathetic bridge (Julia + Rust).**
  - Outside the sympathetic bridge and hammer contact, every string mode advances independently without bridge velocity feedback ($v_b = 0$): $\Delta p_i = a_i p_i + b_i u_i$, $p_{\text{mid},i} = p_i + \Delta p_i$, $F_{\text{bridge}}[t] \mathrel{+}= \gamma_i p_{\text{mid},i}$, $u_i \mathrel{+}= 2\theta_i p_{\text{mid},i}$, $p_i \mathrel{+}= 2\Delta p_i$.
  - Hammer contact is per-key with compliance $B_k = \frac{h}{2 m_{H,k}} + \sum_{i \in k} c_i g_i^2$ (single scalar Newton solve per contact key, zero cross-key Gauss–Seidel sweeps).
  - Sympathetic resonance (T-056's self-term-subtracted resistive bridge in trapezoidal coordinates): runs only when `sympathetic_amount > 0`, `y0 > 0`, ≥ 2 undamped keys ($w_k < 1$) exist, and at least one undamped key is live/in contact; includes only modes with `string_idx == 0`, `pol_idx == 0`, `partial <= quality.sympathetic_partials` (default 16), `freq_hz < quality.sympathetic_fmax_hz` (default 4000 Hz), and `bridge_gamma > 0`. To preserve exact single-mode decay and unconditional discrete passivity, each sympathetic mode uses coupling $\alpha_i = \min(\text{bridge\_gamma}_i \sqrt{\eta_{\text{symp}}}, \sqrt{0.9 \cdot \frac{2\tanh(h\sigma_{k,i})}{h Y_0}})$, $\tilde\alpha_i = \alpha_i \sqrt{1+\theta_i^2}$, and self-term-subtracted damping $d_i^{\text{eff}} = (1+\theta_i^2)\tanh(h\sigma_{k,i}) - \frac{h}{2} Y_0 \tilde\alpha_i^2 \ge 0.1 d_i > 0$, solving $v_b = \frac{Y_0}{1 + Y_0 \sum c_j^{\text{eff}} \tilde\alpha_j^2} \sum \tilde\alpha_j (p_j + \delta_j^{\text{eff}} + c_j^{\text{eff}} g_j F_{k(j)})$ (with `sympathetic_amount` clamped to `0..=2`, default `1.0`). Discrete energy change is strictly $-2\sum d_i^{\text{eff}} p_{\text{mid},i}^2 - h Y_0 (\sum \tilde\alpha_i p_{\text{mid},i})^2 \le 0$; a single sounding mode cancels its own bridge term identically and decays at exact $\sigma_{k,i}$.
  - All soundboard modes run feed-forward (or convolution if `[board_response]` is selected); bass longitudinal phantoms (T-060), D5 knock, and T-057 noises operate identically to coupled physical.
- **I3 — Block-outer SIMD & single-barrier multithreading (Rust).**
  - Partition each uncoupled key's modes into a compact sympathetic prefix (`0..symp_total`, padded once to `PAD`) and `PAD`-aligned `rest_spans[k]`.
  - Non-contact, non-sympathetic spans run a block-outer, register-blocked `pulp` SIMD kernel (`K = 4` vectors in flight, inner loop `t in 0..n`, accumulating `f_transverse[0..n]` in registers).
  - Multi-threading on `RealTimePool` dispatches once per chunk (1 barrier per 64-sample block instead of 64 per-sample barriers), with worker-local `f_transverse`/`f_long` buffers summed after join.
  - Zero allocations on the audio thread; coupled `physical` models stay bit-identical.
- **I4 — Fit & export on T-061's split (Julia).**
  - `training/scripts/t092_uncoupled.jl` initializes from `salamander-c5-physical/2026-12-10` collapsed to `n_strings = 1`, `Q = 2` ($M_{\text{eff}} = n_s M_s$, $\gamma_{\text{eff}} = \sqrt{n_s}\bar\gamma$, $\sigma_{\text{fast}}^{(0)} = \min(\sigma_{\text{int}} + \frac{1}{2}Y_0 \gamma_{\text{eff},0}^2, 0.95\sigma_d)$, $\sigma_{\text{slow}}^{(0)} = \sigma_{\text{int}}$, board `bridge_mu` folded into `out_re`/`out_im` and `n_coupled = 0`), then refines on `T061_TRAIN_KEYS` × `T061_TRAIN_LAYERS` with separate fast (`q = 1`) and slow (`q = 2`) decay curves and per-partial deviations (strictly checked by `assert_no_leakage`).
  - Refits bass `[phantom]` (7 training bass keys, excluding `F#1`) and D5 `[attack]` knock (24 training keys, dB-interpolated to held-out keys), keeps T-057 `[noises]`, renders 27-event `f32`-rounded golden vectors (including sympathetic sustain resonance), and exports `models/piano/salamander-c5-physical-uncoupled/2026-12-13/` (format v10).
- **I5 — Evaluation & scorecard.** Score with T-022 (116 held-out Salamander notes + 10 frozen MAESTRO performances with T-066 contexts) and desktop `pi_passage` (1 and 4 threads), add the `uncoupled` row to [[t070-variants|T-070 variants]] (Pi column noted pending while the Pi is unavailable), and record the D6 outcome.

## Verification & review triage (2026-12-13)

- **Spec-driven tests (GLM-5.3):** `training/test/uncoupled_spec.jl` (1,025 assertions) and `crates/piano/tests/piano_uncoupled_spec.rs` (25 tests incl. RT `assert_no_alloc`, threading parity, variants coexistence, and committed golden parity).
- **WP1 cross-family reviews:**
  - *Codex (`gpt-6.2-sol`, high):* 8 findings → 6 fixed with regression tests (post-sort layout hash, tiny `y0`/`sigma=0` NaN and extreme `y0` Inf×0, pre-sort `f1` for `sympathetic_fmax_hz`, merged string-0-only sympathetic eligibility, `RealTimePool::run_bound_with` empty slice + unwind guard, Julia `Float64` IR length product); 2 accepted (#1 hammer-before-bridge by design, #8 f32 5e-8 floor).
  - *GLM-5.3 (`vibe`, live probes):* Built 312k-sample Rust-vs-Julia parity harness proving `3.20e-5` relative peak error across blocks 1/64/513 and 4 threads; fuzz caught negative-`d` stall in `coeff_from_d_f32` → fixed (`d.max(0.0)`) + unit test.
- **WP2 + SIMD optimization review (Codex `gpt-6.2-sol`, high):** 4 findings, all resolved:
  1. *High — inherited T-058/T-061 initialization:* `t092_uncoupled.jl` starts from `salamander-c5-physical/2026-12-10` (same provenance as T-061 and T-070 `board-conv`); all T-092 fit/phantom/knock stages enforce `assert_no_leakage` on T-061's split. Documented honestly.
  2. *Medium — `4f1`/`4f2` Julia Float32 literal bug:* `t092_uncoupled.jl:212` (inherited from `t061_refine.jl`) parsed `4f1`/`4f2` as `40.0f0`/`400.0f0`. Fixed to `4 * f1`/`4 * f2` and re-ran full fit + export + T-022 evaluation (0.3–2 s tail envelope improved from 6.45 to 6.11 dB).
  3. *Medium — `UncoupledTasks::finish` poisoned-mutex double-panic:* Fixed with `TryLockError::Poisoned` recovery + `clear_poison()` and regression test `uncoupled_tasks_finish_recovers_from_poisoned_batch_without_aborting`.
  4. *Low — `manifest.toml` `fit.commit`:* Exported the committed v10 model from the committed engine/script revision so `fit.commit` reproduces `t092_uncoupled.jl` directly.

## D6 outcome (2026-12-13)

| Variant | Outcome | Summary (see [[t070-variants\|T-070 variants]]) |
| --- | --- | --- |
| `uncoupled` (`salamander-c5-physical-uncoupled/2026-12-13`) | **Kept; finalist** (blinded listening & Pi 3 measurement pending) | Cuts 1-thread CPU by **65%** (`0.282 → 0.098` RTF, `0.068` without phantoms) and worst block by **57%** (`1.59 → 0.69 ms`, 51% of 1.333 ms budget at 1T). Best Salamander raw (`5.72 dB`), aligned (`5.95 dB`), 0.3–2 s envelope (`6.11 dB`) and held-out-key raw (`5.87 dB`); best MAESTRO band MAE (`4.66 dB`), onset (`+2.02 dB`), after-release (`+1.96 dB`) and restrike (`−0.32 dB`). Regressions: darker bass centroid bias (`−148 c`, A0–B1 `−428 c`) and soft pedal (`+0.96` vs `−0.61 dB`, expected loss of real una corda). Blinded listening pack (`fitted`, `attack-t063`, `uncoupled`) in `data/t022/t092-2026-12-13/`. |

**Done when:** the variant renders through the tools; its row is in [[t070-variants|T-070 variants]] with the Pi column filled (desktop complete; Pi 3 pending while unreachable); and its D6 outcome is recorded.
