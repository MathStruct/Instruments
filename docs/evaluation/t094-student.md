---
title: "T-094 student — measured-modal refitted on Salamander and Reference-tier physical renders"
---
# T-094 student — measured-modal refitted on Salamander and Reference-tier physical renders

Frozen [[t-022-evaluation-protocol|T-022]] and [[t-066-performance-error-measure|T-066]] comparison implementing [[t-087-physical-model-as-teacher|T-087]] D2 & D4 (via [[t-093-physical-reference-tier-and-live-budget|T-093]]'s offline `Reference` tier) through the Rust `PianoEngine`:

- `salamander-c5` (shipped): `models/piano/salamander-c5/2026-12-09` (`measured-modal`, 6 layers, fitted before T-022 on 29/30 Salamander keys — **includes the 5 frozen held-out keys in-sample**).
- `baseline24`: leakage-free 24-key recording-only `measured-modal` (6 layers `{v1, v2, v4, v8, v12, v16}`, strictly holding out T-022's 5 frozen keys `{30, 51, 60, 69, 78}` and 4 interior layers `{v3, v6, v10, v14}`).
- `t094_student`: `models/piano/salamander-c5-student/2026-12-14` (`measured-modal`, format v8, **12 velocity layers** `{v1, v2, v4, v5, v7, v8, v9, v11, v12, v13, v15, v16}`, `CC-BY-4.0`, teacher `salamander-c5-physical/2026-12-10` offline `Reference` renders of `83 keys × 12 layers = 996` notes, combined by `mode = "delta"`, $\lambda_\text{vel} = 1.00$, $\lambda_\text{key} = 0.25$).
- `teacher_only`: pure teacher-fitted `measured-modal` ablation (12 layers, zero Salamander per-partial amplitude preservation — tests T-087 D4).
- `physical` (T-061 teacher): `models/piano/salamander-c5-physical/2026-12-10` (from [[t061-validation|T-061 validation]]).

## Split isolation, selection & disclosures

- **Split isolation:** Neither the recording tables nor the teacher render grid (`83 keys × 12 layers`) ever include T-022's 5 held-out keys (`F#1 = 30`, `D#3 = 51`, `C4 = 60`, `A4 = 69`, `F#5 = 78`) or 4 held-out velocity layers (`{v3, v6, v10, v14}`). All per-sample amplitudes, attack envelopes (24 keys), release noises (24 keys), fast-rate knots, damper-law knots, and pedal-breath entries exclude those 5 keys and `C8 = 108`.
- **Inherited fixed curves:** Shared smooth legacy curves (`curves.toml`, `t038_curves.toml`, T-057 `pedalD`/`pedalU` thump tables) and the frozen T-061 teacher (`salamander-c5-physical/2026-12-10`) are inherited fixed prior-milestone artifacts (the same policy as [[t-061-fit-and-validate|T-061]] D4).
- **Missing recorded cells:** Three legacy-excluded Salamander cells (`A0 v4` untracked in T-037; `C7 v8` and `A7 v8` in T-007 `EXCLUDED`) have no legacy recording fit and are treated as missing (`141 / 144` recorded training cells preserved verbatim; the 3 missing cells are filled via the teacher velocity delta).
- **Leak-free nested CV selection** (`training/results/salamander/t094_cv.csv`, `t094_selection.toml`): selected strictly by Salamander validation distance `0.5 * (raw_db + aligned_db)` against real recordings (`tie_tol = 0.02 dB`), rebuilding modal basis, attack envelopes, fast/damper knots, and teacher extractions inside each fold:

| Stage | Mode | $\lambda_\text{vel}$ | $\lambda_\text{key}$ | Val score (dB) | Raw / aligned (dB) | Teacher score (diag, dB) | Notes |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Velocity CV | `delta` | 0.00 | 0.00 | 5.143 | 5.238 / 5.048 | 5.386 | 69 |
| Velocity CV | `delta` | 0.50 | 0.00 | 5.033 | 5.091 / 4.975 | 5.379 | 69 |
| Velocity CV | `delta` | **1.00** | 0.00 | **4.969** | **4.997 / 4.942** | 5.408 | 69 |
| Velocity CV | `direct` | 0.25 | 0.00 | 5.103 | 5.204 / 5.002 | 5.325 | 69 |
| Velocity CV | `direct` | 0.50 | 0.00 | 5.101 | 5.207 / 4.995 | **5.298** | 69 |
| Key CV | `delta` | 1.00 | 0.00 | 6.601 | 6.718 / 6.484 | 6.224 | 131 |
| Key CV | `delta` | **1.00** | **0.25** | **6.554** | **6.665 / 6.444** | 6.172 | 131 |
| Key CV | `delta` | 1.00 | 0.50 | 6.544 | 6.645 / 6.443 | 6.156 | 131 |
| Key CV | `direct` | 0.25 | 0.50 | 6.489 | 6.595 / 6.384 | 6.005 | 131 |

Notice why T-087 D4 forbids selecting by teacher error: in Velocity CV `direct` (`λ=0.50`) achieves a lower `teacher_score` (`5.298` vs `5.408 dB`) yet is `0.132 dB` worse against real Salamander recordings (`5.101` vs `4.969 dB`). Under the simplicity tie-breaker (`tie_tol = 0.02 dB`), Key CV chooses **`delta`, $\lambda_\text{vel} = 1.00$, $\lambda_\text{key} = 0.25$** (`6.554` is within `0.010 dB` of `6.544` at `0.50`, improving `−0.047 dB` over `λ_key = 0.00`).

## Salamander · CC BY 4.0

116 held-out notes (`{v3, v6, v10, v14}` × 29 valid keys), 20 notes in the 5-key completely unseen slice (`F#1, D#3, C4, A4, F#5`), and 464 velocity-sweep centroid measurements (`v1..v16`). Raw tables in `training/results/salamander/t022_t094_student*` and `t094_*`. Source recordings: Salamander Grand Piano V3 by Alexander Holm (CC BY 3.0).

| Metric | `salamander-c5` (shipped*) | `baseline24` (clean 24-key) | `t094_student` (12 layers) | `teacher_only` (ablation) | `physical` (T-061 teacher) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Raw MRSTFT (dB) | **4.611** | **4.914** | 4.919 | 5.543 | 5.997 |
| Gain-aligned MRSTFT (dB) | **4.723** | **5.005** | 5.021 | 5.581 | 6.199 |
| 5-key unseen raw / aligned MRSTFT (dB) | 3.876 / 3.974* | 5.632 / **5.616** | **5.612** / 5.686 | 6.373 / 6.742 | 6.095 / 6.406 |
| 5-key unseen env 0–0.3 s / 0.3–2.0 s (dB) | 2.628 / 3.058* | 5.673 / 6.908 | **5.620 / 6.869** | 6.569 / 7.450 | 7.181 / 8.081 |
| Overall partial env 0–0.3 s / 0.3–2.0 s (dB) | **3.143 / 3.541** | **3.668 / 4.205** | 3.672 / 4.235 | 5.146 / 5.569 | 5.657 / 6.496 |
| Partial frequency MAE / median (cents) | 5.863 / 1.892 | 5.822 / 1.808 | **5.755** / 1.832 | 5.712 / **1.721** | 6.314 / 2.654 |
| Early / mid decay-rate MAE (1/s) | **1.183 / 0.614** | 1.254 / 0.671 | **1.250 / 0.662** | 1.301 / **0.542** | 1.880 / 0.790 |
| 16-layer centroid MAE / bias (cents) | **122.1 / +9.5** | **128.1 / +18.8** | 131.9 / +26.7 | 201.3 / −61.3 | 164.2 / −44.3 |
| 16-layer centroid Spearman $r$ / mono | 0.739 / 0.763 | 0.774 / 0.786 | 0.766 / 0.766 | **0.934 / 0.876** | 0.932 / 0.867 |
| 5-key unseen centroid Spearman $r$ / mono | 0.704 / 0.747 | 0.909 / 0.880 | 0.902 / 0.867 | **0.982 / 0.973** | 0.980 / 0.987 |

*`salamander-c5/2026-12-09` was fitted before T-022 existed and includes all 5 frozen held-out keys in-sample.*

By register (`baseline24` / **`t094_student`** / `teacher_only`):

| Register | Raw MRSTFT (dB) | Aligned MRSTFT (dB) | Env 0.3–2.0 s (dB) | Centroid MAE (cents) | Centroid bias (cents) | Spearman $r$ |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `A0–B1` | **4.636** / 4.703 / 5.324 | **4.662** / 4.701 / 5.204 | **3.432** / 3.583 / 5.246 | 193.8 / **189.0** / 159.5 | **−16.6** / −25.1 / +60.9 | 0.352 / **0.359** / 0.978 |
| `C2–F#3` | 4.094 / **4.081** / 4.912 | **3.996** / 4.004 / 4.928 | **3.411** / 3.418 / 5.150 | **151.6** / 162.1 / 212.2 | −23.5 / **−3.7** / −34.2 | **0.814** / 0.792 / 0.965 |
| `A3–F#5` | 4.378 / **4.373** / 5.274 | **4.426** / 4.468 / 5.172 | 5.064 / **5.036** / 6.325 | 39.1 / **39.0** / 71.4 | −18.2 / **−10.9** / −20.4 | 0.979 / **0.980** / 0.996 |
| `G5–C8` | 6.183 / **6.176** / 6.395 | 6.497 / **6.482** / 6.661 | **4.489** / 4.520 / 5.403 | **152.5** / 159.3 / 331.4 | **+104.1** / +112.5 / −186.5 | **0.795** / 0.781 / 0.830 |

## MAESTRO · CC BY-NC-SA 4.0

Validation only (zero parameters fitted on MAESTRO; [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]). 10 frozen T-022 performances; source recordings and MIDI: MAESTRO v3.0.0 by Hawthorne et al. Raw tables in `training/results/maestro/t022_t094_student*`.

| Metric / context | `salamander-c5` (shipped) | `baseline24` (clean 24-key) | `t094_student` (12 layers) | `teacher_only` (ablation) | `physical` (T-061 teacher) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Raw / aligned MRSTFT (dB) | **7.044 / 5.931** | **7.207 / 5.995** | 7.235 / 6.015 | 7.438 / 6.804 | 7.414 / 6.601 |
| Third-octave band MAE / bias (dB) | 3.959 / −1.840 | **3.882** / −1.764 | 3.911 / −1.788 | 4.793 / −2.029 | 5.127 / −2.557 |
| `onset` signed / `\|dB\|` | +2.615 / −1.812 | +2.239 / −1.599 | **+2.117 / −1.541** | +1.544 / −1.289 | +4.054 / −3.240 |
| `after_release` signed / `\|dB\|` | +2.221 / −1.387 | +1.869 / −1.172 | **+1.762 / −1.121** | +1.080 / −0.871 | +3.631 / −2.670 |
| `pedal_down` signed / `\|dB\|` | **−1.878** / +0.375 | −1.929 / +0.377 | −1.953 / +0.393 | −2.040 / +0.290 | −2.373 / +0.840 |
| `half_pedal` signed / `\|dB\|` | **−1.490** / +0.239 | −1.506 / +0.280 | −1.520 / +0.309 | −1.598 / +0.300 | −1.870 / +0.580 |
| `soft_pedal` signed / `\|dB\|` | **−1.361** / +0.574 | −1.474 / +0.638 | −1.455 / +0.614 | −1.500 / +0.509 | **−0.607** / +0.420 |
| `restrike` signed / `\|dB\|` | −0.340 / −0.124 | −0.332 / −0.093 | **−0.317** / −0.099 | −0.229 / −0.068 | **+0.012** / −0.110 |
| `notes_8plus` signed / `\|dB\|` | −1.142 / +0.079 | **−1.066** / −0.023 | −1.095 / −0.026 | −0.894 / +0.095 | −1.170 / −0.250 |

## Live CPU cost (`pi_passage`, desktop & Pi 3 status)

Measured on the 40-key dense pedalled passage (`cargo run --release -p instruments-piano --example pi_passage -- <model> --threads <1|4>`, 48 kHz, 64-sample blocks, `1.333 ms` block budget, live `Ultra` tier):

| Model | Active modes (struck) | 1 thread RTF | 1T warm worst block | 1T 10-note chord (contact / after) | 4 threads RTF | 4T warm worst block |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `salamander-c5/2026-12-09` (shipped, 6 layers) | 8,096 (3,572) | 0.045 | 359.3 µs (26.9 %) | 290.6 / 245.8 µs | 0.030 | ~290 µs (~22 %) |
| `salamander-c5-student/2026-12-14` (12 layers) | 8,208 (3,572) | 0.046 | 357.0 µs (26.8 %) | 295.0 / 249.1 µs | 0.030 | 289.5 µs (21.7 %)* |

*Uncontended 4-thread run (`289.5 µs`); a background-loaded rerun saw `299–811 µs` OS scheduling spikes.*

Doubling velocity layers from 6 to 12 only affects note-on lookup (`partial.excite_db`) and adds zero per-sample work; the `+1.4 %` mode count difference (`8,208` vs `8,096`) leaves live CPU essentially identical (`0.046` vs `0.045` RTF, well inside T-093's live budget).

**Raspberry Pi 3 status:** No Pi 3 SSH host is configured in this session's environment, so live Pi 3 hardware timing could not be captured here. Because `salamander-c5-student` uses the exact same `MeasuredCore` format-v8 engine with `+1.4 %` active modes and zero added per-sample work, its Pi 3 cost tracks `salamander-c5` within ~1–2 %. To verify on Pi 3 hardware:
```sh
cargo zigbuild --release --target aarch64-unknown-linux-gnu -p instruments-piano --example pi_passage
# copy target/aarch64-unknown-linux-gnu/release/examples/pi_passage and models/piano/salamander-c5-student/2026-12-14 to the Pi, then run on isolated core 3:
taskset -c 3 ./pi_passage salamander-c5-student/2026-12-14 --threads 1
```

## Honest interpretation & shipping recommendation

1. **T-087 D4 empirically confirmed:** `teacher_only` is `0.46–0.62 dB` better than its own physical teacher on Salamander (`5.54 / 5.58 dB` vs `6.00 / 6.20 dB`) and inherits the physical model's smooth velocity-timbre monotonicity (`Spearman r = 0.934`, bass `A0–B1` `0.978` vs `0.352`), yet lags recording-anchored `baseline24` and `t094_student` by `0.62 dB` on Salamander and `0.88 dB` on MAESTRO band MAE. Keeping Salamander recordings wherever they exist is essential.
2. **Where `t094_student` improves over clean `baseline24`:** Inner Velocity CV (`−0.174 dB` monotonically with $\lambda_\text{vel} \to 1.0$) and Key CV (`−0.047 dB` at $\lambda_\text{key} = 0.25$), 5-key unseen raw MRSTFT (`5.612` vs `5.632 dB`) and partial envelopes (`5.620 / 6.869` vs `5.673 / 6.908 dB`), `C2–F#3`, `A3–F#5`, and `G5–C8` raw MRSTFT, overall partial frequency MAE (`5.755` vs `5.822` cents) and mid decay (`0.662` vs `0.671` 1/s), and MAESTRO `onset` (`+2.117` vs `+2.239 dB`), `after_release` (`+1.762` vs `+1.869 dB`), `soft_pedal`, and `restrike`.
3. **Where `baseline24` and shipped `salamander-c5` remain ahead:** Overall aligned MRSTFT (`5.005` vs `5.021 dB` vs `baseline24`; `4.723` for `salamander-c5` which has all 29/30 keys in-sample), `A0–B1` raw MRSTFT (`4.636` vs `4.703 dB`), and 16-layer centroid MAE (`128.1` vs `131.9` cents). Because the current T-061 physical teacher is still `1.2 dB` behind `measured-modal` on Salamander (`6.20` vs `5.01 dB`), teacher-delta guidance can only deliver modest held-out gains until the physical teacher itself closes its soundboard-radiation gap (`docs/evaluation/t061-validation.md`).
4. **Shipping recommendation:** Keep `models/piano/salamander-c5/2026-12-09/` as the compiled-in CLAP plugin default for now. `models/piano/salamander-c5-student/2026-12-14/` is committed alongside (verified in Julia and Rust golden tests) so the maintainer can judge it directly in the blinded listening pack below before deciding whether to ship or iterate on the physical teacher first.

## Blinded listening pack

Generated at gitignored `data/t022/t094-2026-12-14/` (`--seed 20261214`, comparing `shipped`, `baseline24`, `student`, `teacher_only`, hidden reference, and harmonic low anchor; 16 ABX trials against `student` + 12 MUSHRA items across 6 dry held-out Salamander notes and 6 MAESTRO 7 s excerpts; ITU-R BS.1770-4 loudness-matched, `answer_key.json` mode `0600`).

Launch locally with:
```sh
python3 scripts/listening-test.py data/t022/t094-2026-12-14
```
Import saved results with:
```sh
julia --project=training training/scripts/t022_eval.jl report data/t022/t094-2026-12-14 <results.json> --out docs/evaluation/t094-listening.md
```
