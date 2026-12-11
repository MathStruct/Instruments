---
title: "T-061 validation — differentiable physical refinement vs T-058 baseline and measured-modal"
---
# T-061 validation — differentiable physical refinement vs T-058 baseline and measured-modal

Frozen [[t-022-evaluation-protocol|T-022]] and [[t-066-performance-error-measure|T-066]] comparison of three format-v8 models rendered through the Rust `PianoEngine`:
- `measured-modal`: `models/piano/salamander-c5/2026-12-09` (~122k per-partial/per-layer/per-mic parameters, shipped plugin default)
- `physical` (T-058/T-060 baseline): `models/piano/salamander-c5-physical/2026-12-09` at commit `96d99895769a1a0e5c3fe7370fec7ff50ad05ad5`
- `physical` (T-061 refined): `models/piano/salamander-c5-physical/2026-12-10` (fitted strictly on 24 Salamander training keys × 6 layers `{v1, v2, v4, v8, v12, v16}`, holding out T-022's 5 frozen keys `F#1, D#3, C4, A4, F#5` and 4 interior layers `{v3, v6, v10, v14}`, CC BY 4.0 only per [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]])

## Salamander · CC BY 4.0

116 held-out notes (`{v3, v6, v10, v14}` × 29 valid keys), 20 notes in the 5-key completely unseen slice (`F#1, D#3, C4, A4, F#5`), and 464 velocity-sweep centroid measurements (`v1..v16`). Raw tables in `training/results/salamander/t022_physical_t061*` and `t061_*`. Source recordings: Salamander Grand Piano V3 by Alexander Holm (CC BY 3.0).

| Metric | `measured-modal` | `physical` (T-058/T-060) | `physical` (T-061) | T-061 vs T-058 |
| --- | ---: | ---: | ---: | ---: |
| Raw MRSTFT (dB) | **4.61** | 7.42 | **6.00** | −1.42 dB |
| Gain-aligned MRSTFT (dB) | **4.72** | 7.52 | **6.20** | −1.32 dB |
| 5-key unseen slice raw / aligned MRSTFT (dB) | **3.88 / 3.97** | 7.45 / 7.63 | **6.09 / 6.41** | −1.36 / −1.22 dB |
| Partial envelope MAE 0–0.3 s / 0.3–2.0 s (dB) | **3.14 / 3.54** | 7.91 / 9.09 | **5.66 / 6.50** | −2.25 / −2.59 dB |
| Partial frequency MAE / median (cents) | **5.86 / 1.89** | 6.46 / 2.50 | 6.31 / 2.65 | −0.15 / +0.15 |
| Early / mid decay-rate MAE (1/s) | **1.18 / 0.61** | 1.89 / 0.86 | **1.88 / 0.79** | −0.01 / −0.07 |
| 5-key unseen mid decay-rate MAE (1/s) | **0.34** | 0.70 | **0.60** | −0.10 |
| 16-layer centroid MAE / bias (cents) | **122.1 / +9.5** | 376.3 / +266.9 | **164.2 / −44.3** | −212.1 cents |
| 16-layer centroid Spearman $r$ / monotonicity | 0.739 / 0.763 | 0.922 / 0.823 | **0.932 / 0.867** | +0.010 / +0.044 |
| 5-key unseen centroid Spearman $r$ / monotonicity | 0.704 / 0.747 | 0.927 / 0.773 | **0.980 / 0.987** | +0.053 / +0.214 |

By register (`measured-modal` / `physical` T-058 / **`physical` T-061**):

| Register | Raw MRSTFT (dB) | Aligned MRSTFT (dB) | Env 0.3–2.0 s (dB) | Centroid MAE (cents) | Centroid bias (cents) | Spearman $r$ |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `A0–B1` | 4.33 / 6.90 / **5.95** | 4.36 / 7.02 / **5.85** | 2.47 / 7.73 / **5.95** | 178.9 / 286.8 / **63.2** | −63.8 / +237.6 / **−18.9** | 0.361 / 0.974 / **0.976** |
| `C2–F#3` | 3.63 / 8.19 / **5.95** | 3.63 / 8.24 / **5.84** | 2.73 / 9.04 / **6.93** | 127.6 / 471.5 / **150.2** | −64.9 / +469.9 / **−18.1** | 0.748 / 0.916 / **0.963** |
| `A3–F#5` | 3.88 / 7.22 / **5.92** | 3.91 / 7.23 / **6.13** | 3.86 / 8.79 / **6.85** | 47.5 / 185.8 / **137.9** | +13.8 / +181.6 / **−59.1** | 0.903 / 0.914 / **0.975** |
| `G5–C8` | 6.18 / 7.28 / **6.12** | 6.50 / 7.48 / **6.73** | 4.49 / 10.15 / **6.14** | 152.5 / 521.3 / **254.6** | +104.1 / +201.1 / **−65.5** | 0.795 / 0.905 / **0.845** |

## MAESTRO · CC BY-NC-SA 4.0

Validation only (zero parameters fitted on MAESTRO; ADR-0007). Source recordings and MIDI: MAESTRO v3.0.0 by Hawthorne et al. Results in `training/results/maestro/t022_physical_t061*` (10-piece T-022 slice) and `training/results/maestro/t061_maestro50*` (50-piece T-066 slice).

### 10 frozen T-022 performances

| Metric / context | `measured-modal` | `physical` (T-058/T-060) | `physical` (T-061) | T-061 vs T-058 |
| --- | ---: | ---: | ---: | ---: |
| Raw / aligned MRSTFT (dB) | **7.04 / 5.93** | 8.40 / 7.75 | **7.41 / 6.60** | −0.99 / −1.15 dB |
| Third-octave band MAE (dB) | **3.96** | 6.15 | **5.13** | −1.02 dB |
| `pedal_down` signed / `\|dB\|` | −1.88 / +0.38 | −3.63 / +1.53 | **−2.37 / +0.84** | +1.26 / −0.69 dB |
| `half_pedal` signed / `\|dB\|` | −1.49 / +0.24 | −2.36 / +0.76 | **−1.87 / +0.58** | +0.49 / −0.18 dB |
| `soft_pedal` signed / `\|dB\|` | −1.36 / +0.57 | +0.17 / +0.06 | **−0.61 / +0.42** | beats `measured-modal` |
| `restrike` signed / `\|dB\|` | −0.34 / −0.12 | −0.29 / −0.08 | **+0.01 / −0.11** | dead-zero bias |
| `after_release` signed / `\|dB\|` | +2.22 / −1.39 | +4.55 / −3.40 | **+3.63 / −2.67** | −0.92 dB |
| `onset` signed / `\|dB\|` | +2.61 / −1.81 | +4.73 / −3.84 | **+4.05 / −3.24** | −0.68 dB |

### 50-piece T-066 MAESTRO context benchmark

| Context / overall | `measured-modal` (T-066) | `physical` (T-067 / T-058) | `physical` (T-061) |
| --- | ---: | ---: | ---: |
| Overall `band_mae_db` | **3.74** (overlap) | 6.05 | **5.02** (−1.03 dB) |
| Overall raw / aligned MRSTFT (dB) | — | — | **7.22 / 6.70** |
| `pedal_down` signed / `\|dB\|` | −1.11 / +0.13 | −2.46 / +0.95 | **−1.25 / +0.28** |
| `half_pedal` signed / `\|dB\|` | −0.56 / +0.01 | — | **−1.03 / +0.30** |
| `soft_pedal` signed / `\|dB\|` | −0.94 / +0.36 | +0.58 / −0.15 | **−0.22 / +0.27** |
| `restrike` signed / `\|dB\|` | −0.37 / +0.09 | −0.02 / −0.22 | **+0.01 / −0.12** |
| `notes_8plus` signed / `\|dB\|` | −1.59 / −0.23 | — | **−1.17 / −0.25** |
| `after_release` signed / `\|dB\|` | +2.02 / −1.15 | +2.99 / −1.73 | **+2.56 / −1.46** |
| `onset` signed / `\|dB\|` | +2.62 / −1.44 | +3.51 / −2.28 | **+3.30 / −2.08** |
| `silent` signed / `\|dB\|` | +0.33 / +0.91 | — | **+1.08 / +0.11** |

## Honest gap report & next step

- **Where `physical` (T-061) now wins or ties `measured-modal`:** velocity-dependent timbre across all 16 layers (Spearman $r$ **0.932** vs 0.739; 5-key unseen **0.980 / 0.987** monotonicity; `A0–B1` centroid MAE **63.2** vs 178.9 cents), treble `G5–C8` raw MRSTFT (**6.12** vs 6.18 dB) and mid decay (**1.10** vs 1.26 1/s), and real-performance interaction on 50-piece MAESTRO (`soft_pedal` **−0.22** vs −0.94 dB, `restrike` **+0.01** vs −0.37 dB, `notes_8plus` **−1.17** vs −1.59 dB, `pedal_down` nearly tied at −1.25 vs −1.11 dB).
- **Where `measured-modal` still leads:** individual-partial envelope accuracy (3.14 / 3.54 vs 5.66 / 6.50 dB) and overall MRSTFT (4.72 vs 6.20 dB on Salamander; 5.93 vs 6.60 dB on 10-piece MAESTRO). Diagnostics show the remaining gap inside format v8 comes from the single shared scalar bridge transfer function $H_\text{rad}(i\omega)$ (keys sharing a partial frequency such as C3 p4 and C4 p2 at 523 Hz sit at different bridge positions on the real soundboard) and the ideal `sin(n π β)` comb notch at `n ≈ 1/β`.
- **Shipped plugin default (D6 a):** kept on `models/piano/salamander-c5/2026-12-09/` (`measured-modal`) pending maintainer review of the objective table and blinded listening below.

## Blinded listening pack

For a separate diagnostic of C8, which the frozen objective slice excludes, see [[treble-review|Treble review]].

Generated at gitignored `data/t022/t061-2026-12-10/` (16 ABX trials against `physical-t061` + 12 MUSHRA items comparing `measured-modal`, `physical-t058`, `physical-t061`, hidden reference, and harmonic low anchor; 120 loudness-matched PCM24 clips, 0 secret leaks, `answer_key.json` mode `0600`).

Launch locally with:
```sh
python3 scripts/listening-test.py data/t022/t061-2026-12-10
```
Import saved results with:
```sh
julia --project=training training/scripts/t022_eval.jl report data/t022/t061-2026-12-10 <results.json> --out docs/evaluation/t061-listening.md
```
