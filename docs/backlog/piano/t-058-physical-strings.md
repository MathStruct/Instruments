---
title: "T-058 — Physical strings: Julia physical string, hammer and modal soundboard model and fit"
---
# T-058 — Physical strings: Julia physical string, hammer and modal soundboard model and fit

**Status:** done (2026-12-08; D0–D5 accepted by the maintainer; listening check pending) · **Area:** julia, piano (split in D0: Rust engine/format v7 and editor String scope are T-067 and T-068; T-059 folded into T-058/T-067 per D3 a) · **Depends on:** [[t-035-velocity-timbre|T-035]] (done), [[t-012-spike-soundboard-radiation-responses|T-012]] (done)

**Read for that:** [[piano-05-the-hammer|Piano 05]], [[piano-06-bridge-and-soundboard|Piano 06]], [[piano-07-unisons-and-coupled-strings|Piano 07]], [[piano-12-fitting-to-recordings|Piano 12]], [[piano-13-real-time-implementation|Piano 13]], [[piano-model-file|Piano model file]], [[t-010-pedals|T-010]] (D0, D4), [[t-012-spike-soundboard-radiation-responses|T-012]] (*What 3–5*, `t012_modal.csv`), [[t-035-velocity-timbre|T-035]] (*Outcome*, `t035_hammer.csv`), [[spec-001-physical-piano|Spec 001]], [[spec-003-piano-editor|Spec 003]] (*Edit → String*), [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[problem-log|Problem log]] (P-005, P-007), [[piano-notes|Piano notes]].

**Why:** today's piano (`model = "measured-modal"`, format v6) fits each partial as up to four independent decaying sinusoids (`prompt`, `slow`, `slow_partner`, `fast`) with measured per-layer excitations and per-mic complex gains. It reproduces Salamander closely (~2 dB), but it has no physical strings, no real hammer, and no soundboard radiation model: its soft pedal shifts strike velocity (T-010 D4) instead of striking fewer strings, C3's fast fundamental needs an ad-hoc fourth component (T-062 / P-007), and Spec 003's *String* scope has no strings to edit. Moving to `model = "physical"` replaces those measured per-partial tables with physical mechanisms — real unisons (1–3 strings per key), two polarisations, strike position $\beta = x_0/L$, nonlinear hammer felt $(m_H, K, p)$, and a coupled modal soundboard from T-012 (`t012_modal.csv`) — and unblocks the coupled hammer (T-059), phantom partials (T-060), and differentiable refinement / M5 validation (T-061).

The backlog row currently bundles three large pieces: (1) designing and fitting the physical model in Julia and verifying it matches Salamander closely enough to build on, (2) format v7 + the Rust physical engine + real una corda, and (3) the editor's *String* scope. Like T-007 → T-008/T-015 and T-012 → T-062/T-063, D0 proposes splitting them so the physics and fit quality are measured first before freezing format v7 and writing SIMD Rust kernels.

## What (under D0 a)

