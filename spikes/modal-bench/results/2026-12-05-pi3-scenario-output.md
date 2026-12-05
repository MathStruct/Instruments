CPU: Raspberry Pi 3 Model B Rev 1.2 · runtime dispatch: NEON · 4 threads available
Build: target aarch64 (baseline target features)

### Bank throughput: ns per resonator-sample (one block of 64), one core

| kernel · instruction set | N=1000 | N=4000 | N=10000 | N=40000 | resonators in real time at 48 kHz (N=10k) |
| --- | --- | --- | --- | --- | --- |
| plain L=8 · baseline | 2.426 | 2.405 | 2.415 | 2.533 | 8628 |
| plain L=16 · baseline | 2.294 | 2.248 | 2.253 | 2.370 | 9249 |
| plain L=32 · baseline | 4.611 | 4.486 | 4.499 | 4.749 | 4631 |
| plain+dispatch L=16 · NEON | 2.289 | 2.246 | 2.244 | 2.363 | 9284 |
| plain+dispatch L=32 · NEON | 4.844 | 4.718 | 4.758 | 4.967 | 4379 |
| wide f32x8 K=1 · baseline | 2.956 | 2.936 | 2.947 | 3.059 | 7070 |
| wide f32x8 K=2 · baseline | 2.317 | 2.304 | 2.311 | 2.437 | 9016 |
| wide f32x8 K=4 · baseline | 3.723 | 3.712 | 3.723 | 3.867 | 5595 |
| pulp K=1 · NEON | 4.549 | 4.524 | 4.538 | 4.647 | 4591 |
| pulp K=2 · NEON | 2.630 | 2.620 | 2.631 | 2.738 | 7919 |
| pulp K=4 · NEON | 2.250 | 2.248 | 2.257 | 2.375 | 9232 |
| delta, plain+dispatch L=16 · NEON | 2.716 | 2.668 | 2.669 | 2.784 | 7806 |
| delta, pulp K=2 · NEON | 2.536 | 2.525 | 2.535 | 2.644 | 8217 |
| delta, pulp K=4 · NEON | 2.311 | 2.305 | 2.313 | 2.427 | 9009 |
| delta, pulp K=6 · NEON | 4.015 | 4.002 | 4.020 | 4.153 | 5182 |
| delta, pulp K=8 · NEON | 4.380 | 4.375 | 4.394 | 4.541 | 4741 |
| plain L=8 · baseline (with force) | 5.500 | 5.460 | 5.485 | 5.669 | 3799 |
| plain+dispatch L=16 · NEON (with force) | 5.425 | 5.359 | 5.382 | 5.611 | 3871 |
| pulp K=4 · NEON (with force) | 3.013 | 3.003 | 3.027 | 3.242 | 6883 |
| delta, pulp K=4 · NEON (with force) | 3.544 | 3.532 | 3.559 | 3.770 | 5854 |
| f64 plain+dispatch L=16 · NEON | 8.872 | 8.809 | 8.931 | 9.303 | 2333 |
| f64 pulp K=2 · NEON | 5.491 | 5.468 | 5.560 | 5.736 | 3747 |

### Subnormal states (10k partials, |z| ≈ 1e-39), ns per resonator-sample

| kernel · instruction set | FTZ/DAZ off | FTZ/DAZ on |
| --- | --- | --- |
| plain L=8 · baseline | 2.438 | 2.437 |
| pulp K=4 · NEON | 2.285 | 2.284 |

### 50 keys over A0..C8, 2 strings × 2 polarisations, all partials < 10 kHz: 8840 resonators, 48 kHz, block 64

