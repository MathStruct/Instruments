---
title: "T-070 variants — scorecard of the physical piano's ablations"
---
# T-070 variants — scorecard of the physical piano's ablations

The [[t-070-model-variants-and-selector|T-070]] D5 scorecard. Eight model/variant rows ran through the Rust engine (`instruments-demos` and `pi_passage` built from T-070 WP2 and [[t-092-uncoupled-strings|T-092]]):

- `fitted`, `board-ff`, `no-attack`, `attack-t063` and `no-phantom` use `salamander-c5-physical/2026-12-10`.
- `board-conv` uses `salamander-c5-physical-conv/2026-12-13` with the `fitted` variant. That model is the convolution soundboard, with its attack refitted for it.
- `uncoupled` ([[t-092-uncoupled-strings|T-092]]) uses `salamander-c5-physical-uncoupled/2026-12-13` (format v10, `strings = "uncoupled"`, `n_strings = 1`, `Q = 2` fitted fast/slow decays, passive sympathetic bridge, feed-forward board, refitted bass phantoms and knock on T-061's split).

Lower is better for every dB column. Bias is the spectral-centroid bias, in cents. All runs were taken on 2026-12-13 with the frozen [[t-022-evaluation-protocol|T-022]] protocol: the 116 held-out Salamander notes and the ten frozen MAESTRO performances. The raw TOMLs are not committed; the numbers below are copied from them and rounded.

## Salamander notes · CC BY 4.0

| variant | raw | aligned | env 0–0.3 s | env 0.3–2 s | bias | held-out keys raw | held-out keys bias |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| fitted | 6.00 | 6.20 | 5.66 | 6.50 | **−44** | 6.09 | +30 |
| board-ff | 6.56 | 6.75 | **5.60** | 7.45 | −58 | 6.81 | −28 |
| no-attack | 6.16 | 6.14 | 5.80 | 6.58 | +79 | 6.16 | +12 |
| attack-t063 | 5.80 | 6.06 | 5.75 | 6.58 | −73 | 6.06 | **+5** |
| no-phantom | 5.99 | 6.20 | 5.65 | 6.51 | −52 | 6.09 | +28 |
| board-conv | 6.51 | 6.68 | 5.75 | 7.56 | −56 | 6.75 | −48 |
| uncoupled | **5.72** | **5.95** | 5.65 | **6.11** | −148 | **5.87** | −155 |

Raw MRSTFT per register:

| register | fitted | board-ff | no-attack | attack-t063 | no-phantom | board-conv | uncoupled |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| A0–B1 | 5.95 | 6.13 | 5.81 | **5.74** | 5.98 | 6.13 | 5.91 |
| C2–F#3 | 5.95 | 6.77 | 5.49 | **5.48** | 5.91 | 6.60 | 5.54 |
| A3–F#5 | 5.92 | 6.87 | 5.56 | **5.45** | 5.92 | 6.77 | 5.51 |
| G5–C8 | 6.12 | 6.37 | 7.42 | 6.38 | 6.12 | 6.40 | **5.95** |

## MAESTRO, ten frozen performances · CC BY-NC-SA 4.0

| variant | raw | aligned | band MAE | band bias | gain |
| --- | ---: | ---: | ---: | ---: | ---: |
| fitted | 7.41 | 6.60 | 5.13 | −2.56 | −0.67 |
| board-ff | 7.22 | 7.00 | 4.80 | −2.23 | −1.23 |
| no-attack | 7.32 | 6.76 | 4.94 | −1.90 | −0.19 |
| attack-t063 | 7.34 | **6.59** | 5.10 | −2.61 | −0.32 |
| no-phantom | 7.39 | 6.60 | 5.10 | −2.52 | −0.68 |
| board-conv | **7.12** | 6.84 | 4.79 | −2.17 | −1.54 |
| uncoupled | 7.66 | **6.59** | **4.66** | −2.13 | −2.95 |

T-066 contexts, signed cost in dB. A positive value means the context is worse than the piece's average.

| context | fitted | board-ff | no-attack | attack-t063 | no-phantom | board-conv | uncoupled |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| onset | 4.05 | 2.63 | 2.99 | 3.84 | 4.09 | 2.62 | **2.02** |
| after release | 3.63 | 2.53 | 2.81 | 2.82 | 3.65 | 2.54 | **1.96** |
| silent | 2.83 | 2.04 | 2.41 | 2.74 | 2.83 | **2.03** | 2.22 |
| restrike | 0.01 | −0.25 | 0.10 | 0.13 | 0.02 | −0.25 | **−0.32** |
| pedal down | −2.37 | −2.27 | −1.92 | −2.17 | −2.37 | −2.25 | −2.83 |
| half pedal | −1.87 | −1.65 | −1.73 | −1.82 | −1.87 | −1.63 | −2.05 |
| soft pedal | −0.61 | −0.18 | −0.90 | −0.81 | −0.64 | −0.16 | 0.96 |

The feed-forward and convolution boards both reduce the onset, after-release and silent costs by about 1.4 dB, so the gap between those contexts and the rest of each piece narrows. Their notes are worse, though: the 0.3–2 s envelope is 1 dB above `fitted`. The modal board's reactive coupling with the strings is worth about 0.5 dB of raw note error. The convolution board measures about the same as feed-forward.

`uncoupled` recovers and surpasses `fitted` on single notes because its two polarisations fit fast and slow decays directly without bridge coupling: it achieves the lowest Salamander raw (5.72 dB), aligned (5.95 dB), 0.3–2 s envelope (6.11 dB) and held-out-key raw (5.87 dB) errors, as well as the lowest MAESTRO band MAE (4.66 dB), onset (+2.02 dB), after-release (+1.96 dB) and restrike (−0.32 dB) context costs. Its two clear regressions are a darker bass centroid bias (−148 cents overall, −428 cents in A0–B1) and the expected soft-pedal regression (+0.96 vs −0.61 dB) from dropping real una corda (`n_strings = 1`).

A `--maestro 50` run of `fitted` (58 min) gave aligned 6.70 and raw 7.22. It is not comparable with the ten-piece rows.

## CPU, desktop

`pi_passage`: the dense pedalled passage at 48 kHz, 64-sample blocks. RTF is the best of three runs; the worst block is from a warm run. Two measurements were taken per cell, and they agree to within 0.01 RTF.

| variant | RTF, 1 thread | worst block, 1 thread | RTF, 4 threads | worst block, 4 threads |
| --- | ---: | ---: | ---: | ---: |
| fitted | 0.282 | 1.59 ms | 0.164 | 1.13 ms |
| board-ff | 0.284 | 1.59 ms | 0.159 | 1.13 ms |
| no-attack | 0.278 | 1.48 ms | 0.157 | 1.00 ms |
| attack-t063 | 0.277 | 1.56 ms | 0.162 | 1.15 ms |
| no-phantom | 0.254 | 1.55 ms | 0.136 | 1.11 ms |
| board-conv | 0.286 | 1.60 ms | 0.168 | 1.16 ms |
| uncoupled | 0.098 | 0.69 ms | 0.087 | 0.69 ms |
| uncoupled + no-phantom | **0.068** | **0.60 ms** | **0.061** | **0.61 ms** |

The block budget at 48 kHz and 64 samples is 1.333 ms. In every coupled row the slowest block is block 0, where all 40 keys are struck at once, and it exceeds that budget at one thread; that was already true of `fitted` before T-070 ([[t-055-profiling-on-the-raspberry-pi-3|T-055]]'s concern). The soundboard choice hardly changes the cost, because the strings dominate it. Among coupled variants, only dropping the phantoms saves CPU: about 10% at one thread and 17% at four. `uncoupled` cuts the struck resonators from 10,020 to 3,500 and runs a block-outer SIMD kernel with one thread barrier per block, cutting 1-thread CPU by 65% (0.282 → 0.098 RTF) and bringing the worst block well under the 1.333 ms budget even on one thread (0.69 ms, 51% of budget; 0.60 ms and 0.068 RTF without phantoms).

## CPU, Raspberry Pi 3

**No variant met the 1.333 ms block deadline on one core.** Uncoupling reduced dense-passage render time by 83% against fitted. Dropping phantoms as well brought RTF to 2.978, still nearly three seconds of work per second of audio. The first block was slowest in all 16 warm runs.

| Variant | Passage RTF | Warm peak (ms) | Contact (ms) | After (ms) | Ratio | Contact block p99.9 (ms) | Max (ms) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| fitted | 20.843 | 66.828 | 32.700 | 24.242 | 1.35 | 11.873 | 13.522 |
| board-ff | 20.367 | 66.701 | 32.358 | 23.789 | 1.36 | 11.595 | 12.835 |
| no-attack | 20.790 | 62.044 | 25.974 | 17.618 | 1.47 | 9.888 | 10.952 |
| attack-t063 | 20.854 | 73.002 | 32.606 | 24.190 | 1.35 | 11.623 | 12.975 |
| no-phantom | 19.758 | 63.879 | 32.245 | 23.807 | 1.35 | 11.801 | 12.828 |
| board-conv | 20.604 | 68.356 | 32.165 | 24.196 | 1.33 | 11.558 | 13.220 |
| uncoupled | 3.627 | 20.850 | 16.818 | 11.608 | 1.45 | 5.617 | 5.819 |
| uncoupled + no-phantom | 2.978 | 18.541 | 15.634 | 11.317 | 1.38 | 5.521 | 5.634 |

The passage uses the desktop workload above. RTF is the best of three 10 s renders. Warm peak is the larger maximum of runs 2 and 3. The last five columns use a separate 10-note chord. Contact and After are median times over 1,000 strikes for 256 frames (5.333 ms of audio) at onset and 48 ms from onset. Ratio divides those medians. The last two columns cover the 4,000 individual 64-frame contact blocks. Timers surround render calls only. A peak can include preemption.

Even the fastest row took 11.317 ms for the post-contact window. [[t-091-precomputed-hammer-pulses|T-091]] can test attack savings, but the Pi also needs lower sustained cost. The contact ratio includes other onset work and cannot predict the savings from replacing the hammer.

Measured 2026-12-14 on Pi 3 Model B Rev 1.2, RT kernel 6.18.65+rpt-rpi-v8-rt, governor `performance`, normal scheduling on isolated core 3. The Pi rebooted during an earlier FIFO attempt for unknown reasons. All eight reported commands ran sequentially after reboot. All 199 samples were within 2 kHz of 1.2 GHz, 51.5–63.4 °C, unthrottled.

Reproduce from `3221de1` with `cargo-zigbuild build --release --target aarch64-unknown-linux-gnu.2.36 -p instruments-piano --example pi_passage` in the Nix shell. On the Pi wrap each command in `bash scripts/pi-clock-log.sh LOGFILE COMMAND ...`. See `spikes/modal-bench/results/2026-12-14-pi3-variants-clock.log` for commands and samples and the adjacent `2026-12-14-pi3-variants-output.md` for timings.

## Latency

Every variant has zero added latency. The convolution board uses T-017's zero-latency partitioned convolver.

## Listening

The T-070 finalists' blinded pack is in `data/t022/t070-2026-12-13/` and contains `fitted`, `attack-t063`, `board-conv` and `no-phantom`. The T-092 blinded pack is in `data/t022/t092-2026-12-13/` and compares `fitted`, `attack-t063` and `uncoupled` (16 ABX + 12 MUSHRA). The answers are the maintainer's.