1. **The split (D0):** T-058 builds, fits, and evaluates the physical piano model in Julia (`training/src/PhysicalPiano.jl`, `training/scripts/t058_physical.jl`), without touching the shipped v6 plugin or model. Format v7 + Rust physical engine + real una corda move to **T-067**; the editor's *String* scope moves to **T-068**.
2. **Physical strings and bridge coupling (D1, D2):** 88 keys with per-key string count `n_strings` (1 / 2 / 3 following a Yamaha C5 grand), $Q = 2$ polarisations (vertical $V$, horizontal $H$), per-string unison detune $\Delta f_s$, inharmonicity $B$ and tuning from T-006/T-037, intrinsic string damping $\sigma_\text{int}(f) = a_0 + a_2 f^2$, damped rates from T-039, and passive bridge coupling connecting all active strings to the soundboard (giving Weinreich two-stage decay, unison beating, sympathetic resonance, and una corda coupling from one mechanism).
3. **Modal soundboard (D1):** start from T-012's 334-mode design (`training/results/salamander/t012_modal.csv`: 11 low resonances including 45.5, 84, 125.5, 295.5 Hz + statistical modes to 10 kHz). Low board modes couple passively two-way to the bridge (so C3's 130.5 Hz fundamental sees the 125.5 Hz board mode, P-007); all modes radiate to the two virtual mics with per-mic complex gains tuned against T-012's targets (a)/(b) (shape to 1 kHz, L/R ratio, ring decay).
4. **Hammer and velocity response (D3):** nonlinear Chaigne–Askenfelt felt $F(t) = K[\eta - y(x_0, t)]_+^p$ (optional Stulov hysteresis $\alpha$) coupled to the struck strings at strike position $\beta = x_0/L$ (spatial width $w_H/L$), with smooth per-key curves for $(m_H, K, p, \beta, w_H)$ and velocity-to-speed mapping $v_H(\text{vel})$ fitted to Salamander's 6 velocity layers (v1, v2, v4, v8, v12, v16, starting from T-035's $p \approx 3$, $\beta \approx 0.12$). Decide in D3 whether format v7 carries precomputed force pulses (keeping T-059 separate) or runs the coupled Newton hammer directly (avoiding pulse resampling/warping and folding T-059 into T-067).
5. **Real una corda:** striking a subset of a unison's strings (e.g. 2 of 3 on trichords, 1 of 2 on bichords, off-centre softer felt on monochords) so the unstruck string rings purely via bridge coupling, changing both loudness and prompt/aftersound balance.
6. **Interaction with attack & noises (D4):** check how much of T-063's parametric attack is already produced by the modal soundboard ring vs what stays as broadband hammer/case knock (avoiding double-counting the board ring), and confirm T-057's mechanical noises and pedal breath apply unchanged to the physical strings.
7. **Evaluation & listening:** compare the fitted Julia physical model side-by-side against Salamander recordings and the v6 measured model on all 30 sampled keys × 6 layers (per-partial envelope error, 0–0.3 s third-octave attack error, velocity level & tilt curves, C3 P-007 early fundamental decay, T-012 soundboard targets), record results in `training/results/salamander/t058_*` (CC BY 4.0, ADR-0007), write listening clips to `data/t058/` (never committed), and specify the exact format v7 tables for T-067.

Out of scope for T-058 (under D0 a): Rust engine, format v7 reader/writer changes, plugin/GUI changes, demo refresh (all in T-067 / T-068); phantom partials (T-060); full differentiable refinement across all 88 keys and MAESTRO validation (T-061). MAPS (`data/maps/`, CC-BY-NC-SA-2.0-FR) and MAESTRO (`CC-BY-NC-SA-4.0`) are never fitted for shipped parameters (ADR-0007).

