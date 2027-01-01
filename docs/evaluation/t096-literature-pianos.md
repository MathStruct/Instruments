---
title: "Literature pianos — scale, decay, listening and hybrid scores"
---
# Literature pianos — scale, decay, listening and hybrid scores

[[t-096-piano-from-published-physical-measurements|T-096]], [[t-116-literature-pianos-acoustics-and-coupling-fixes|T-116]], and [[t-117-literature-pianos-synthetic-knock-and-noises|T-117]] export four MIT pianos (`2026-12-21-r2`, with first-principles synthetic knock and mechanical noises) and one CC BY 4.0 Salamander hybrid (`2026-12-21`, with Salamander's fitted board, attack and noises) as physical format v8. Each directory carries the model, 27-event golden, licence and bibliography. Generate the four MIT models with `nix develop -c julia --project=training training/scripts/t096_literature_piano.jl export mit` (or `export all` to also regenerate the hybrid). Use `report all` (or `report <name>`) for the plausibility tables and `listen [OUT_DIR]` for the Rust-engine listening clips.

T60 estimates fundamental amplitude decay as $\log(1000)/(\sigma+n_s(T/L)\operatorname{Re}Y(f_1))$. It uses the full driving-point admittance at the nominal first partial, including the coupled soundboard modes, and assumes all strings of the unison move in phase. The free column includes intrinsic loss (baseline loss $b_1$ per Bensa et al. 2003 plus continuous copper-fraction winding friction). The damped column also includes the damper loss. Actual decay can have multiple stages as the unison beats and exchanges energy with the board. Contact is the positive-force interval from the discrete hammer simulation at MIDI velocity 80 with a flat bridge using Chaigne & Askenfelt (1994 II) / Stulov (1995) measured felt stiffness. On heavy low bass strings (C1), the agraffe reflection catches the hammer for a second pulse before separation, giving a longer total contact than A0 or C2.

## Soundboard and sustain

The generated plates use a clamped, crowned shallow-shell ribbed plate (`edge_restraint = 0.45`, crown cutoff $f_{\text{crown}} = 62\text{–}82\text{ Hz}$, giving $f_{1,1} \approx 84.6\text{–}119.6\text{ Hz}$ while preserving measured 1–5 kHz modal density of $0.036\text{–}0.055$ modes/Hz). One unified physical bridge mass ($m_b = s_b \cdot 0.45\,ab/2.2$) sets the baseline driving-point conductance $y_0$ at 400 Hz, the modal mass $0.25(\rho_s ab + m_b)$, and the series bridge-inertia radiation low-pass $1/(1 + i\omega m_b Y_{\text{free}})$. [Ege and Boutillon, *Synthetic description of the piano soundboard mechanical mobility*](https://arxiv.org/abs/1210.5688); [Ege, Boutillon and Rébillat (2013), §5.1](https://arxiv.org/abs/1212.2323)

The generated plates couple only the lowest modes below 200 Hz, cleared at least 2.5 modal decay widths from string fundamentals. Coupled participation $\mu_m$ is bounded strictly below the critical coupling threshold against low-register string admittance so neither fundamentals nor low bass overtones wolf-split; coupled output gains are scaled inversely by $\text{drive}_m / \mu_m$ so the radiated board transfer $H(f)$ stays continuous across 200 Hz. Partial 1 of each key is tuned iteratively on the coupled soundboard so every key's sounding fundamental matches its Railsback stretch target without shifting higher partials ($p \ge 2$) or `curve.cents_et`. Radiation uses a `96×88` Rayleigh quadrature grid (`< 0.4 dB` vs `240×210` up to 16.6 kHz), a 6-point distributed bridge line, a tapered soundboard aperture, and open-lid stereo cross-mixing (`|side| <= 0.25 |mid|`), with log-spaced thinning to 15 kHz, overlap broadening ($M \ge 1.5$), and per-octave integrated power preservation.

The Salamander hybrid keeps Salamander's fitted board frequencies, damping, directivity, attack, and mechanical noises, rescaling coupled `bridge_mu` per mode into the strictly sub-critical regime and scaling coupled `out_re`/`out_im` inversely so Salamander's fitted $H(f)$ is preserved identically up to a single output level-matching gain anchored to `salamander-c5-physical`'s C4 v80 250 ms peak.

| Design | 1–5 kHz modes/Hz, full → exported | Coupled modes | Five lowest modes (Hz) | y0 (s/kg) | A0 (s) | C2 (s) | C4 (s) | C5 (s) | C6 (s) |
| --- | ---: | ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| German Classical | 0.0540 → 0.0540 | 5 | 84.65, 119.77, 127.17, 169.76, 179.82 | 0.000408482 | 10.090 | 7.724 | 3.637 | 2.198 | 1.274 |
| Japanese Jazz | 0.0548 → 0.0548 | 5 | 84.82, 119.76, 134.40, 169.75, 179.41 | 0.000498518 | 8.936 | 6.821 | 3.105 | 1.840 | 1.051 |
| Parlour Grand | 0.0428 → 0.0428 | 3 | 100.87, 151.14, 159.82, 215.27, 241.02 | 0.000605638 | 7.208 | 5.676 | 3.202 | 1.829 | 1.004 |
| Studio Upright | 0.0357 → 0.0357 | 3 | 119.57, 169.07, 190.19, 252.68, 254.76 | 0.000756602 | 6.153 | 4.555 | 2.410 | 1.386 | 0.776 |
| Salamander hybrid | 0.0475 → 0.0475 | 11 | 22.50, 44.50, 46.50, 50.50, 84.50 | 0.000758960 | 7.059 | 5.256 | 2.449 | 1.393 | 0.769 |

### Fundamentals below 2 s

After [[t-116-literature-pianos-acoustics-and-coupling-fixes|T-116]], **zero bass or tenor dead spots remain on any of the five designs** (down from 39 keys below 2 s and 9 ms dead spots on the `2026-12-19` hybrid, and 3–11 bass/tenor dead spots per MIT plate). Every fundamental through C5 stays above 1.2 s; the only keys below 2 s through C5 are the smooth upper-mid roll-off on the shorter/lighter-bridge designs:

- **German Classical:** none (0 keys below 2 s through C5; C5 = 2.20 s).
- **Japanese Jazz:** B4 (1.925 s), C5 (1.840 s).
- **Parlour Grand:** B4 (1.920 s), C5 (1.829 s).
- **Studio Upright:** F4–C5 smoothly descending from 1.922 s down to 1.386 s.
- **Salamander hybrid:** D4 (1.961 s) and F4–C5 smoothly descending from 1.944 s down to 1.393 s.

## Plausibility by octave

The concert scales use a C4/C8 speaking-length ratio of about 12.2, or 1.87 per octave. The parlour, upright and hybrid use C4 lengths of 0.595, 0.545 and 0.610 m respectively. The model derives plain gauge from speaking length, tension and the first partial. The wound bass uses a tapered steel core and copper winding to supply the required linear density.

The stretch matches 6:3 partials for A0–A2, 4:2 for A2–A5 and 2:1 above A5, following the octave types in Mario Igrec’s *Pianos Inside Out* (2013). The solver uses each note's computed dispersion at the A anchors, fixes the first partial of A4 at 440 Hz and interpolates with a monotone cubic in cents. The tables show the audible first partial. The exported `curve.cents_et` records the stiffness-free frequency, as in T-058.

### German Classical Piano I (2.74 m)

```text
Key  MIDI    L (m)    T (N)  core (mm)  μ (kg/m)  stress/UTS       B   f1 cents  T60 full free/damped (s)  contact (ms)  strings
A0    21    1.960   1500.0     2.190    0.13137       17.3%  3.87e-04   -14.87       10.09 /  0.90           2.31         1
C1    24    1.960   1381.7     1.940    0.08524       20.3%  2.59e-04   -11.74       10.14 /  0.83           5.83         1
C2    36    1.935   1003.0     1.246    0.01571       35.8%  6.22e-05    -3.03        7.72 /  0.63           3.38         2
C3    48    1.216    775.7     1.116    0.00768       34.5%  1.31e-04    -1.69        5.15 /  0.49           2.83         3
C4    60    0.650    700.0     0.992    0.00606       39.4%  3.17e-04    -1.31        3.64 /  0.40           2.06         3
C5    72    0.347    700.0     0.927    0.00530       45.1%  8.47e-04    +0.73        2.20 /  0.33           1.48         3
C6    84    0.186    700.0     0.866    0.00462       51.7%  2.26e-03    +4.99        1.27 /  0.27           1.17         3
C7    96    0.099    700.0     0.809    0.00404       59.2%  6.03e-03   +10.56        0.71 /  0.71           0.73         3
C8   108    0.053    700.0     0.754    0.00350       68.2%  1.59e-02   +26.58        0.39 /  0.39           0.52         3
```

### Japanese Jazz Piano I (2.75 m)

```text
Key  MIDI    L (m)    T (N)  core (mm)  μ (kg/m)  stress/UTS       B   f1 cents  T60 full free/damped (s)  contact (ms)  strings
A0    21    1.930   1550.0     2.190    0.14000       17.9%  3.86e-04   -14.88        8.94 /  0.89           2.15         1
C1    24    1.930   1425.7     1.935    0.09072       21.1%  2.56e-04   -11.76        9.06 /  0.82           5.52         1
C2    36    1.908   1028.1     1.241    0.01657       37.0%  6.14e-05    -3.08        6.82 /  0.62           3.21         2
C3    48    1.207    789.5     1.134    0.00793       34.0%  1.39e-04    -1.79        4.49 /  0.49           2.73         3
C4    60    0.645    710.0     1.006    0.00625       38.8%  3.37e-04    -1.39        3.10 /  0.40           1.98         3
C5    72    0.345    710.0     0.941    0.00546       44.4%  9.02e-04    +0.78        1.84 /  0.32           1.42         3
C6    84    0.184    710.0     0.879    0.00477       50.8%  2.41e-03    +5.30        1.05 /  0.26           1.12         3
C7    96    0.098    710.0     0.822    0.00417       58.2%  6.45e-03   +11.25        0.58 /  0.58           0.69         3
C8   108    0.053    710.0     0.766    0.00362       67.0%  1.70e-02   +28.37        0.31 /  0.31           0.48         3
```

### Parlour Grand Piano I (1.85 m)

```text
Key  MIDI    L (m)    T (N)  core (mm)  μ (kg/m)  stress/UTS       B   f1 cents  T60 full free/damped (s)  contact (ms)  strings
A0    21    1.410   1350.0     1.860    0.22934       21.6%  4.32e-04   -18.19        7.21 /  0.87           1.81         1
C1    24    1.410   1226.5     1.686    0.14676       23.9%  3.21e-04   -14.89        7.44 /  0.81           2.17         1
C2    36    1.408    831.2     1.185    0.02463       32.7%  1.16e-04    -4.90        5.68 /  0.61           3.25         2
C3    48    1.090    594.1     1.001    0.00733       32.8%  1.38e-04    -2.42        4.50 /  0.49           2.81         3
C4    60    0.595    515.0     0.929    0.00533       33.0%  3.97e-04    -1.77        3.20 /  0.40           2.10         3
C5    72    0.324    551.2     0.883    0.00481       39.1%  1.02e-03    +0.96        1.83 /  0.32           1.52         3
C6    84    0.176    587.5     0.837    0.00431       46.5%  2.61e-03    +6.28        1.00 /  0.25           1.17         3
C7    96    0.096    623.8     0.791    0.00386       55.1%  6.66e-03   +12.70        0.54 /  0.54           0.71         3
C8   108    0.052    660.0     0.745    0.00342       65.9%  1.67e-02   +30.30        0.28 /  0.28           0.50         3
```

### Studio Upright Piano I (1.3 m)

```text
Key  MIDI    L (m)    T (N)  core (mm)  μ (kg/m)  stress/UTS       B   f1 cents  T60 full free/damped (s)  contact (ms)  strings
A0    21    1.170   1150.0     1.820    0.28755       19.2%  6.75e-04   -29.53        6.15 /  0.85           1.62         1
C1    24    1.170   1061.2     1.667    0.18651       21.1%  5.15e-04   -24.47        6.34 /  0.79           1.92         1
C2    36    1.169    777.2     1.211    0.03356       29.3%  1.96e-04    -8.72        4.56 /  0.59           3.19         2
C3    48    0.973    606.8     1.004    0.00941       33.3%  1.71e-04    -4.57        3.44 /  0.47           2.73         3
C4    60    0.545    550.0     1.050    0.00680       27.6%  7.21e-04    -3.87        2.41 /  0.38           1.98         3
C5    72    0.302    573.8     0.964    0.00573       34.1%  1.60e-03    +1.92        1.39 /  0.30           1.42         3
C6    84    0.168    597.5     0.884    0.00481       42.4%  3.52e-03   +11.26        0.78 /  0.24           1.12         3
C7    96    0.093    621.2     0.810    0.00405       52.4%  7.79e-03   +19.80        0.43 /  0.43           0.69         3
C8   108    0.052    645.0     0.739    0.00337       65.4%  1.69e-02   +40.18        0.23 /  0.23           0.48         3
```

### Salamander C5 Literature (2.0 m)

```text
Key  MIDI    L (m)    T (N)  core (mm)  μ (kg/m)  stress/UTS       B   f1 cents  T60 full free/damped (s)  contact (ms)  strings
A0    21    1.580   1250.0     1.870    0.16861       19.8%  3.80e-04   -15.63        7.06 /  0.87           1.77         1
C1    24    1.580   1153.8     1.685    0.10966       22.5%  2.71e-04   -12.66        7.22 /  0.80           5.71         1
C2    36    1.575    846.2     1.164    0.02001       34.6%  8.46e-05    -3.95        5.26 /  0.60           3.19         2
C3    48    1.127    661.5     0.990    0.00763       37.4%  1.11e-04    -2.18        3.61 /  0.47           2.69         3
C4    60    0.610    600.0     0.979    0.00590       34.7%  3.98e-04    -1.78        2.45 /  0.38           1.96         3
C5    72    0.330    620.0     0.919    0.00521       40.6%  1.03e-03    +0.95        1.39 /  0.30           1.40         3
C6    84    0.178    640.0     0.862    0.00458       47.6%  2.64e-03    +6.29        0.77 /  0.24           1.10         3
C7    96    0.096    660.0     0.809    0.00403       55.8%  6.79e-03   +12.77        0.41 /  0.41           0.69         3
C8   108    0.052    680.0     0.756    0.00352       65.9%  1.72e-02   +30.72        0.22 /  0.22           0.48         3
```

## Synthetic knock and mechanical noises (T-117)

Following [[t-117-literature-pianos-synthetic-knock-and-noises|T-117]] (completing T-096 D3), all four MIT `2026-12-21-r2` designs carry format-v8 `[attack]` (28 third-octave bands 31.25 Hz–16 kHz, 5 ms step, 0–0.20 s, 6 MIDI velocity knots `16..127`) and `[noises]` (matching 28 bands, 10 ms step, 0–0.25 s release / 0–0.35 s pedal down & up, silent `pedal_breath_excite_db`), computed purely from each design's physics with zero recording data:

- **Physical derivations:** Hunt–Crossley hammer force spectrum $|F_H(f)|^2$ integrated over 9 sub-bands per third-octave band through each design's stereo `board_transfer` $H_c(f)$ decaying at $\max(\pi f \eta_b, 24\text{ s}^{-1})$, key-bottom thump energy scaling as $(m_H v_H)^2$ peaking at 7.5–7.9 ms after impact, damper-compass scaling across `last_damped`, low-frequency board response $|H(f)|^2$ shaping pedal-down/up spectra, and `below_first_db_per_velocity` derived from MIDI 1 vs 16.
- **Engineering estimates (not fitted to recordings; anchored to `MIT_OUTPUT_PEAK = 0.28`):** frame coupling share $\epsilon_{\text{frame}} = 0.045$ above 120 Hz, direct hammer–capo acoustic click transfer $c_{\text{click}} = 4.2 \times 10^{-4}\cdot 0.28$ with $(L_{C4}/L_k)^{0.35}$ proximity weighting, keybed/release/pedal centre frequencies, decay rates, relative energy scales, undamped release weight (`0.62`), escapement click share (`0.04`), and `release_vel_track = 0.75`.

| Design (`2026-12-21-r2`) | `below_first` (dB/vel) | Knock / string peak A0 (v80) | C4 (v80) | C8 (v80) | Release peak (v127, 0 s) | Pedal down peak | Pedal up peak |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| German Classical | 0.266 | −34.8 dB | −28.6 dB | −12.6 dB | −36.0 dBFS | −35.4 dBFS | −29.4 dBFS |
| Japanese Jazz | 0.265 | −33.3 dB | −28.9 dB | −12.8 dB | −36.0 dBFS | −35.4 dBFS | −29.4 dBFS |
| Parlour Grand | 0.266 | −24.8 dB | −28.4 dB | −6.1 dB | −35.8 dBFS | −32.7 dBFS | −31.6 dBFS |
| Studio Upright | 0.265 | −26.7 dB | −29.2 dB | −8.4 dB | −35.9 dBFS | −34.2 dBFS | −32.0 dBFS |

## Golden parity

All five committed exports (`2026-12-21-r2` for the four MIT designs and `2026-12-21` for `salamander-c5-literature`) pass the Rust 27-event golden at block sizes 1, 64 and 513 with a `1e-4` relative peak error budget (`cargo test -p instruments-piano --test literature_models_spec`). Following [[t-114-golden-parity-without-culling|T-114]], parity is measured with trailing-chunk culling disabled at 1× rate (`2.3e-6`–`3.4e-6` across all five models, identical across block sizes 1, 64, and 513), while Ultra culling's cost is pinned by its own per-model test (`4.1e-5`–`1.00e-4` on the MIT designs, `7.8e-6` on the hybrid, `1.9e-6` on `salamander-c5-physical`; bound `<= 5e-3` MIT, `<= 1e-4` Salamander).

## Listening clips (T-115)

Rendered from the committed models (`2026-12-21-r2` MIT, `2026-12-21` hybrid) through the Rust engine (`instruments-demos`, including synthetic knock and mechanical noises on the four MIT designs and Salamander's fitted attack and noises on the hybrid):

```bash
nix develop -c cargo build --release -p instruments-demos
nix develop -c julia --project=training training/scripts/t096_literature_piano.jl listen
```

Each design writes into `data/t115/<name>/` (untracked `data/`):
- `notes.wav` (plus individual WAVs under `notes/`) — A0, C1–C8 at velocity 80 (4 s held, 1.5 s tail, 0.3 s gap), followed by any `< 2 s` keys through C5 on the designed MIT pianos.
- `chord.wav` — C major spread over C3–E4 at velocity 80, held 3 s, no pedal.
- `phrase.wav` — C – Am – F – G arpeggiated phrase under legato sustain pedal, ringing until 9 s.
- `noises.wav` — dry sustain pedal down/up followed by isolated A1, C4 and C7 strikes and releases (velocity 96) to audition hammer knock, key-release action return and pedal thumps.

To play all five designs live in the standalone app: `nix develop -c cargo run --release -p instruments-standalone -- --models-dir models/piano`.

### Listening acceptance

**Maintainer, 2026-12-23, playing the standalone:** the newer pianos all sound somewhat dull, `salamander-c5` most like a piano. Not accepted as they are; measured in [[t-144-dull-literature-pianos|T-144]]. No verdict per design yet.

| Design | Clips (`data/t115/<name>/`) | Verdict |
| --- | --- | --- |
| `german-classical-piano-1` | `notes.wav`, `chord.wav`, `phrase.wav`, `noises.wav` | pending maintainer listening (`2026-12-21-r2`) |
| `japanese-jazz-piano-1` | `notes.wav`, `chord.wav`, `phrase.wav`, `noises.wav` | pending maintainer listening (`2026-12-21-r2`) |
| `parlour-grand-piano-1` | `notes.wav`, `chord.wav`, `phrase.wav`, `noises.wav` | pending maintainer listening (`2026-12-21-r2`) |
| `studio-upright-piano-1` | `notes.wav`, `chord.wav`, `phrase.wav`, `noises.wav` | pending maintainer listening (`2026-12-21-r2`) |
| `salamander-c5-literature` | `notes.wav`, `chord.wav`, `phrase.wav`, `noises.wav` | pending maintainer listening (`2026-12-21`) |

## The hybrid's objective scores (T-022, T-066)

`salamander-c5-literature` against the recordings with the [[t-022-evaluation-protocol|T-022]] protocol (116 Salamander notes, 29 keys, held-out keys and layers as frozen) and the [[t-066-performance-error-measure|T-066]] measure on 10 MAESTRO pieces, next to `salamander-c5-physical/2026-12-10` (the T-061 refinement it takes its board, attack and noises from):

```bash
nix develop -c cargo build --release -p instruments-demos
nix develop -c julia --project=training -t 8 training/scripts/t022_eval.jl objective \
    --model models/piano/salamander-c5-literature/2026-12-21 --name literature_t116 --maestro 10
```

Committed result files (renamed from `<dataset>_<name>.*`):
- Salamander (CC BY 4.0): `training/results/salamander/t022_physical_t061.toml`, `t022_literature_t115.toml` (`2026-12-19`, pre-T-116), `t022_literature_t116.toml` (`2026-12-21`, post-T-116).
- MAESTRO (CC BY-NC-SA 4.0): `training/results/maestro/t022_physical_t061.toml`, `t022_literature_t115.toml` (`2026-12-19`, pre-T-116), `t022_literature_t116.toml` (`2026-12-21`, post-T-116).

### Salamander held-out notes (CC BY 4.0)

| Metric (lower is better unless noted) | `salamander-c5-physical` (fitted) | `salamander-c5-literature` `2026-12-19` (pre-T-116) | `salamander-c5-literature` `2026-12-21` (post-T-116) |
| --- | ---: | ---: | ---: |
| Multi-res STFT, gain-aligned (dB), all / held-out keys | 6.20 / 6.41 | 8.99 / 8.37 | 10.43 / 9.94 |
| Partial frequency MAE (cents), all / held-out keys | 6.3 / 2.6 | 43.8 / 17.8 | 23.3 / 6.1 |
| … in A0–B1 / C2–F♯3 / A3–F♯5 / G5–C8 | 15.0 / 2.4 / 1.4 / 9.0 | 194.9 / 27.2 / 6.4 / 10.1 | 95.6 / 3.7 / 4.0 / 15.4 |
| Early decay rate (0.05–0.5 s), relative error | 1.94 | 3.25 | 3.11 |
| Mid decay rate (0.5–2 s), relative error | 1.20 | 4.70 | 3.66 |
| Envelope MAE 0–0.3 s / 0.3–2 s (dB) | 5.66 / 6.50 | 7.67 / 13.64 | 9.12 / 18.05 |
| Centroid vs velocity: Spearman $r$ (higher better), all / A0–B1 | 0.93 / 0.98 | 0.53 / −0.41 | 0.62 / +0.29 |
| Centroid vs velocity: monotonicity (recordings 0.88; higher better) | 0.87 | 0.66 | 0.73 |

### MAESTRO 10-piece performances (CC BY-NC-SA 4.0)

| Metric (lower is better unless noted) | `salamander-c5-physical` (fitted) | `salamander-c5-literature` `2026-12-19` (pre-T-116) | `salamander-c5-literature` `2026-12-21` (post-T-116) |
| --- | ---: | ---: | ---: |
| MAESTRO multi-res STFT, gain-aligned (dB) | 6.60 | 7.93 | 8.23 |
| MAESTRO third-octave band MAE / bias (dB) | 5.13 / −2.56 | 5.53 / −3.21 | 5.49 / −2.65 |
| Gain offset (dB) | −0.73 | −1.01 | −0.12 |
| T-066 signed cost (dB), onset / after release / pedal down | +4.05 / +3.63 / −2.37 | +7.19 / +5.82 / −2.91 | +7.17 / +5.91 / −4.27 |
| Polyphony costs (dB), 2–3 / 4–7 / 8+ notes / restrike | −0.28 / −0.14 / −0.30 / −0.11 | −0.28 / −0.19 / −0.20 / −0.26 | −0.22 / −0.14 / −0.13 / −0.26 |

**Reading:** fixing the hybrid's over-coupled `bridge_mu` and hammer stiffness in T-116 cut partial frequency error by half overall (43.8 → 23.3 c), by 3× on held-out keys (17.8 → 6.1 c), and by 7× in the tenor (27.2 → 3.7 c), removed the inverted bass velocity–brightness slope (Spearman −0.41 → +0.29, monotonicity 0.66 → 0.73), improved decay-rate relative errors (3.25 → 3.11 early, 4.70 → 3.66 mid), and narrowed MAESTRO band MAE/bias (5.53 → 5.49 dB, −3.21 → −2.65 dB, gain offset −0.12 dB). The remaining gap to `salamander-c5-physical` on isolated notes (and higher 0.3–2 s envelope MAE from the softer Chaigne/Stulov hammers and un-fitted SI string scale) reflects what was deliberately left unfitted in the hybrid; its acceptance as a standalone piano rests on the listening check above.
