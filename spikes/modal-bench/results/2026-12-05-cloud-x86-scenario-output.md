CPU: Intel(R) Xeon(R) Processor @ 2.30GHz · runtime dispatch: AVX-512, AVX2 · 4 threads available
Build: target x86_64 (baseline target features)

### Bank throughput: ns per resonator-sample (one block of 64), one core

| kernel · instruction set | N=1000 | N=4000 | N=10000 | N=40000 | resonators in real time at 48 kHz (N=10k) |
| --- | --- | --- | --- | --- | --- |
| plain L=8 · baseline | 0.252 | 0.247 | 0.248 | 0.247 | 84099 |
| plain L=16 · baseline | 0.175 | 0.170 | 0.169 | 0.169 | 122998 |
| plain L=32 · baseline | 0.193 | 0.185 | 0.184 | 0.182 | 112956 |
| plain+dispatch L=16 · AVX-512 | 0.171 | 0.167 | 0.166 | 0.166 | 125487 |
| plain+dispatch L=16 · AVX2 | 0.172 | 0.168 | 0.168 | 0.168 | 124190 |
| plain+dispatch L=32 · AVX-512 | 0.205 | 0.192 | 0.190 | 0.188 | 109393 |
| plain+dispatch L=32 · AVX2 | 0.205 | 0.191 | 0.192 | 0.181 | 108720 |
| wide f32x8 K=1 · baseline | 0.252 | 0.251 | 0.249 | 0.248 | 83502 |
| wide f32x8 K=2 · baseline | 0.174 | 0.171 | 0.171 | 0.170 | 121801 |
| wide f32x8 K=4 · baseline | 0.195 | 0.188 | 0.187 | 0.185 | 111498 |
| pulp K=1 · AVX-512 | 0.117 | 0.115 | 0.115 | 0.116 | 181794 |
| pulp K=1 · AVX2 | 0.187 | 0.184 | 0.182 | 0.184 | 114450 |
| pulp K=2 · AVX-512 | 0.077 | 0.073 | 0.073 | 0.074 | 286586 |
| pulp K=2 · AVX2 | 0.117 | 0.116 | 0.116 | 0.115 | 179024 |
| pulp K=4 · AVX-512 | 0.055 | 0.051 | 0.050 | 0.050 | 414877 |
| pulp K=4 · AVX2 | 0.091 | 0.089 | 0.088 | 0.087 | 235743 |
| delta, plain+dispatch L=16 · AVX-512 | 0.220 | 0.217 | 0.217 | 0.218 | 95948 |
| delta, plain+dispatch L=16 · AVX2 | 0.223 | 0.218 | 0.215 | 0.220 | 96863 |
| delta, pulp K=2 · AVX-512 | 0.089 | 0.085 | 0.082 | 0.082 | 253639 |
| delta, pulp K=2 · AVX2 | 0.142 | 0.141 | 0.141 | 0.140 | 148259 |
| delta, pulp K=4 · AVX-512 | 0.060 | 0.056 | 0.055 | 0.055 | 378456 |
| delta, pulp K=4 · AVX2 | 0.090 | 0.086 | 0.084 | 0.083 | 247311 |
| delta, pulp K=6 · AVX-512 | 0.053 | 0.050 | 0.049 | 0.048 | 428904 |
| delta, pulp K=6 · AVX2 | 0.082 | 0.080 | 0.080 | 0.081 | 259779 |
| delta, pulp K=8 · AVX-512 | 0.073 | 0.061 | 0.061 | 0.061 | 342121 |
| delta, pulp K=8 · AVX2 | 0.118 | 0.110 | 0.109 | 0.108 | 191456 |
| plain L=8 · baseline (with force) | 1.005 | 0.990 | 0.982 | 0.979 | 21206 |
| plain+dispatch L=16 · AVX-512 (with force) | 0.212 | 0.209 | 0.214 | 0.209 | 97405 |
| plain+dispatch L=16 · AVX2 (with force) | 0.216 | 0.219 | 0.213 | 0.213 | 97652 |
| pulp K=4 · AVX-512 (with force) | 0.071 | 0.064 | 0.063 | 0.066 | 328246 |
| pulp K=4 · AVX2 (with force) | 0.105 | 0.101 | 0.101 | 0.103 | 206932 |
| delta, pulp K=4 · AVX-512 (with force) | 0.079 | 0.070 | 0.068 | 0.068 | 305436 |
| delta, pulp K=4 · AVX2 (with force) | 0.117 | 0.111 | 0.111 | 0.111 | 187988 |
| f64 plain+dispatch L=16 · AVX-512 | 0.391 | 0.380 | 0.372 | 0.372 | 56011 |
| f64 pulp K=2 · AVX-512 | 0.154 | 0.148 | 0.148 | 0.148 | 141122 |
| f64 plain+dispatch L=16 · AVX2 | 0.381 | 0.378 | 0.389 | 0.370 | 53508 |
| f64 pulp K=2 · AVX2 | 0.254 | 0.251 | 0.246 | 0.252 | 84705 |

