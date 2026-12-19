---
title: "Literature pianos — scale, decay and contact checks"
---
# Literature pianos — scale, decay and contact checks

[[t-096-piano-from-published-physical-measurements|T-096]] exports four MIT pianos and one CC BY 4.0 Salamander hybrid as physical format v8. The 2026-12-19 directories each carry the model, 27-event golden, licence and bibliography. Generate them with `nix develop -c julia --project=training training/scripts/t096_literature_piano.jl export all`. Use `report <name>` in place of `export all` for one design's table.

T60 is the fundamental amplitude decay of one transverse string mode into the model bridge's resistive baseline. The coupled soundboard resonances and the other strings of each unison change the actual audible decay. Contact is the positive-force interval from the discrete hammer simulation at MIDI velocity 80 with a flat bridge.

## Plausibility by octave

The concert scales use a C4/C8 speaking-length ratio of about 12.2, or 1.87 per octave. The parlour, upright and hybrid use C4 lengths of 0.595, 0.545 and 0.610 m respectively. The model derives plain gauge from speaking length, tension and the first partial. The wound bass uses a tapered steel core and copper winding to supply the required linear density.

The stretch matches 6:3 partials for A0–A2, 4:2 for A2–A5 and 2:1 above A5, following aural octave practice. The solver uses each note's computed dispersion at the A anchors, fixes A4 at 440 Hz, and interpolates with a monotone cubic in cents. [Mario Igrec, Pianos Inside Out, Tuning](https://www.pianosinsideout.com/tuning.pdf)

### German Classical Piano I (2.74 m)

```text
Key  MIDI    L (m)    T (N)  core (mm)  μ (kg/m)  stress/UTS       B      cents  T60 free/damped (s)  contact (ms)  strings
A0    21    1.960   1500.0     2.190    0.13137       17.3%  3.87e-04   -14.87       24.50 /  0.95           4.33         1
C1    24    1.960   1381.7     1.940    0.08524       20.3%  2.59e-04   -11.74       24.82 /  0.87           3.83         1
C2    36    1.935   1003.0     1.246    0.01571       35.8%  6.22e-05    -3.03       21.89 /  0.66           3.31         2
C3    48    1.216    775.7     1.116    0.00768       34.5%  1.31e-04    -1.69       29.89 /  0.54           2.00         3
C4    60    0.650    700.0     0.992    0.00606       39.4%  3.17e-04    -1.31       18.02 /  0.44           1.60         3
C5    72    0.347    700.0     0.927    0.00530       45.1%  8.47e-04    +0.73       10.03 /  0.38           1.12         3
C6    84    0.186    700.0     0.866    0.00462       51.7%  2.26e-03    +4.99        5.49 /  0.32           0.79         3
C7    96    0.099    700.0     0.809    0.00404       59.2%  6.03e-03   +10.56        2.92 /  2.92           0.60         3
C8   108    0.053    700.0     0.754    0.00350       68.2%  1.59e-02   +26.58        1.46 /  1.46           0.40         3
```

### Japanese Jazz Piano I (2.75 m)

```text
Key  MIDI    L (m)    T (N)  core (mm)  μ (kg/m)  stress/UTS       B      cents  T60 free/damped (s)  contact (ms)  strings
A0    21    1.930   1550.0     2.190    0.14000       17.9%  3.86e-04   -14.88       24.00 /  0.95           4.04         1
C1    24    1.930   1425.7     1.935    0.09072       21.1%  2.56e-04   -11.76       24.38 /  0.87           3.58         1
C2    36    1.908   1028.1     1.241    0.01657       37.0%  6.14e-05    -3.08       21.75 /  0.66           3.19         2
C3    48    1.207    789.5     1.134    0.00793       34.0%  1.39e-04    -1.79       29.91 /  0.54           1.88         3
C4    60    0.645    710.0     1.006    0.00625       38.8%  3.37e-04    -1.39       18.06 /  0.44           1.52         3
C5    72    0.345    710.0     0.941    0.00546       44.4%  9.02e-04    +0.78       10.04 /  0.38           1.06         3
C6    84    0.184    710.0     0.879    0.00477       50.8%  2.41e-03    +5.30        5.48 /  0.32           0.75         3
C7    96    0.098    710.0     0.822    0.00417       58.2%  6.45e-03   +11.25        2.91 /  2.91           0.56         3
C8   108    0.053    710.0     0.766    0.00362       67.0%  1.70e-02   +28.37        1.44 /  1.44           0.38         3
```

### Parlour Grand Piano I (1.85 m)

```text
Key  MIDI    L (m)    T (N)  core (mm)  μ (kg/m)  stress/UTS       B      cents  T60 free/damped (s)  contact (ms)  strings
A0    21    1.410   1350.0     1.860    0.22934       21.6%  4.32e-04   -18.19       14.12 /  0.92           4.40         1
C1    24    1.410   1226.5     1.686    0.14676       23.9%  3.21e-04   -14.89       14.91 /  0.85           3.71         1
C2    36    1.408    831.2     1.185    0.02463       32.7%  1.16e-04    -4.90       16.23 /  0.65           2.33         2
C3    48    1.090    594.1     1.001    0.00733       32.8%  1.38e-04    -2.42       11.88 /  0.52           2.00         3
C4    60    0.595    515.0     0.929    0.00533       33.0%  3.97e-04    -1.77       14.72 /  0.44           1.65         3
C5    72    0.324    551.2     0.883    0.00481       39.1%  1.02e-03    +0.96        7.83 /  0.37           1.15         3
C6    84    0.176    587.5     0.837    0.00431       46.5%  2.61e-03    +6.28        4.10 /  0.32           0.79         3
C7    96    0.096    623.8     0.791    0.00386       55.1%  6.66e-03   +12.70        2.10 /  2.10           0.58         3
C8   108    0.052    660.0     0.745    0.00342       65.9%  1.67e-02   +30.30        1.03 /  1.03           0.40         3
```