| kernel · instruction set | RTF 1 core | RTF 2 threads | RTF 4 threads |
| --- | --- | --- | --- |
| plain L=8 · baseline | 1.127 | 0.565 | 0.334 |
| plain L=16 · baseline | 1.157 | – | – |
| plain L=32 · baseline | 2.319 | – | – |
| plain+dispatch L=16 · NEON | 1.158 | – | – |
| plain+dispatch L=32 · NEON | 2.424 | – | – |
| wide f32x8 K=1 · baseline | 1.349 | – | – |
| wide f32x8 K=2 · baseline | 1.072 | – | – |
| wide f32x8 K=4 · baseline | 1.683 | – | – |
| pulp K=1 · NEON | 2.025 | – | – |
| pulp K=2 · NEON | 1.185 | – | – |
| pulp K=4 · NEON | 1.021 | 0.509 | 0.294 |
| delta, plain+dispatch L=16 · NEON | 1.344 | – | – |
| delta, pulp K=2 · NEON | 1.145 | – | – |
| delta, pulp K=4 · NEON | 1.048 | 0.523 | 0.301 |
| delta, pulp K=6 · NEON | 1.795 | – | – |
| delta, pulp K=8 · NEON | 1.953 | – | – |
| pulp K=4 (f64 banks: K=2), lowest octave (A0..G#1) in f64 · NEON | 1.573 | – | – |

### Piano 14's dense pedalled passage (40 keys over C2..C6, every other key sympathetic), 48 kHz, block 64

| level | case | resonators (sympathetic weighted by rate) | kernel | RTF 1 core | RTF 4 threads | ns per resonator-sample |
| --- | --- | --- | --- | --- | --- | --- |
| Ultra | peak | 11822 | plain L=8 · baseline | 1.555 | 0.457 | 2.740 |
| Ultra | peak | 11822 | pulp K=4 · NEON | 1.396 | 0.394 | 2.461 |
| Ultra | peak | 11822 | delta, pulp K=4 · NEON | 1.432 | 0.415 | 2.524 |
| Ultra | average | 6268 | plain L=8 · baseline | 0.902 | 0.263 | 2.997 |
| Ultra | average | 6268 | pulp K=4 · NEON | 0.784 | 0.227 | 2.606 |
| Ultra | average | 6268 | delta, pulp K=4 · NEON | 0.804 | 0.224 | 2.673 |
| High | peak | 4916 | plain L=8 · baseline | 0.729 | 0.205 | 3.087 |
| High | peak | 4916 | pulp K=4 · NEON | 0.631 | 0.180 | 2.675 |
| High | peak | 4916 | delta, pulp K=4 · NEON | 0.647 | 0.188 | 2.744 |
| High | average | 2167 | plain L=8 · baseline | 0.407 | 0.117 | 3.909 |
| High | average | 2167 | pulp K=4 · NEON | 0.330 | 0.093 | 3.174 |
| High | average | 2167 | delta, pulp K=4 · NEON | 0.338 | 0.095 | 3.248 |
| Medium | peak | 2683 | plain L=8 · baseline | 0.413 | 0.120 | 3.210 |
| Medium | peak | 2683 | pulp K=4 · NEON | 0.355 | 0.106 | 2.756 |
| Medium | peak | 2683 | delta, pulp K=4 · NEON | 0.364 | 0.106 | 2.830 |
| Medium | average | 967 | plain L=8 · baseline | 0.210 | 0.061 | 4.530 |
| Medium | average | 967 | pulp K=4 · NEON | 0.165 | 0.046 | 3.545 |
| Medium | average | 967 | delta, pulp K=4 · NEON | 0.169 | 0.048 | 3.634 |
| Low | peak | 1030 | plain L=8 · baseline | 0.198 | 0.057 | 4.000 |
| Low | peak | 1030 | pulp K=4 · NEON | 0.158 | 0.046 | 3.199 |
| Low | peak | 1030 | delta, pulp K=4 · NEON | 0.162 | 0.050 | 3.279 |
| Low | average | 312 | plain L=8 · baseline | 0.121 | 0.037 | 8.090 |
| Low | average | 312 | pulp K=4 · NEON | 0.086 | 0.025 | 5.774 |
| Low | average | 312 | delta, pulp K=4 · NEON | 0.088 | 0.028 | 5.904 |
