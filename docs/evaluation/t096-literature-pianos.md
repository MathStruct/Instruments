---
title: "Literature pianos — scale, decay and contact checks"
---
# Literature pianos — scale, decay and contact checks

[[t-096-piano-from-published-physical-measurements|T-096]] exports four MIT pianos and one CC BY 4.0 Salamander hybrid as physical format v8. The 2026-12-19 directories each carry the model, 27-event golden, licence and bibliography. Generate them with `nix develop -c julia --project=training training/scripts/t096_literature_piano.jl export all`. Use `report <name>` in place of `export all` for one design's table.

T60 estimates fundamental amplitude decay as $\log(1000)/(\sigma+n_s(T/L)\operatorname{Re}Y(f_1))$. It uses the full driving-point admittance at the nominal first partial, including the coupled soundboard modes, and assumes all strings of the unison move in phase. The free column includes intrinsic loss. The damped column also includes the damper loss. Actual decay can have multiple stages as the unison beats and exchanges energy with the board. Contact is the positive-force interval from the discrete hammer simulation at MIDI velocity 80 with a flat bridge. The strike point gives the lowest key a longer contact than C2. The upright uses firmer felt in the lowest notes, tapering to its existing voicing at C2.

## Soundboard and sustain

The generated plates use near-isotropic effective bending stiffness and partially restrained rims. Ege and Boutillon found that a homogenised clamped plate describes low-frequency modes, with inter-rib localisation at higher frequencies. The generator uses the effective plate at high frequencies too as a radiation approximation. [Ege and Boutillon, *Synthetic description of the piano soundboard mechanical mobility*](https://arxiv.org/abs/1210.5688)

The generated plates couple only the lowest modes below 200 Hz, where individual resonances are well separated and the plate is below its mean-value regime. At and above 200 Hz, characteristic mobility already represents the modes’ average bridge conductance, and the explicit modes contribute only to radiation. The generated boards move coupled poles at least 2.5 modal decay widths away from string fundamentals, including unison and polarisation detuning. The coupled poles use a 2% loss factor, within the measured 1–3% range for most modes below 1.2 kHz. Each plate has a single mechanical input at the equivalent bridge-line position $(0.37a, 0.29b)$ for plate sides $a$ and $b$. Each coupled mode samples its shape there and divides by the square root of the modal mass. The baseline mobility comes from the characteristic mobility of the ribbed plate with the series bridge inertia evaluated at 400 Hz. Feed-forward thinning preserves each microphone's sum of squared radiation gains within each octave from 400 Hz. The Salamander hybrid uses its fitted board and bridge. [Ege, Boutillon and Rébillat (2013), §5.1](https://arxiv.org/abs/1212.2323)

| Design | 1–5 kHz modes/Hz, full → exported | Coupled modes | Five lowest modes (Hz) | y0 (s/kg) | A0 (s) | C2 (s) | C4 (s) | C5 (s) | C6 (s) |
| --- | ---: | ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| German Classical | 0.0558 → 0.0398 | 7 | 37.74, 79.74, 89.59, 127.42, 142.13 | 0.000408482 | 16.952 | 10.416 | 4.858 | 2.662 | 1.434 |
| Japanese Jazz | 0.0563 → 0.0395 | 7 | 37.74, 75.72, 90.03, 127.42, 134.99 | 0.000401949 | 16.497 | 9.837 | 4.836 | 2.648 | 1.425 |
| Parlour Grand | 0.0430 → 0.0398 | 5 | 47.57, 106.41, 107.09, 160.49, 190.82 | 0.000605638 | 10.480 | 7.210 | 4.089 | 2.138 | 1.101 |
| Studio Upright | 0.0377 → 0.0377 | 5 | 56.47, 112.61, 134.77, 189.44, 190.57 | 0.000756602 | 8.463 | 4.496 | 2.823 | 1.554 | 0.832 |
| Salamander hybrid | 0.0475 → 0.0475 | 11 | 22.50, 44.50, 46.50, 50.50, 84.50 | 0.00075896 | 1.391 | 1.165 | 2.377 | 1.493 | 0.815 |

### Fundamentals below 2 s

Dead spots: the table lists every fundamental through C5 whose prompt T60 is below 2 s. They sit next to one of the few bridge-coupled low board modes (below 200 Hz), as dead spots do on real pianos; the test requires only ≥ 0.5 s per key (no 0.1 s drain, review #1) and a C4 prompt T60 of 2.5–8 s on the grands (1.5–6 s on the upright; a measured ~2 m grand gives 4.6 s). Listen to these keys in particular. The fitted hybrid is included for comparison.

| Design | Key (MIDI) | T60 (s) | Shortfall from 2 s (s) |
| --- | --- | ---: | ---: |
| German Classical | E♭1 (27) | 1.7782 | 0.2218 |
| German Classical | F2 (41) | 1.7427 | 0.2573 |
| German Classical | C3 (48) | 1.8095 | 0.1905 |
| Japanese Jazz | E♭1 (27) | 1.7212 | 0.2788 |
| Japanese Jazz | F♯2 (42) | 1.1087 | 0.8913 |
| Japanese Jazz | C3 (48) | 1.6925 | 0.3075 |
| Parlour Grand | F♯1 (30) | 0.9836 | 1.0164 |
| Parlour Grand | G1 (31) | 0.6762 | 1.3238 |
| Parlour Grand | A♭2 (44) | 1.2292 | 0.7708 |
| Parlour Grand | A2 (45) | 0.6850 | 1.3150 |
| Parlour Grand | E3 (52) | 1.4564 | 0.5436 |
| Studio Upright | A1 (33) | 0.8811 | 1.1189 |
| Studio Upright | B♭1 (34) | 0.6070 | 1.3930 |
| Studio Upright | A2 (45) | 1.7906 | 0.2094 |
| Studio Upright | C3 (48) | 0.9226 | 1.0774 |
| Studio Upright | C♯3 (49) | 0.6398 | 1.3602 |
| Studio Upright | F♯3 (54) | 1.2231 | 0.7769 |
| Studio Upright | G3 (55) | 0.9407 | 1.0593 |
| Studio Upright | A♭4 (68) | 1.9102 | 0.0898 |
| Studio Upright | A4 (69) | 1.8147 | 0.1853 |
| Studio Upright | B♭4 (70) | 1.7236 | 0.2764 |
| Studio Upright | B4 (71) | 1.6369 | 0.3631 |
| Studio Upright | C5 (72) | 1.5544 | 0.4456 |
| Salamander hybrid | A0 (21) | 1.3909 | 0.6091 |
| Salamander hybrid | B♭0 (22) | 1.5877 | 0.4123 |
| Salamander hybrid | B0 (23) | 1.5288 | 0.4712 |
| Salamander hybrid | C1 (24) | 1.3018 | 0.6982 |
| Salamander hybrid | C♯1 (25) | 0.9943 | 1.0057 |
| Salamander hybrid | D1 (26) | 0.6738 | 1.3262 |
| Salamander hybrid | E♭1 (27) | 0.3898 | 1.6102 |
| Salamander hybrid | E1 (28) | 0.1787 | 1.8213 |
| Salamander hybrid | F1 (29) | 0.0338 | 1.9662 |
| Salamander hybrid | F♯1 (30) | 0.0091 | 1.9909 |
| Salamander hybrid | G1 (31) | 0.0602 | 1.9398 |
| Salamander hybrid | A♭1 (32) | 0.1050 | 1.8950 |
| Salamander hybrid | A1 (33) | 0.3419 | 1.6581 |
| Salamander hybrid | B♭1 (34) | 0.5880 | 1.4120 |
| Salamander hybrid | B1 (35) | 0.8674 | 1.1326 |
| Salamander hybrid | C2 (36) | 1.1651 | 0.8349 |
| Salamander hybrid | C♯2 (37) | 1.4504 | 0.5496 |
| Salamander hybrid | D2 (38) | 1.6654 | 0.3346 |
| Salamander hybrid | E♭2 (39) | 1.6615 | 0.3385 |
| Salamander hybrid | E2 (40) | 0.7941 | 1.2059 |
| Salamander hybrid | F2 (41) | 0.5716 | 1.4284 |
| Salamander hybrid | F♯2 (42) | 0.8054 | 1.1946 |
| Salamander hybrid | G2 (43) | 0.9458 | 1.0542 |
| Salamander hybrid | A♭2 (44) | 0.9329 | 1.0671 |
| Salamander hybrid | A2 (45) | 0.6101 | 1.3899 |
| Salamander hybrid | B♭2 (46) | 0.2002 | 1.7998 |
| Salamander hybrid | B2 (47) | 0.0188 | 1.9812 |
| Salamander hybrid | C3 (48) | 0.1306 | 1.8694 |
| Salamander hybrid | C♯3 (49) | 0.5382 | 1.4618 |
| Salamander hybrid | D3 (50) | 1.0036 | 0.9964 |
| Salamander hybrid | E♭3 (51) | 1.4240 | 0.5760 |
| Salamander hybrid | E3 (52) | 1.7622 | 0.2378 |
| Salamander hybrid | D4 (62) | 1.9752 | 0.0248 |
| Salamander hybrid | F♯4 (66) | 1.9505 | 0.0495 |
| Salamander hybrid | G4 (67) | 1.8631 | 0.1369 |
| Salamander hybrid | A♭4 (68) | 1.7925 | 0.2075 |
| Salamander hybrid | A4 (69) | 1.7155 | 0.2845 |
| Salamander hybrid | B♭4 (70) | 1.6395 | 0.3605 |
| Salamander hybrid | B4 (71) | 1.5653 | 0.4347 |
| Salamander hybrid | C5 (72) | 1.4931 | 0.5069 |

## Plausibility by octave

The concert scales use a C4/C8 speaking-length ratio of about 12.2, or 1.87 per octave. The parlour, upright and hybrid use C4 lengths of 0.595, 0.545 and 0.610 m respectively. The model derives plain gauge from speaking length, tension and the first partial. The wound bass uses a tapered steel core and copper winding to supply the required linear density.

The stretch matches 6:3 partials for A0–A2, 4:2 for A2–A5 and 2:1 above A5, following the octave types in Mario Igrec’s *Pianos Inside Out* (2013). The solver uses each note's computed dispersion at the A anchors, fixes the first partial of A4 at 440 Hz and interpolates with a monotone cubic in cents. The tables show the audible first partial. The exported `curve.cents_et` records the stiffness-free frequency, as in T-058.

### German Classical Piano I (2.74 m)

```text
Key  MIDI    L (m)    T (N)  core (mm)  μ (kg/m)  stress/UTS       B   f1 cents  T60 full free/damped (s)  contact (ms)  strings
A0    21    1.960   1500.0     2.190    0.13137       17.3%  3.87e-04   -14.87       16.95 /  0.93           5.77         1
C1    24    1.960   1381.7     1.940    0.08524       20.3%  2.59e-04   -11.74       14.03 /  0.85           5.02         1
C2    36    1.935   1003.0     1.246    0.01571       35.8%  6.22e-05    -3.03       10.42 /  0.64           3.00         2
C3    48    1.216    775.7     1.116    0.00768       34.5%  1.31e-04    -1.69        1.81 /  0.42           2.54         3
C4    60    0.650    700.0     0.992    0.00606       39.4%  3.17e-04    -1.31        4.86 /  0.42           1.85         3
C5    72    0.347    700.0     0.927    0.00530       45.1%  8.47e-04    +0.73        2.66 /  0.34           1.31         3
C6    84    0.186    700.0     0.866    0.00462       51.7%  2.26e-03    +4.99        1.43 /  0.28           1.04         3
C7    96    0.099    700.0     0.809    0.00404       59.2%  6.03e-03   +10.56        0.77 /  0.77           0.60         3
C8   108    0.053    700.0     0.754    0.00350       68.2%  1.59e-02   +26.58        0.40 /  0.40           0.38         3
```

### Japanese Jazz Piano I (2.75 m)

```text
Key  MIDI    L (m)    T (N)  core (mm)  μ (kg/m)  stress/UTS       B   f1 cents  T60 full free/damped (s)  contact (ms)  strings
A0    21    1.930   1550.0     2.190    0.14000       17.9%  3.86e-04   -14.88       16.50 /  0.93           5.60         1
C1    24    1.930   1425.7     1.935    0.09072       21.1%  2.56e-04   -11.76       13.66 /  0.85           4.88         1
C2    36    1.908   1028.1     1.241    0.01657       37.0%  6.14e-05    -3.08        9.84 /  0.64           2.92         2
C3    48    1.207    789.5     1.134    0.00793       34.0%  1.39e-04    -1.79        1.69 /  0.41           2.46         3
C4    60    0.645    710.0     1.006    0.00625       38.8%  3.37e-04    -1.39        4.84 /  0.42           1.81         3
C5    72    0.345    710.0     0.941    0.00546       44.4%  9.02e-04    +0.78        2.65 /  0.34           1.25         3
C6    84    0.184    710.0     0.879    0.00477       50.8%  2.41e-03    +5.30        1.43 /  0.28           1.02         3
C7    96    0.098    710.0     0.822    0.00417       58.2%  6.45e-03   +11.25        0.76 /  0.76           0.58         3
C8   108    0.053    710.0     0.766    0.00362       67.0%  1.70e-02   +28.37        0.40 /  0.40           0.35         3
```

### Parlour Grand Piano I (1.85 m)

```text
Key  MIDI    L (m)    T (N)  core (mm)  μ (kg/m)  stress/UTS       B   f1 cents  T60 full free/damped (s)  contact (ms)  strings
A0    21    1.410   1350.0     1.860    0.22934       21.6%  4.32e-04   -18.19       10.48 /  0.90           5.96         1
C1    24    1.410   1226.5     1.686    0.14676       23.9%  3.21e-04   -14.89       10.90 /  0.84           4.90         1
C2    36    1.408    831.2     1.185    0.02463       32.7%  1.16e-04    -4.90        7.21 /  0.62           2.83         2
C3    48    1.090    594.1     1.001    0.00733       32.8%  1.38e-04    -2.42        4.37 /  0.48           2.52         3
C4    60    0.595    515.0     0.929    0.00533       33.0%  3.97e-04    -1.77        4.09 /  0.41           1.85         3
C5    72    0.324    551.2     0.883    0.00481       39.1%  1.02e-03    +0.96        2.14 /  0.33           1.35         3
C6    84    0.176    587.5     0.837    0.00431       46.5%  2.61e-03    +6.28        1.10 /  0.26           1.04         3
C7    96    0.096    623.8     0.791    0.00386       55.1%  6.66e-03   +12.70        0.56 /  0.56           0.58         3
C8   108    0.052    660.0     0.745    0.00342       65.9%  1.67e-02   +30.30        0.29 /  0.29           0.38         3
```

### Studio Upright Piano I (1.3 m)

```text
Key  MIDI    L (m)    T (N)  core (mm)  μ (kg/m)  stress/UTS       B   f1 cents  T60 full free/damped (s)  contact (ms)  strings
A0    21    1.170   1150.0     1.820    0.28755       19.2%  6.75e-04   -29.53        8.46 /  0.88           5.67         1
C1    24    1.170   1061.2     1.667    0.18651       21.1%  5.15e-04   -24.47        8.88 /  0.82           4.75         1
C2    36    1.169    777.2     1.211    0.03356       29.3%  1.96e-04    -8.72        4.50 /  0.59           2.75         2
C3    48    0.973    606.8     1.004    0.00941       33.3%  1.71e-04    -4.57        0.92 /  0.34           2.48         3
C4    60    0.545    550.0     1.050    0.00680       27.6%  7.21e-04    -3.87        2.82 /  0.39           1.81         3
C5    72    0.302    573.8     0.964    0.00573       34.1%  1.60e-03    +1.92        1.55 /  0.31           1.25         3
C6    84    0.168    597.5     0.884    0.00481       42.4%  3.52e-03   +11.26        0.83 /  0.24           1.02         3
C7    96    0.093    621.2     0.810    0.00405       52.4%  7.79e-03   +19.80        0.44 /  0.44           0.58         3
C8   108    0.052    645.0     0.739    0.00337       65.4%  1.69e-02   +40.18        0.23 /  0.23           0.38         3
```

### Salamander C5 Literature (2.0 m)

```text
Key  MIDI    L (m)    T (N)  core (mm)  μ (kg/m)  stress/UTS       B   f1 cents  T60 full free/damped (s)  contact (ms)  strings
A0    21    1.580   1250.0     1.870    0.16861       19.8%  3.80e-04   -15.63        1.39 /  0.58           5.67         1
C1    24    1.580   1153.8     1.685    0.10966       22.5%  2.71e-04   -12.66        1.30 /  0.53           4.88         1
C2    36    1.575    846.2     1.164    0.02001       34.6%  8.46e-05    -3.95        1.17 /  0.43           2.79         2
C3    48    1.127    661.5     0.990    0.00763       37.4%  1.11e-04    -2.18        0.13 /  0.11           2.48         3
C4    60    0.610    600.0     0.979    0.00590       34.7%  3.98e-04    -1.78        2.38 /  0.38           1.79         3
C5    72    0.330    620.0     0.919    0.00521       40.6%  1.03e-03    +0.95        1.49 /  0.31           1.23         3
C6    84    0.178    640.0     0.862    0.00458       47.6%  2.64e-03    +6.29        0.81 /  0.24           1.02         3
C7    96    0.096    660.0     0.809    0.00403       55.8%  6.79e-03   +12.77        0.43 /  0.43           0.56         3
C8   108    0.052    680.0     0.756    0.00352       65.9%  1.72e-02   +30.72        0.22 /  0.22           0.38         3
```

## Golden parity

All five exports pass the Rust 27-event golden at block sizes 1, 64 and 513. The hybrid uses a relative peak error budget of `1e-4`. The MIT designs use `5e-3` because Rust Ultra culls quiet partials of released notes, removing their share of the bridge load. Julia keeps the full bank, so the two engines can differ at a later strike.

## Listening clips (T-115)

Render them from the committed models through the Rust engine (Ultra, 48 kHz, about 2 min):

```bash
nix develop -c cargo build --release -p instruments-demos
nix develop -c julia --project=training training/scripts/t096_literature_piano.jl listen   # → data/t115/
```

Per design, `data/t115/<design>/` holds:

| File | What | Level |
| --- | --- | --- |
| `notes.wav` | A0, C1 … C8, then the design's dead spots, velocity 80, each held 4 s and ringing 1.5 s, 0.3 s apart | raw engine level (float); the hybrid's file lowered by 2.9 dB to a −1 dBFS peak |
| `chord.wav` | C major spread C3–E4, velocity 80, held 3 s, no pedal | peak −1 dBFS |
| `phrase.wav` | C – Am – F – G, bass and arpeggio per 2 s bar, legato pedal, last chord ringing until 9 s | peak −1 dBFS |
| `notes/` | the single notes as separate WAVs, with `manifest.csv` (peak and RMS per note) | raw |

The MIDI files of the chord and the phrase are `data/t115/chord.mid` and `data/t115/phrase.mid` (`LiteraturePiano.listening_chord` and `listening_phrase`). The MIT designs share the 0.28 peak level of a C4 velocity-80 strike over its first 250 ms, so their `notes.wav` files compare in level; the hybrid keeps its fitted radiation gains. The clips are not committed (`data/` stays local).

**Listen first** to the dead spots, the last notes of each `notes.wav` (the table above, `LiteraturePiano.dead_spots`):

| Design | Dead-spot keys in `notes.wav` |
| --- | --- |
| German Classical | E♭1, F2, C3 |
| Japanese Jazz | E♭1, F♯2, C3 |
| Parlour Grand | F♯1, G1, A♭2, A2, E3 |
| Studio Upright | A1, B♭1, A2, C3, C♯3, F♯3, G3, A♭4, A4, B♭4, B4, C5 |

The hybrid's 40 entries apply the same estimate to its fitted Salamander board, which T-096 lists for comparison only; they cover almost all of A0–E3, so its clip has no separate dead-spot section (A0, C1, C2 and C3 in its `notes.wav` lie among them).

## Listening acceptance

Pending: the maintainer's verdict per design.

| Design | Verdict | Findings |
| --- | --- | --- |
| German Classical Piano I | pending | |
| Japanese Jazz Piano I | pending | |
| Parlour Grand Piano I | pending | |
| Studio Upright Piano I | pending | |
| Salamander C5 Literature | pending | |

## The hybrid's objective scores (T-022, T-066)

`salamander-c5-literature/2026-12-19` against the recordings with the [[t-022-evaluation-protocol|T-022]] protocol (116 Salamander notes, 29 keys, held-out keys and layers as frozen) and the [[t-066-performance-error-measure|T-066]] measure on 10 MAESTRO pieces, next to `salamander-c5-physical/2026-12-10` (the T-061 refinement it takes its board, bridge, attack and noises from). Run 2026-12-19 on the desktop:

```bash
nix develop -c cargo build --release -p instruments-demos
nix develop -c julia -t auto --project=training training/scripts/t022_eval.jl objective \
    --model models/piano/salamander-c5-literature/2026-12-19 --name literature_t115   # ~24 min
nix develop -c julia --project=training training/scripts/t022_eval.jl compare \
    training/results/{salamander,maestro}/t022_{physical_t061,literature_t115}.toml
```

The driver writes `<dataset>_<name>.*`; the files are renamed to the committed `t022_literature_t115*` (Salamander CC BY 4.0 in `training/results/salamander/`, MAESTRO CC BY-NC-SA 4.0 in `training/results/maestro/`). The physical column is the committed T-061 run: re-running it on today's engine gave identical Salamander numbers and MAESTRO within 0.07 dB.

| Metric (lower is better unless noted) | `salamander-c5-physical` | `salamander-c5-literature` |
| --- | ---: | ---: |
| Salamander multi-res STFT, gain-aligned (dB), all / held-out keys | 6.20 / 6.41 | 8.99 / 8.37 |
| Partial frequency MAE (cents), all / held-out keys | 6.3 / 2.6 | 43.8 / 17.8 |
| … in A0–B1 / C2–F♯3 / A3–F♯5 / G5–C8 | 15.0 / 2.4 / 1.4 / 9.0 | 194.9 / 27.2 / 6.4 / 10.1 |
| Early decay rate (0.05–0.5 s), relative error | 1.94 | 3.25 |
| Mid decay rate (0.5–2 s), relative error | 1.20 | 4.70 |
| Envelope MAE 0.3–2 s (dB) | 6.50 | 13.64 |
| Centroid vs velocity: Spearman r (higher better), all / A0–B1 | 0.93 / 0.98 | 0.53 / −0.41 |
| Centroid vs velocity: monotonicity (recordings 0.88; higher better) | 0.87 | 0.66 |
| MAESTRO multi-res STFT, gain-aligned (dB) | 6.60 | 7.93 |
| MAESTRO third-octave band MAE / bias (dB) | 5.13 / −2.56 | 5.53 / −3.21 |
| T-066 signed cost (dB), onset / after release / pedal down | +4.05 / +3.63 / −2.37 | +7.19 / +5.82 / −2.91 |

**Reading:** the hybrid scores worse than the fitted physical model on every summary metric except the centroid's absolute level on the held-out keys (141 vs 165 cents). That was expected of a model whose strings, hammers and decays come from published scale data, not from Salamander; the size of the gap lies in the bass. Below C2 its partials sit 195 cents from the recordings on average, and its brightness *falls* with velocity (Spearman −0.41): the literature scale's bass does not match the Salamander C5's strings, and its partial tracking finds about a quarter as many partials there (8.9 vs 36.4 per note). Its mid decay rates have a relative error of 4.7 against 1.2 (the metric is unsigned, so this does not say whether it sustains too long or too short), and in performance it is louder at onsets (+7.2 dB against +4.1 dB) and after releases. The objective numbers give no reason to prefer the hybrid as a Salamander substitute; whether it is a plausible piano on its own is the listening question above.