### Studio Upright Piano I (1.3 m)

```text
Key  MIDI    L (m)    T (N)  core (mm)  μ (kg/m)  stress/UTS       B      cents  T60 free/damped (s)  contact (ms)  strings
A0    21    1.170   1150.0     1.820    0.28755       19.2%  6.75e-04   -29.53       10.94 /  0.91           4.94         1
C1    24    1.170   1061.2     1.667    0.18651       21.1%  5.15e-04   -24.47       11.51 /  0.84           3.65         1
C2    36    1.169    777.2     1.211    0.03356       29.3%  1.96e-04    -8.72       12.69 /  0.65           2.23         2
C3    48    0.973    606.8     1.004    0.00941       33.3%  1.71e-04    -4.57        9.97 /  0.52           1.92         3
C4    60    0.545    550.0     1.050    0.00680       27.6%  7.21e-04    -3.87       10.50 /  0.44           1.54         3
C5    72    0.302    573.8     0.964    0.00573       34.1%  1.60e-03    +1.92        5.69 /  0.37           1.08         3
C6    84    0.168    597.5     0.884    0.00481       42.4%  3.52e-03   +11.26        3.05 /  0.31           0.77         3
C7    96    0.093    621.2     0.810    0.00405       52.4%  7.79e-03   +19.80        1.62 /  1.62           0.56         3
C8   108    0.052    645.0     0.739    0.00337       65.4%  1.69e-02   +40.18        0.83 /  0.83           0.38         3
```

### Salamander C5 Literature (2.0 m)

```text
Key  MIDI    L (m)    T (N)  core (mm)  μ (kg/m)  stress/UTS       B      cents  T60 free/damped (s)  contact (ms)  strings
A0    21    1.580   1250.0     1.870    0.16861       19.8%  3.80e-04   -15.63       10.38 /  0.90           4.23         1
C1    24    1.580   1153.8     1.685    0.10966       22.5%  2.71e-04   -12.66       10.93 /  0.84           3.69         1
C2    36    1.575    846.2     1.164    0.02001       34.6%  8.46e-05    -3.95       12.04 /  0.64           2.27         2
C3    48    1.127    661.5     0.990    0.00763       37.4%  1.11e-04    -2.18        8.81 /  0.51           1.92         3
C4    60    0.610    600.0     0.979    0.00590       34.7%  3.98e-04    -1.78        8.36 /  0.43           1.44         3
C5    72    0.330    620.0     0.919    0.00521       40.6%  1.03e-03    +0.95        4.46 /  0.36           1.06         3
C6    84    0.178    640.0     0.862    0.00458       47.6%  2.64e-03    +6.29        2.36 /  0.30           0.75         3
C7    96    0.096    660.0     0.809    0.00403       55.8%  6.79e-03   +12.77        1.24 /  1.24           0.56         3
C8   108    0.052    680.0     0.756    0.00352       65.9%  1.72e-02   +30.72        0.63 /  0.63           0.38         3
```

## Golden parity

The hybrid's manifest specifies a relative peak error budget of `1e-4` and passes with `4.087e-5` at both tested block sizes. The four MIT manifests specify `5e-3` because of the culling difference above; their measured errors are `1.096e-3` (German), `9.564e-4` (Japanese), `2.726e-3` (parlour) and `2.861e-3` (upright).

On the round-one German plate, an isolated C6 v115 has relative errors of `3.685e-6`, `4.019e-6` and `4.085e-6` with 11, 20 and 41 coupled modes, with the same result with or without phantom. The short reproducer strikes C4 v110 at 0 s, releases C4 at 0.2 s, and strikes C6 v115 at 1.1 s. The onset error at 48 kHz is `1.232e-3` with 41 coupled modes or `1.130e-3` with 11. Phantom, pedals and simultaneous contacts are absent.

Ultra culls quiet high string partials on the damped C4 tail. C6 then drives a bridge whose load differs from Julia's full bank. At 100 kHz, where Reference runs without oversampling, the 41-mode onset error goes from `1.215e-3` in Ultra with 704 live string resonators to `3.051e-6` in Reference with 882. The reference keeps all the bank's partials. The exports retain the generated board coupling and the Rust test enforces the strict budget while the engine discrepancy awaits review.

## Listening and measured comparison

The listening pack contains single notes from A0 through C8, a chord, and a pedalled phrase per design. Each MIT export matches the committed Salamander physical model’s peak of 0.283 over the first 250 ms of a C4 velocity-80 strike. The hybrid retains the fitted radiation gains and peaks at 0.6658 on the same strike. The scratch report records the local WAV paths. Listening acceptance is pending. The hybrid needs the T-022/T-066 reference recordings for its objective scores. The T-096 worktree has the committed physical model files and lacks those recordings.
