---
title: "T-070 variants — scorecard of the physical piano's ablations"
---
# T-070 variants — scorecard of the physical piano's ablations

The [[t-070-model-variants-and-selector|T-070]] D5 scorecard. Six rows ran through the Rust engine (`instruments-demos` and `pi_passage` built from T-070 WP2):

- `fitted`, `board-ff`, `no-attack`, `attack-t063` and `no-phantom` use `salamander-c5-physical/2026-12-10`.
- `board-conv` uses `salamander-c5-physical-conv/2026-12-13` with the `fitted` variant. That model is the convolution soundboard, with its attack refitted for it.

Lower is better for every dB column. Bias is the spectral-centroid bias, in cents. All runs were taken on 2026-12-13 with the frozen [[t-022-evaluation-protocol|T-022]] protocol: the 116 held-out Salamander notes and the ten frozen MAESTRO performances. The raw TOMLs are not committed; the numbers below are copied from them and rounded.

## Salamander notes · CC BY 4.0

| variant | raw | aligned | env 0–0.3 s | env 0.3–2 s | bias | held-out keys raw | held-out keys bias |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| fitted | 6.00 | 6.20 | 5.66 | **6.50** | **−44** | 6.09 | +30 |
| board-ff | 6.56 | 6.75 | **5.60** | 7.45 | −58 | 6.81 | −28 |
| no-attack | 6.16 | 6.14 | 5.80 | 6.58 | +79 | 6.16 | +12 |
| attack-t063 | **5.80** | **6.06** | 5.75 | 6.58 | −73 | **6.06** | **+5** |
| no-phantom | 5.99 | 6.20 | 5.65 | 6.51 | −52 | 6.09 | +28 |
| board-conv | 6.51 | 6.68 | 5.75 | 7.56 | −56 | 6.75 | −48 |

Raw MRSTFT per register:

| register | fitted | board-ff | no-attack | attack-t063 | no-phantom | board-conv |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| A0–B1 | 5.95 | 6.13 | 5.81 | **5.74** | 5.98 | 6.13 |
| C2–F#3 | 5.95 | 6.77 | 5.49 | **5.48** | 5.91 | 6.60 |
| A3–F#5 | 5.92 | 6.87 | 5.56 | **5.45** | 5.92 | 6.77 |
| G5–C8 | **6.12** | 6.37 | 7.42 | 6.38 | **6.12** | 6.40 |

## MAESTRO, ten frozen performances · CC BY-NC-SA 4.0

| variant | raw | aligned | band MAE | band bias | gain |
| --- | ---: | ---: | ---: | ---: | ---: |
| fitted | 7.41 | 6.60 | 5.13 | −2.56 | −0.67 |
| board-ff | 7.22 | 7.00 | 4.80 | −2.23 | −1.23 |
| no-attack | 7.32 | 6.76 | 4.94 | −1.90 | −0.19 |
| attack-t063 | 7.34 | **6.59** | 5.10 | −2.61 | −0.32 |
| no-phantom | 7.39 | 6.60 | 5.10 | −2.52 | −0.68 |
| board-conv | **7.12** | 6.84 | **4.79** | −2.17 | −1.54 |

T-066 contexts, signed cost in dB. A positive value means the context is worse than the piece's average.

| context | fitted | board-ff | no-attack | attack-t063 | no-phantom | board-conv |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| onset | 4.05 | 2.63 | 2.99 | 3.84 | 4.09 | **2.62** |
| after release | 3.63 | **2.53** | 2.81 | 2.82 | 3.65 | 2.54 |
| silent | 2.83 | 2.04 | 2.41 | 2.74 | 2.83 | **2.03** |
| restrike | 0.01 | −0.25 | 0.10 | 0.13 | 0.02 | −0.25 |
| pedal down | −2.37 | −2.27 | −1.92 | −2.17 | −2.37 | −2.25 |
| half pedal | −1.87 | −1.65 | −1.73 | −1.82 | −1.87 | −1.63 |
| soft pedal | −0.61 | −0.18 | −0.90 | −0.81 | −0.64 | −0.16 |

The feed-forward and convolution boards both reduce the onset, after-release and silent costs by about 1.4 dB, so the gap between those contexts and the rest of each piece narrows. Their notes are worse, though: the 0.3–2 s envelope is 1 dB above `fitted`. The modal board's reactive coupling with the strings is worth about 0.5 dB of raw note error. The convolution board measures about the same as feed-forward.

A `--maestro 50` run of `fitted` (58 min) gave aligned 6.70 and raw 7.22. It is not comparable with the ten-piece rows.

## CPU, desktop

`pi_passage`: the dense pedalled passage at 48 kHz, 64-sample blocks. RTF is the best of three runs; the worst block is from a warm run. Two measurements were taken per cell, and they agree to within 0.01 RTF.

| variant | RTF, 1 thread | worst block, 1 thread | RTF, 4 threads | worst block, 4 threads |
| --- | ---: | ---: | ---: | ---: |
| fitted | 0.282 | 1.59 ms | 0.164 | 1.13 ms |
| board-ff | 0.284 | 1.59 ms | 0.159 | 1.13 ms |
| no-attack | 0.278 | 1.48 ms | 0.157 | 1.00 ms |
| attack-t063 | 0.277 | 1.56 ms | 0.162 | 1.15 ms |
| no-phantom | **0.254** | 1.55 ms | **0.136** | 1.11 ms |
| board-conv | 0.286 | 1.60 ms | 0.168 | 1.16 ms |

The block budget at 48 kHz and 64 samples is 1.333 ms. In every row the slowest block is block 0, where all 40 keys are struck at once, and it exceeds that budget at one thread; that was already true of `fitted` before T-070 ([[t-055-profiling-on-the-raspberry-pi-3|T-055]]'s concern). The soundboard choice hardly changes the cost, because the strings dominate it. Only dropping the phantoms saves CPU: about 10% at one thread and 17% at four.

**Pi 3:** pending. The Pi was unreachable on 2026-12-13 (T-078 part C).

## Latency

Every variant has zero added latency. The convolution board uses T-017's zero-latency partitioned convolver.

## Listening

The finalists' blinded pack is in `data/t022/t070-2026-12-13/` and contains `fitted`, `attack-t063`, `board-conv` and `no-phantom`. The answers are the maintainer's.