### Subnormal states (10k partials, |z| ≈ 1e-39), ns per resonator-sample

| kernel · instruction set | FTZ/DAZ off | FTZ/DAZ on |
| --- | --- | --- |
| plain L=8 · baseline | 33.168 | 0.253 |
| pulp K=4 · AVX-512 | 9.171 | 0.056 |
| pulp K=4 · AVX2 | 16.333 | 0.090 |

### 50 keys over A0..C8, 2 strings × 2 polarisations, all partials < 10 kHz: 8840 resonators, 48 kHz, block 64

| kernel · instruction set | RTF 1 core | RTF 2 threads | RTF 4 threads |
| --- | --- | --- | --- |
| plain L=8 · baseline | 0.113 | 0.060 | 0.032 |
| plain L=16 · baseline | 0.083 | – | – |
| plain L=32 · baseline | 0.107 | – | – |
| plain+dispatch L=16 · AVX-512 | 0.083 | – | – |
| plain+dispatch L=16 · AVX2 | 0.082 | – | – |
| plain+dispatch L=32 · AVX-512 | 0.107 | – | – |
| plain+dispatch L=32 · AVX2 | 0.108 | – | – |
| wide f32x8 K=1 · baseline | 0.116 | – | – |
| wide f32x8 K=2 · baseline | 0.079 | – | – |
| wide f32x8 K=4 · baseline | 0.090 | – | – |
| pulp K=1 · AVX-512 | 0.053 | – | – |
| pulp K=1 · AVX2 | 0.085 | – | – |
| pulp K=2 · AVX-512 | 0.036 | – | – |
| pulp K=2 · AVX2 | 0.052 | – | – |
| pulp K=4 · AVX-512 | 0.030 | 0.016 | 0.009 |
| pulp K=4 · AVX2 | 0.043 | 0.023 | 0.011 |
| delta, plain+dispatch L=16 · AVX-512 | 0.100 | – | – |
| delta, plain+dispatch L=16 · AVX2 | 0.102 | – | – |
| delta, pulp K=2 · AVX-512 | 0.042 | – | – |
| delta, pulp K=2 · AVX2 | 0.064 | – | – |
| delta, pulp K=4 · AVX-512 | 0.032 | 0.017 | 0.010 |
| delta, pulp K=4 · AVX2 | 0.044 | 0.023 | 0.013 |
| delta, pulp K=6 · AVX-512 | 0.035 | – | – |
| delta, pulp K=6 · AVX2 | 0.045 | – | – |
| delta, pulp K=8 · AVX-512 | 0.042 | – | – |
| delta, pulp K=8 · AVX2 | 0.061 | – | – |
| pulp K=4 (f64 banks: K=2), lowest octave (A0..G#1) in f64 · AVX-512 | 0.046 | – | – |
| pulp K=4 (f64 banks: K=2), lowest octave (A0..G#1) in f64 · AVX2 | 0.069 | – | – |

### Piano 14's dense pedalled passage (40 keys over C2..C6, every other key sympathetic), 48 kHz, block 64

| level | case | resonators (sympathetic weighted by rate) | kernel | RTF 1 core | RTF 4 threads | ns per resonator-sample |
| --- | --- | --- | --- | --- | --- | --- |
| Ultra | peak | 11822 | plain L=8 · baseline | 0.159 | 0.046 | 0.281 |
| Ultra | peak | 11822 | pulp K=4 · AVX-512 | 0.045 | 0.014 | 0.079 |
| Ultra | peak | 11822 | pulp K=4 · AVX2 | 0.064 | 0.020 | 0.113 |
| Ultra | peak | 11822 | delta, pulp K=4 · AVX-512 | 0.048 | 0.015 | 0.085 |
| Ultra | peak | 11822 | delta, pulp K=4 · AVX2 | 0.066 | 0.019 | 0.116 |
| Ultra | average | 6268 | plain L=8 · baseline | 0.093 | 0.027 | 0.309 |
| Ultra | average | 6268 | pulp K=4 · AVX-512 | 0.031 | 0.011 | 0.103 |
| Ultra | average | 6268 | pulp K=4 · AVX2 | 0.041 | 0.012 | 0.136 |
| Ultra | average | 6268 | delta, pulp K=4 · AVX-512 | 0.033 | 0.010 | 0.110 |
| Ultra | average | 6268 | delta, pulp K=4 · AVX2 | 0.043 | 0.013 | 0.144 |
| High | peak | 4916 | plain L=8 · baseline | 0.075 | 0.023 | 0.317 |
| High | peak | 4916 | pulp K=4 · AVX-512 | 0.024 | 0.009 | 0.101 |
| High | peak | 4916 | pulp K=4 · AVX2 | 0.033 | 0.011 | 0.141 |
| High | peak | 4916 | delta, pulp K=4 · AVX-512 | 0.027 | 0.009 | 0.113 |
| High | peak | 4916 | delta, pulp K=4 · AVX2 | 0.035 | 0.010 | 0.149 |
| High | average | 2167 | plain L=8 · baseline | 0.041 | 0.017 | 0.395 |
| High | average | 2167 | pulp K=4 · AVX-512 | 0.018 | 0.006 | 0.171 |
| High | average | 2167 | pulp K=4 · AVX2 | 0.021 | 0.008 | 0.206 |
| High | average | 2167 | delta, pulp K=4 · AVX-512 | 0.019 | 0.008 | 0.185 |
| High | average | 2167 | delta, pulp K=4 · AVX2 | 0.023 | 0.010 | 0.226 |
| Medium | peak | 2683 | plain L=8 · baseline | 0.042 | 0.016 | 0.327 |
| Medium | peak | 2683 | pulp K=4 · AVX-512 | 0.015 | 0.007 | 0.116 |
| Medium | peak | 2683 | pulp K=4 · AVX2 | 0.019 | 0.009 | 0.146 |
| Medium | peak | 2683 | delta, pulp K=4 · AVX-512 | 0.016 | 0.007 | 0.124 |
| Medium | peak | 2683 | delta, pulp K=4 · AVX2 | 0.020 | 0.009 | 0.152 |
| Medium | average | 967 | plain L=8 · baseline | 0.021 | 0.009 | 0.456 |
| Medium | average | 967 | pulp K=4 · AVX-512 | 0.012 | 0.005 | 0.250 |
| Medium | average | 967 | pulp K=4 · AVX2 | 0.010 | 0.005 | 0.224 |
| Medium | average | 967 | delta, pulp K=4 · AVX-512 | 0.013 | 0.006 | 0.279 |
| Medium | average | 967 | delta, pulp K=4 · AVX2 | 0.011 | 0.005 | 0.240 |
| Low | peak | 1030 | plain L=8 · baseline | 0.020 | 0.008 | 0.411 |
| Low | peak | 1030 | pulp K=4 · AVX-512 | 0.010 | 0.005 | 0.200 |
| Low | peak | 1030 | pulp K=4 · AVX2 | 0.010 | 0.004 | 0.207 |
| Low | peak | 1030 | delta, pulp K=4 · AVX-512 | 0.011 | 0.006 | 0.220 |
| Low | peak | 1030 | delta, pulp K=4 · AVX2 | 0.012 | 0.005 | 0.236 |
| Low | average | 312 | plain L=8 · baseline | 0.012 | 0.005 | 0.795 |
| Low | average | 312 | pulp K=4 · AVX-512 | 0.008 | 0.003 | 0.501 |
| Low | average | 312 | pulp K=4 · AVX2 | 0.010 | 0.004 | 0.640 |
| Low | average | 312 | delta, pulp K=4 · AVX-512 | 0.008 | 0.003 | 0.538 |
| Low | average | 312 | delta, pulp K=4 · AVX2 | 0.011 | 0.004 | 0.763 |