## Decisions (accepted by the maintainer, 2026-12-08)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D0** | How to split T-058 | (a) **Three tasks: T-058 = Julia physical model, fit & evaluation (no Rust/plugin change); T-067 = format v7, Rust physical engine & real una corda; T-068 = editor inspector *String* scope**; (b) Two tasks: T-058 = Julia + format v7 + Rust engine + una corda end-to-end, T-067 = String scope; (c) One task as written | **(a)**: T-035 showed simple felt laws hit limits above C4 and T-012 showed $h_\text{rad}$ is underdetermined above 1 kHz. Validating the physics and measuring the gap vs v6 in Julia first keeps the shipped v6 plugin untouched until the physical equations and v7 tables are proven, and keeps each task reviewable |
| **D1** | Soundboard architecture | (a) **Modal soundboard directly (T-012's ~334 resonators): low modes (< 500 Hz) passively two-way coupled to the bridge, all modes radiating feed-forward to the two mics**; (b) Modal soundboard feed-forward only + T-056's resistive bridge (no reactive board feedback); (c) Partitioned FFT convolution first (T-017) with a rendered stereo IR `soundboard.ir` | **(a)**: 334 resonators take ~23 ns/sample on AVX-512 (~0.1 % core), add 0 samples latency, need no IR resampling across host rates, reuse the existing delta-form SIMD resonator bank, and passive two-way coupling on the low modes gives C3's fast fundamental (P-007) naturally. T-017 stays deferred for external measured IRs |
| **D2** | Unison & polarisation coupling | (a) **Full passive bridge coupling across $S \in \{1,2,3\}$ detuned strings × $Q = 2$ (V/H) polarisations**: intrinsic wire loss $\sigma_\text{int}$ per mode + shared passive bridge admittance $Y_0 + \sum_m Y_m(\omega)$ (Weinreich two-stage decay, beating, sympathetic resonance, and una corda emerge from one bridge); (b) Uncoupled strings with separate fitted fast/slow decays per polarisation + T-056's self-term-subtracted bridge for sympathetic only | **(a)**: real una corda depends on the unstruck string being excited through the bridge and shifting the symmetric/antisymmetric decay balance; (b) loses that physics and keeps fitted prompt/slow rates instead of deriving them |
| **D3** | Hammer in T-058 / T-067 vs T-059 | (a) **Coupled nonlinear hammer (Newton per sample during contact) in Julia *and* directly in Rust (T-067), removing `hammer.pulse` and folding T-059 into T-058/T-067**; (b) Coupled nonlinear hammer in Julia to fit $(m_H, K, p, \beta)$, exporting precomputed velocity-layer pulses `hammer.pulse[V, K', N]` for T-067 (keeping T-059 as a separate later task) | **(a)**: T-035 showed single-width pulses fail above C4 because treble reflections interact with the hammer during contact. Going straight to the Bank–Zambon–Fontana Newton solver (~50 lines, active only for 1–4 ms per strike) keeps format v7 100 % sample-rate independent (no pulse resampling at `activate`, no pulse-width time-warping interpolation across velocities) and avoids building and discarding `hammer.pulse`. Choose **(b)** if you prefer keeping T-059 strictly separate |
| **D4** | Format v7 coexistence with `measured-modal` (for T-067) | (a) **Format v7 supports both `model = "measured-modal"` and `model = "physical"`** so the shipped plugin stays on v6/measured until the physical model matches or beats it (e.g. after T-061), while both can be A/B-tested in Rust and on T-066 MAESTRO; (b) Format v7 is `model = "physical"` only, replacing the shipped model as soon as T-067 lands | **(a)** (to be confirmed after T-058's numbers): avoids any sound regression in the plugin while T-058/T-060/T-061 iterate on physical realism, and lets T-066 benchmark physical vs measured side-by-side in Rust |
| **D5** | Parametric attack (T-063) with the modal soundboard | (a) **Refit `[attack]` on the physical model's own residual** (so it supplies only the broadband hammer/case knock that strings + modal board don't make, without double-counting the board ring); (b) Keep T-063's existing `[attack]` unchanged; (c) Drop `[attack]` completely and rely on the modal board alone | **(a)**: T-012 showed the knock (contact + 5 ms) and treble attack are broadband non-string energy; refitting the residual avoids double-counting the ring while keeping treble realism |

## Done when (T-058 under D0 a)

- **Physics & unit tests (written first, in `training/test/physicalpiano.jl`):**
  - Passive energy conservation: coupled strings + modal bridge with zero excitation has strictly non-increasing mechanical energy over 2 s at 44.1, 48, and 96 kHz.
  - Two-stage decay and beating emerge on a 2- or 3-string detuned unison and on a 1-string key with V/H polarisations (verified against analytic Weinreich behaviour).
  - Real una corda: striking 2 of 3 strings excites the 3rd string solely via the bridge, lowers onset loudness, and increases the aftersound share relative to 3 of 3 strings.
  - Coupled nonlinear hammer: faster $v_H$ shortens contact duration and raises spectral centroid; treble strike shows wave-reflection interaction during contact; Newton solver converges within tolerance and recovers known $(m_H, K, p, \beta)$ on a synthetic note.
  - P-007 mechanism: placing a board mode near a string fundamental accelerates its early decay compared to a flat resistive bridge.
- **Fit & evaluation on Salamander** (30 sampled keys × 6 velocity layers v1, v2, v4, v8, v12, v16, both mics; CC BY 4.0 only, ADR-0007):
  - Fitted smooth per-key parameter tables (`n_strings`, `strike_pos`, `hammer_mass`, `felt_k`, `felt_p`, unison detune, V/H bridge couplings, intrinsic loss, tuned modal soundboard) saved in `training/results/salamander/t058_*.{csv,toml}` with plots.
  - Side-by-side comparison table on this page against Salamander recordings and v6 measured model: per-partial envelope error (0–0.3 s, 0.3–2 s, 2–6 s), 0–0.3 s third-octave attack error (weighted & unweighted), velocity level & spectral tilt across all 6 layers, T-012 soundboard targets (a)/(b), and C3 early fundamental decay.
  - Listening clips written to `data/t058/` (single notes A0/C2/C3/C4/C6 rec vs v6 vs physical, C4/C6 velocity sweeps, C4/A4 una corda on/off, pedalled chord/phrase).
- **Format v7 specification:** draft of the exact `model = "physical"` manifest fields, tensor shapes, and validation rules ready for T-067.
- **Gates:** Julia `Pkg.test()` green (and Rust gates unchanged/green); vault (`backlog.md`, `backlog-piano.md`, `status.md`) updated with T-067 and T-068 if D0 (a) is accepted.

## Outcome (2026-12-08)

### What was built
- **Physics core** (`training/src/PhysicalPiano.jl`, exported from `InstrumentsTraining`): unconditionally passive delta-form implicit trapezoidal integrator in velocity-scaled modal coordinates `(u, p)` (exact pole magnitude $|z| = e^{-h\sigma}$ via frequency-prewarped damping $d = (1 + \theta^2)\tanh(h\sigma)$ and frequency-compensated bridge coupling $\tilde\gamma = \gamma\sqrt{1+\theta^2}$), rank-1 scalar passive bridge $Y(i\omega) = Y_0 + \sum_{m \le M_c} \frac{i\omega \mu_m^2}{\Omega_{b,m}^2 - \omega^2 + 2i\sigma_{b,m}\omega}$ feeding T-012's 334-mode stereo soundboard, coupled nonlinear hammer with safeguarded Newton–Raphson (Chaigne–Askenfelt felt + Hunt–Crossley hysteresis, 1–3 Gauss–Seidel sweeps for simultaneous chords, 0-byte allocation `step_sample!`), real una corda (`una_corda_weights`, soft pedal latched at strike), continuous half-pedalling and sostenuto, sympathetic bridge coupling, and `fit_hammer_params` (Levenberg–Marquardt over onset spectra).
- **Fitting, evaluation & render pipeline** (`training/scripts/t058_physical.jl fit | eval | render`, `training/scripts/t058_plot.py`):
  - Stage 1: fits `VelocityLaw` + decoupled per-key nonlinear hammers across 30 sampled keys × 6 velocity layers (v1, v2, v4, v8, v12, v16) on a flat unit-gain bridge using coherent 3-component onset levels (`t038_partials.csv` + `t051_partials.csv`, CC BY 4.0 only, ADR-0007), smoothing $\log_{10} K - 3p$ across keys so stiffness and exponent stay decorrelated; unison detuning bounded to the Weinreich coupled regime so treble unisons do not decouple.
  - Stage 2–4: fits stereo modal soundboard radiation (334 modes from `t012_modal.csv`, 11 low modes `< 400 Hz` passively two-way coupled with P-007 mobility near 45.5 and 125.5 Hz, plus broadband continuum `direct_gain`), calibrates the smooth 7-knot Yamaha C5 string modal-mass curve, and polishes hammer + radiation. Total fit runtime: ~19 s on 4 threads.
  - Committed results (CC BY 4.0): `training/results/salamander/t058_params.toml`, `t058_keys.csv`, `t058_soundboard.csv`, `t058_eval.csv`, `t058_summary.md`, `t058_physical.png`.
- **Tests** (`training/test/physicalpiano.jl`, wired into `training/test/runtests.jl`): 9,983 assertions across 25 testsets (24 spec-driven testsets written independently from the spec by GLM-5.3 + 1 review regression testset), running in ~5.7 s.

### Evaluation against Salamander recordings and v6 (30 keys × 6 layers × 2 mics)

| Measure | v6 (measured) | Physical | Physical + knock (D5) |
| --- | ---: | ---: | ---: |
| Attack, weighted (dB) | 3.284 | 9.230 | 4.587 |
| Attack, unweighted (dB) | 3.454 | 8.538 | 5.241 |
| Tail, weighted (dB) | 4.633 | 10.808 | 8.929 |
| Tail, unweighted (dB) | 5.842 | 9.138 | 8.457 |
| Partials, 0–0.3 s (dB) | 3.158 | 7.593 | 6.984 |
| Partials, 0.3–2 s (dB) | 3.178 | 8.302 | 8.199 |
| Partials, 2–6 s (dB) | 3.066 | 7.286 | 7.286 |
| Level MAE (dB) | 3.305 | 4.717 | 4.377 |
| Tilt MAE vs v4 (dB/octave) | 1.255 | 1.367 | **1.207** |
| D#1 early fundamental decay (1/s), rec 3.983 | 3.187 | 0.736 | 1.098 |
| C3 early fundamental decay (1/s), rec 6.806 | 5.403 | 2.605 | 3.094 |

By register (*Attack weighted / Partials 0.3–2 s / Level MAE*, dB):

| Register | v6 | Physical | Physical + knock |
| --- | ---: | ---: | ---: |
| A0–B1 | 3.43 / 2.72 / 2.09 | 5.47 / 6.59 / 3.87 | 3.61 / 6.48 / 4.70 |
| C2–F#3 | 2.97 / 2.67 / 1.51 | 8.37 / 8.40 / 3.26 | 3.73 / 8.16 / 3.70 |
| A3–F#5 | 2.42 / 2.92 / 2.49 | 7.16 / 7.24 / 2.90 | 3.85 / 7.18 / **2.37** |
| G5–C8 | 4.12 / 3.97 / 5.82 | 13.37 / 9.93 / 7.61 | 6.26 / 9.90 / 6.29 |

Soundboard radiation vs T-012 targets (a)/(b) (RMS dB):

| Target | 100 Hz–1 kHz Mic 1 | 100 Hz–1 kHz Mic 2 | Full-band $H \times F_H$ Mic 1 | Full-band $H \times F_H$ Mic 2 | Full-band L/R |
| --- | ---: | ---: | ---: | ---: | ---: |
| (a) | 6.43 | 5.02 | 14.19 | 11.12 | 4.18 |
| (b) | 6.44 | 5.27 | 10.95 | 8.00 | 3.16 |

**Honest gap report (for T-067 and T-061):**
- **What already matches or beats v6:** Velocity-dependent spectral brightness (`1.21 dB/oct` with knock, `1.37 dB/oct` pure physical, vs v6's 6-layer lookup `1.26 dB/oct`) and middle-register level (`A3–F#5` `2.37 dB` vs v6 `2.49 dB`) emerge directly from the nonlinear hammer physics with zero velocity layers stored. Adding the refitted broadband knock (D5 a) halves the attack error (`9.23 → 4.59 dB`, treble `13.37 → 6.26 dB`), confirming the parametric knock stays essential alongside the modal soundboard. Coupling the 125.5 Hz board mode raises C3's early fundamental decay from uncoupled ~1.0 to 2.61 1/s (3.09 with knock), though still short of the recording's 6.81 1/s (board-mode saturation and antisymmetric tail takeover).
- **Where v6 still leads:** Individual-partial errors (`7.0–8.2 dB` vs v6 `3.2 dB`) and treble level/tail (`G5–C8` `6.29 / 9.90 dB`). This is expected before T-061: v6 has ~122k free per-partial/per-layer/per-mic parameters, whereas T-058's stage-1 physical model uses one shared scalar bridge and smooth per-key curves. Differentiable refinement of per-key bridge-point board mode couplings and per-partial radiation (T-061) is where that gap closes — confirming D4 (a) (keeping `measured-modal` alongside `physical` in format v7 so the plugin does not regress while T-067/T-060/T-061 mature).

### Listening clips (`data/t058/`, not committed)
39 stereo 32-bit float 48 kHz WAVs:
- Single notes `A0`, `C2`, `C3`, `C4`, `C6` at `v2`, `v8`, `v16`: `*_physical.wav` and `*_rec_v6_physical.wav` (recording → v6 → physical).
- Velocity sweeps: `C4_sweep_{recording,v6,physical}.wav`, `C6_sweep_{recording,v6,physical}.wav` (6 layers v1–v16).
- Real una corda: `C4_una_corda_off_on.wav`, `A4_una_corda_off_on.wav` (3/3 strings vs 2/3 strings + softer felt).
- Musical phrase: `pedalled_phrase.wav` (C-major arpeggio/chord with sustain pedal).

### Draft Format v7 specification (for T-067)
Format v7 keeps all v6 `model = "measured-modal"` tables valid (D4 a) and adds `model = "physical"` with zero sampled tables (100 % sample-rate independent, D3 a):
- **Manifest (`manifest.toml`)**: `format = "piano-modal"`, `format_version = 7`, `model = "physical"` (or `"measured-modal"`), `max_strings = 3`, `polarisations = 2`, `channels = 2`, `soundboard_modes = 334`, `coupled_soundboard_modes = 11`; `[velocity]` with `v_min`, `v_max`, `gamma`; `[bridge]` with `y0`, `direct_gain = [d1, d2]`; `[damper]` with `placeholder = false`; optional `[attack]` (refitted knock, D5 a) and `[noises]` (T-057); `[golden]` with events extended to kinds 1–5 (`note_on`, `note_off`, `sustain`, `soft`, `sostenuto`).
- **Physical tensors in `model.safetensors`** (K = 88, S = 3, Q = 2, P = 60, M = 334, C = 2; all invalid `s >= n_strings` or `p >= n_partials` exact 0.0):
  - `key.n_strings` `[K] u8` (1..3), `key.has_damper` `[K] u8` (0..1), `key.modal_mass_kg` `[K] f32` (> 0)
  - `key.hammer_mass_kg`, `key.felt_k`, `key.felt_p`, `key.felt_alpha`, `key.strike_pos`, `key.width_ratio`, `key.pol_angle`, `key.uc_felt_scale` — each `[K] f32`
  - `string.n_partials` `[K, S] u16` (1..P for valid strings, 0 for unused)
  - `partial.freq_hz`, `partial.sigma_int`, `partial.sigma_damped`, `partial.bridge_gamma` — each `[K, S, Q, P] f32`
  - `soundboard.freq_hz`, `soundboard.sigma`, `soundboard.bridge_mu` — each `[M] f32` (`bridge_mu[n_coupled+1:end] == 0`)
  - `soundboard.out_gain` `[C, M, 2] f32` (`out_re`, `out_im` per mic and board mode)
  - Optional `attack.*` (D5 refitted knock) and `noise.*` (T-057), plus `curve.*` documentation curves.
- **Validation**: reject `format_version != 7` naming the version; enforce all positivity/range/finiteness bounds (`felt_p > 1`, `strike_pos ∈ (0, 0.5)`, `sigma_damped >= sigma_int >= 0`, `bridge_mu[m] == 0` for `m > n_coupled`, `uc_felt_scale ∈ (0, 1]`, `y0 >= 0`, `v_max > v_min > 0`, `gamma > 0`).

### Review triage (GLM-5.3 via `vibe`, 2026-12-08)
Independent review of `PhysicalPiano.jl`, `t058_physical.jl`, `t058_plot.py`, and `physicalpiano.jl` using 5 live Julia probes (exact discrete energy identity verified to `8.7e-16` relative, 0-byte `step_sample!` allocations verified, 4-key simultaneous Gauss–Seidel bit-identical to 50-sweep fixed point, 200k-case Newton fuzz, and bit-identical `save_params`/`load_physical` round-trip):

| Point | Severity | Right? | Done |
| --- | --- | --- | --- |
| P1c/P1d: `bridge_mu[m] == 0` inside `1..n_coupled` (and `soundboard_from_t012(...; mu_scale=0.0)`) got nonzero FF drive while still summed in `mechanical_energy`, growing energy +9.5 % / +107.8 % | medium | yes (reproduced by failing test) | `mechanical_energy` sums only `feedback[j] > 0`; `soundboard_from_t012` sets `n_coupled = 0` when `mu_scale == 0`; regression tests kept |
| P2b: coupled high-frequency board modes attenuated output by `1/sqrt(1+θ²)` vs `board_transfer` (`-1.25 dB` at 8 kHz; `<= 0.005 dB` on shipped `< 500 Hz` modes) | low | yes (reproduced by failing test at 8 kHz) | `BoardBank` compensates coupled output gains `re/im` by `sqrt(1+θ²)` without altering passivity; regression test kept |
| P3a: `solve_hammer_force` accepted negative `A`/`B` or `NaN` `δ` | low | yes (reproduced by failing test) | added `ArgumentError` validation in `solve_hammer_force`; regression tests kept |
| P3b2: `converged` flag conservative when bracket width already `< tol` | note | yes | accept bracket convergence `(hi - lo) <= tol * max(1.0, F)` alongside residual check |
| P3d: `simulate_physical` silently dropped events with `sample <= 0` | minor | yes (reproduced by failing test) | `simulate_physical` throws `ArgumentError` if any event has `sample < 1`; regression test kept |
| P3d: `set_mode_state!` silent no-op on culled mode; `string_energies`/`hammer_state` throw `KeyError` on missing MIDI | note | yes | documented behavior; left as-is (standard Julia dict indexing / Nyquist-culled no-op) |
