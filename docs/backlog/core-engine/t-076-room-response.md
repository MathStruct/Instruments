---
title: "T-076 — Differentiable stereo room reverb"
---
# T-076 — Differentiable stereo room reverb

**Status:** done · **Scope:** julia, rust, dsp · **Depends on:** T-074 (T-017 for real-time convolution)

**Read for that:** [[piano-11-radiation-and-room|Piano radiation and room]], [[treble-review|Treble review]].

**What:** Prototype stereo convolution with calibrated room impulse responses in Julia. Use a short direct/early component and an energy-decaying late component. Start with differentiable wet gain and band-decay controls. Constrain decay times positive and keep the response causal. Measure the direct arrival, establish gain and delay conventions with T-077, and test on a dry source first. A measured full source-to-mic response can also serve as an end-to-end reference.

**Done when:** Check analytic or AD gradients against central differences on wet gain and decay. Verify identity bypass, stereo timing, energy decay per band and a held-out room response. Compare Julia and streamed Rust impulses across rates and block sizes, tail on note-off, added latency, peak callback time and zero audio-thread allocations. Publish level-matched dry/wet comparisons.

## Design (2026-12-12)

**Scope.** Offline in Julia, plus a Rust implementation that computes the same impulse response. The original streaming implementation used direct convolution. [[t-017-partitioned-convolution|T-017]] replaced it with a zero-latency partitioned convolver. Not wired into the piano or the plugin: the shipped models already contain the Salamander room ([[t-077-microphone-model|T-077]], *Embedded microphone colour*).

**Signal path.** One mono dry source $x$ feeds two channels:

$$y_c = m_c * x + w\,\frac{r_0}{r_\mathrm{ref}}\,\frac{\ell_c}{\lVert \ell \rVert} * x$$

- **Direct and early part** $m_c$: T-077's microphone model unchanged, with the room's low-order wall image sources as its `images` ($\rho_p$ per wall). The $r_0$ gauge and the 24-sample latency come from there.
- **Late part** $\ell_c$: decaying noise, time-aligned to the same gauge: sample $n$ of $\ell_c$ is at time $(n - 24)/f_s$ after the reference arrival.
- **Wet gain** $w \ge 0$ (raw $w = \operatorname{softplus}(u_w)$). $\lVert \ell \rVert^2$ is the mean over the two channels of $\sum_n \ell_c[n]^2$. The late energy per unit-impulse input is $(w r_0/r_\mathrm{ref})^2$. At $w = 0$, a neutral microphone scene is the identity bypass delayed by 24 samples.

**Wet distance gauge (2026-12-12).** $w$ is the reverberant-to-direct amplitude ratio at $r_\mathrm{ref} = 1$ m. Direct pressure falls as $1/r$ while the diffuse late energy is approximately position-independent in absolute units. A scene that normalises its nearest direct path at $r_0$ therefore multiplies the late amplitude by $r_0/r_\mathrm{ref}$. This scaling applies to fitting, scoring and the demo. Direct and image geometry retains T-077's $r_0/r$ factor. The Julia and Rust 1 m defaults and golden impulses retain their original numerical values.

**Source high-pass (2026-12-12).** The dry-source definition applies a fixed 20 Hz LR4 high-pass to both the calibration reference and model response. It uses two cascaded RBJ Butterworth biquads, $Q = 1/\sqrt{2}$, in `Float64`. The source filter precedes octave analysis for fitting and scoring. The listening demo uses the same filter on the dry feed. The late renderer and golden impulse fixture retain their original unconditioned signal path.

**Early images (2026-12-12).** T-077 receives the six first-order wall images and eighteen second-order images. Twelve reflect across two different axes and six hit both walls of one axis. Their broadband pressure coefficients are products of the two relevant wall amplitudes. The six wall amplitudes remain the only early fit parameters. The model-side driver constructs the images independently of the reference tiling. The six wall amplitudes are fitted in a separate time-domain stage and fixed for the diffuse fit.

**Late-onset bound (2026-12-12).** The diffuse tail can overlap sparse second-order arrivals. The late onset is bounded by the end of the first-order window on A (24.811 ms after the reference arrival). The six wall amplitudes are fitted first and then held fixed, so the late fit cannot trade against the reflection gains. The production wall fit retains the second-order window (52.643 ms on A). With the same first-order onset bound, both candidate wall windows reached 42 of 48 on A and their worst C50 errors differed by 0.020 dB.

**Late part.**

$$\ell_c[n] = \sum_{b=1}^{8} g_b\, e_b(t_n)\, (F_b * \nu_c)[n], \qquad e_b(t) = \phi(t - t_0)\,10^{-3 (t - t_0)/T_b}$$

- **Noise** $\nu_c$: splitmix64 seeded with `seed + c` ($c$ = 0, 1), uniform $u = (x \gg 11)\,2^{-53}$, $\nu = \sqrt 3\,(2u - 1)$. Identical bits in Julia and Rust; the two channels are decorrelated.
- **Bands** $F_b$: Linkwitz–Riley 4th-order crossovers (two cascaded Butterworth biquads, $Q = 1/\sqrt 2$) at 88, 177, 354, 707, 1414, 2828, 5657 Hz (octave centres 63 Hz … 8 kHz), band $b$ = the high-passes at all crossovers below it ($f_1 … f_{b-1}$) · low-pass at $f_b$ · the LR4 allpasses of all crossovers above $f_b$ (a crossover tree), so the bands sum to an allpass (flat magnitude). RBJ coefficients, `f64`, applied to the whole noise sequence once (not differentiated).
- **Decay** $T_b = 0.05\,\text{s} + \operatorname{softplus}(u_b)$, the band's 60 dB decay time: positive by construction.
- **Band level** $g_b = 10^{L_b/20}$, $L_b = 12\tanh(v_b)$ dB, with the 1 kHz band (707–1414 Hz) fixed at 0 dB: the gauge, since $\lVert\ell\rVert$ removes the overall level.
- **Onset** $t_0 = \operatorname{softplus}(u_0)$ after the reference arrival, faded in by $\phi(\tau) = \sin^2(\pi \tau / 2\tau_f)$ on $0 \le \tau \le \tau_f$ ($\tau_f = 10$ ms), 0 before and 1 after: $C^1$ in $t_0$, and causal.
- **Length** $N = 24 + \lceil (t_0 + \tau_f + 1.2 \max_b T_b) f_s \rceil$ (−72 dB at the end of the slowest band). During a fit the length is fixed by the caller.

**Reference.** No measured room response exists for the Salamander hall. The reference is an **independent shoebox image-source renderer** (Allen–Berkley) in Julia: a 9 × 7 × 4.5 m room, per-wall octave-band reflection coefficients, images up to 1.5 × the slowest band's $T_{60}$, each image added as a fractional-delay impulse into per-band buffers, which are then band-filtered and summed. It shares no code with the late model except the crossover filters. Its band decay times are measured from it (Schroeder), not assumed from Sabine.

**Calibration.** Use spaced pairs as in T-077. Fit on A only: first estimate wall amplitudes from the time-domain image responses with known positions, then fit $w$, $t_0$, $T_b$, $L_b$ and optional fade on the band-wise Schroeder curves down to −50 dB. Use Enzyme forward mode for both fits. Scoring uses each pair's own geometry and reference distance.

**Code.** Julia `InstrumentsTraining.RoomModel` (`training/src/RoomModel.jl`, tests `training/test/roommodel.jl`), reference renderer and driver `training/scripts/t076_room.jl calibrate | golden | demo`. Rust `instruments_dsp::room` (`crates/dsp/src/room.rs`): `LateParams` → `LateResponse::compute_at_distance(&params, rate, r0)` (off the audio thread, allocates, finite $r_0 \geq 0.05$ m). `compute(&params, rate)` uses 1 m. `RoomStage::prepare(rate, max_block, max_delay_s, max_late_len)` = a `MicStage` plus the [[t-017-partitioned-convolution|T-017]] convolver; `set_response(&MicCoeffs, &LateResponse)` copies without allocating; `process(input, left, right)`; `tail_samples()`.

**Extension options (2026-12-12).** Each option defaults off. The baseline uses 24 broadband images and a 10 ms late fade.

- Third order adds 38 model-side images for a total of 62. The pressure amplitude multiplies the coefficient of every wall hit, including repeated hits.
- Octave walls fit eight pressure logits per wall. The direct path keeps the T-077 stage. Each octave filters its images-only response with the LR4 tree, and the sum becomes an offline stereo FIR with the T-077 gauge and latency. It retains 250 ms of settling after the last fractional-delay kernel. Rust sums these taps into the same preallocated convolver kernel as the late response. The early fit compares octave time-domain responses and excludes the fixed direct contribution. It still uses the 52.643 ms A wall window.
- Fitted fade appends $u_f$ to the 17 raw parameters and uses $\tau_f = 0.002\,\mathrm{s} + \operatorname{softplus}(u_f)$. The fade shape and length rule use this duration. The 17-coordinate layout keeps the original fixed fade.

**Selection (2026-12-12).** Fit each of the eight option combinations on A with the same first-order late-onset bound. C informed the distance gauge, so B and C now rank the models by fewest failures across both placements. Break ties by the smaller maximum C50 error across B and C. D was introduced as the held-out pair at midpoint (6.6, 2.1, 1.63) m, heading −0.75 rad, and 36 cm spacing. Each capsule is at least 1 m from every A, B and C capsule. Its reference distance is 3.315 m, compared with A at 2.132 m and B at 2.179 m. Only the selected model is scored on D, after selection is frozen.

**Octave wall regularisation (2026-12-12).** Fit each candidate's six broadband wall logits on A first. Initialise its 48 octave logits at those broadband values and append residuals $\sqrt{\lambda}(u_{w,b} - u_w)$ with $\lambda = 0.0035$. The octave fit has an 80-iteration ceiling. This was the smallest tested ridge that converged on A for both image orders and both step sizes, with every logit stable to $10^{-3}$. Its contribution is 2.2% and 4.3% of the data residual energy for orders two and three. The penalty is fixed across all octave candidates before their B+C scores are available. D was scored in the distance-gauge step (37/48), so scoring the new winner on D is a second look. B+C still determines the ranking.

**Checks and thresholds.**
- Gradients of a loss with respect to $u_w$, $u_b$, $v_b$, $u_0$ agree with central differences to relative 1e-4.
- Identity bypass: neutral scene, $w = 0$ → input delayed by exactly 24 samples, in both languages.
- Stereo timing: with the late part on, each channel's direct arrival and level are still T-077's (error ≤ 0.05 samples, 0.1 dB); late onset at $t_0$ in both channels; inter-channel correlation of the late part ≤ 0.1.
- Energy decay per band: $T_{60}$ measured from each band of $\ell$ (Schroeder, −5 to −35 dB) within 5 % of $T_b$, at 44.1, 48 and 96 kHz; late energy equals $(w r_0/r_\mathrm{ref})^2$ to 1e-9.
- Held-out placement D: band $T_{60}$ error ≤ 10 %, band-wise early-to-late energy ratio ($C_{50}$) error ≤ 1 dB, Schroeder-curve RMS error ≤ 1.5 dB per band.
- Rust: impulse parity with the Julia golden file to 1e-5 at 44.1, 48, 96 kHz and blocks 1, 64, 1000; output exactly zero after `tail_samples()` once the input stops (tail on note-off); added latency 24 samples; no allocation in `process` or `set_response`; peak callback time for 128-sample blocks measured and recorded.
- Dry/wet comparison: a piano demo excerpt through the room at two wet gains, loudness-matched (RMS over the excerpt) to its dry version, in `data/t076/`.

## Result (2026-12-12)

`InstrumentsTraining.RoomModel` implements the octave decays and energy gauge. The `t076_room.jl` driver fits against an independent Allen–Berkley shoebox and writes full scoring tables in `training/results/t076/`. Its listening demo uses the supplied ballad benchmark as a mono source and writes level-matched stereo clips to `data/t076/`.

The original `instruments_dsp::room` streamed the microphone stage and a preallocated direct-form late convolver. Julia/Rust impulse parity is within $9.313 \times 10^{-10}$ across the specified rates and blocks. Local Julia and Rust suites pass. At 48 kHz with 128-sample blocks, the 1.50 s decay prototype took about 109 µs per input sample and peaked at 18.233 ms per callback in the run alongside the workspace suites. See [[t-017-partitioned-convolution|T-017]] for the subsequent real-time implementation.

**Fit diagnosis.** A nearly singular 125 Hz level made the original optimiser scale down every update. The bounded damped step resolves the other coordinates after a bound becomes active. In the unconditioned reference, about 96% of the lowest branch's energy was below 2 Hz. Isolated synthesis bands mostly returned to their corresponding analysis bands, but 63 Hz leakage supplied about 83% of the original fit's incoherent late energy in the 125 Hz analysis band. Substituting the exact first 80 ms of the reference in a scratch refit raised the A clarity pass count from 6 to 11 of 16, implicating early arrivals beyond first order.

**Calibration history.** Each placement has 16 checks per metric. The limits remain T60 ≤ 10%, C50 ≤ 1 dB and Schroeder curve RMS ≤ 1.5 dB. The initial and bounded-solver runs used the unconditioned reference and first-order images. The remaining rows use the 20 Hz reference and all 24 early images.

**Placement A (fitted)**

| Run | T60 passes | Worst T60 | C50 passes | Worst C50 | Curve passes | Worst curve RMS | Total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Initial calibration | 11/16 | 16.229% | 1/16 | 9.041 dB | 0/16 | 4.180 dB | 12/48 |
| Bounded solver | 13/16 | 21.541% | 6/16 | 8.278 dB | 10/16 | 5.908 dB | 29/48 |
| 20 Hz source, second-order images and onset bound | 14/16 | 14.324% | 6/16 | 4.697 dB | 11/16 | 2.209 dB | 31/48 |
| First-order onset bound | 16/16 | 9.569% | 11/16 | 2.551 dB | 15/16 | 1.704 dB | 42/48 |

**Placement B (held out)**

| Run | T60 passes | Worst T60 | C50 passes | Worst C50 | Curve passes | Worst curve RMS | Total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Initial calibration | 12/16 | 22.635% | 2/16 | 9.001 dB | 0/16 | 4.793 dB | 14/48 |
| Bounded solver | 11/16 | 14.759% | 5/16 | 9.412 dB | 6/16 | 6.034 dB | 22/48 |
| 20 Hz source, second-order images and onset bound | 12/16 | 13.342% | 7/16 | 5.842 dB | 8/16 | 2.905 dB | 27/48 |
| First-order onset bound | 15/16 | 16.576% | 7/16 | 4.021 dB | 13/16 | 2.255 dB | 35/48 |

Before extension selection, the two early wall windows tied on A at 42 of 48 under the same first-order late-onset bound. The production calibration retains the 52.643 ms wall-fit window and fits the late onset at 24.811 ms. This permits overlap with the second-order paths after the wall amplitudes are fixed. On B, 15 of 16 T60 and 13 of 16 curve checks pass. The largest remaining C50 error is 4.021 dB at left 125 Hz, and the sole T60 miss is 16.576% at right 1 kHz. Those values describe the fixed-fade broadband baseline.

| Existing release timing at 48 kHz, block 128 | IR samples | Mean ns/sample | Peak callback |
| --- | ---: | ---: | ---: |
| Long, max T60 1.50 s | 88,584 | 108,788.9 | 18.233 ms |
| Short, max T60 0.25 s | 16,584 | 18,747.2 | 4.690 ms |

These are the existing direct-form DSP benchmark measurements with two early reflections, taken on the Ryzen 7 7800X3D during the workspace checks. The expanded calibration scene is exercised in Julia and the demo. The benchmark and late renderers retain the same implementation.

**Reviews (GLM-5.3).** Model and Rust stage: 4 findings. F1, Rust rejected raw values of −∞ that Julia accepts (onset 0, decay floor, level −12 dB): right, fixed with a test (`negative_infinite_raw_parameters_select_their_bounds`). F2/F3, Rust rejects +∞/NaN and a zero-energy response where Julia silently renders: right, accepted (Rust is the stricter side; unreachable from a fit). F4, `bypass_reset_and_finite_tail` cannot catch an over-long tail (only the golden test pins `tail_samples`): right, noted. Calibration driver: no defects; B is held out, the reference shares only the crossover filters and the Schroeder measurement with the model, the scores reproduce from the CSVs. Its one finding (the calibration test file not run by the gate) came from a stale copy given to the reviewer: false.

### Initial extension selection, before the distance gauge (2026-12-12)

| Order | Walls | Fade | A passes | B passes | A worst T60 / C50 / curve | B worst T60 / C50 / curve |
| ---: | --- | --- | ---: | ---: | --- | --- |
| 2 | Octave | Fitted | 42/48 | 42/48 | 8.970% / 2.108 dB / 1.994 dB | 16.752% / 3.132 dB / 2.067 dB |
| 3 | Octave | Fixed | 43/48 | 41/48 | 8.172% / 1.654 dB / 2.129 dB | 17.282% / 2.075 dB / 1.582 dB |
| 3 | Octave | Fitted | 43/48 | 41/48 | 8.171% / 1.649 dB / 2.124 dB | 17.292% / 2.084 dB / 1.581 dB |
| 2 | Octave | Fixed | 42/48 | 41/48 | 8.973% / 2.120 dB / 1.924 dB | 16.987% / 3.043 dB / 2.107 dB |
| 3 | Broadband | Fitted | 42/48 | 41/48 | 9.408% / 3.123 dB / 1.399 dB | 16.703% / 3.717 dB / 1.919 dB |
| 3 | Broadband | Fixed | 42/48 | 40/48 | 9.437% / 2.786 dB / 1.490 dB | 16.674% / 3.417 dB / 1.930 dB |
| 2 | Broadband | Fitted | 38/48 | 39/48 | 9.515% / 2.683 dB / 1.675 dB | 16.556% / 4.071 dB / 2.132 dB |
| 2 | Broadband | Fixed | 42/48 | 35/48 | 9.569% / 2.551 dB / 1.704 dB | 16.576% / 4.021 dB / 2.255 dB |

The second-order model with octave walls and a fitted fade won on B with 42 of 48 passes. Its onset is 25.769 ms and its fade is 2.00016 ms, close to the fitted parameter's lower bound. Only that model was rendered for C. C had no influence on fitting or selection. The complete ranking and band/channel tables are in `training/results/t076/selection.csv`, `scores_A.csv`, `scores.csv` and `scores_C.csv`.

| Placement | T60 passes | Worst T60 | C50 passes | Worst C50 | Curve passes | Worst curve RMS | Total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| A (fit) | 16/16 | 8.970% | 11/16 | 2.108 dB | 15/16 | 1.994 dB | 42/48 |
| B (selection) | 15/16 | 16.752% | 12/16 | 3.132 dB | 15/16 | 2.067 dB | 42/48 |
| C (fresh held out) | 14/16 | 21.144% | 0/16 | 5.341 dB | 0/16 | 3.945 dB | 14/48 |

The original golden fixture is byte-identical. The extension golden stores complete and images-only responses for all three options enabled at 44.1, 48 and 96 kHz. Maximum sampled Julia/Rust extension error was $2.879 \times 10^{-8}$.

### Initial selected fit streaming cost

Release Rust at 48 kHz, stereo, 128-sample blocks and 300 timed callbacks per case (Ryzen 7 7800X3D). The A geometry's octave reflection FIR has 14,527 frames. The late IR has 112,658 frames. An earlier first reflection extends the merged dot product by 1,093 taps. The callback interval is 2.667 ms.

| Case | Convolution taps | Mean ns/sample | Peak callback |
| --- | ---: | ---: | ---: |
| Selected A fit | 112,490 | 67,821.6 | 8.895 ms |
| Same direct path and late IR | 111,397 | 66,888.3 | 8.656 ms |

Run the driver with `rust-setup` to export the chosen scene for the `room_cost` example. The selected demo WAVs contain the rebuilt octave reflections and fitted fade.

### Distance-gauge selection (2026-12-12)

The same eight options fit A only. C joined B for ranking after motivating the gauge change. All per-placement worst errors for all eight options are in `training/results/t076/selection.csv`.

| Order | Walls | Fade | A passes | B passes | C passes | B+C passes | Worst B/C C50 |
| ---: | --- | --- | ---: | ---: | ---: | ---: | ---: |
| 2 | Octave | Fitted | 42/48 | 40/48 | 38/48 | 78/96 | 3.291 dB |
| 3 | Octave | Fixed | 43/48 | 42/48 | 35/48 | 77/96 | 2.235 dB |
| 3 | Octave | Fitted | 43/48 | 41/48 | 36/48 | 77/96 | 2.447 dB |
| 3 | Broadband | Fitted | 42/48 | 40/48 | 36/48 | 76/96 | 4.090 dB |
| 3 | Broadband | Fixed | 42/48 | 39/48 | 32/48 | 71/96 | 3.879 dB |
| 2 | Octave | Fixed | 42/48 | 37/48 | 33/48 | 70/96 | 3.201 dB |
| 2 | Broadband | Fitted | 38/48 | 36/48 | 33/48 | 69/96 | 4.199 dB |
| 2 | Broadband | Fixed | 42/48 | 33/48 | 28/48 | 61/96 | 4.156 dB |

Second-order images, octave wall amplitudes and a fitted fade still win, with 78/96 combined passes. The fit has $w=0.33693$ at 1 m, a 25.769 ms onset and a 2.00016 ms fade. On the same configuration, the C pass count rises from 14 to 38 and the worst C50 error falls from 5.341 to 1.917 dB. B changes from 42 to 40 passes. D was rendered and scored only for the frozen selection. D had no influence on fitting or selection.

| Placement | T60 passes | Worst T60 | C50 passes | Worst C50 | Curve passes | Worst curve RMS | Total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| A (fit) | 16/16 | 8.970% | 11/16 | 2.108 dB | 15/16 | 1.994 dB | 42/48 |
| B (selection) | 15/16 | 16.776% | 10/16 | 3.291 dB | 15/16 | 2.174 dB | 40/48 |
| C (selection) | 13/16 | 16.131% | 12/16 | 1.917 dB | 13/16 | 2.260 dB | 38/48 |
| D (fresh held out) | 15/16 | 11.466% | 9/16 | 3.792 dB | 13/16 | 1.805 dB | 37/48 |

The per-band tables are `scores_A.csv`, `scores.csv` (B), `scores_C.csv` and `scores_D.csv`. Both 1 m golden fixtures were reproduced byte-for-byte, and the distance tests cover exact doubling and non-unit energy.

### Distance-gauged Rust cost

At 48 kHz, stereo and 128 samples per callback, the selected 2.1322 m A fit has 112,658 late frames and 14,527 reflection FIR frames. The release benchmark measured 300 callbacks per case on the Ryzen 7 7800X3D.

| Case | Convolution taps | Mean ns/sample | Peak callback |
| --- | ---: | ---: | ---: |
| Selected A fit | 112,490 | 67,609.5 | 8.881 ms |
| Same direct path and late IR | 111,397 | 66,914.4 | 8.909 ms |

The benchmark uses A's exported distance. The regenerated demo uses the same scene gauge and its two 1 m wet gains of 0.25 and 0.65.

### Identifiable octave wall selection (2026-12-12)

On A, the old octave fits had 8 and 11 logits at the order-two and order-three iteration travel limits. The broadband-centred ridge reduces the local $J^\mathsf{T}J$ condition numbers from $3.14 \times 10^{11}$ and $9.18 \times 10^{11}$ to 5.99 and 9.18 for the penalised system. Doubling the new iteration ceiling leaves the logits identical. Halving the allowed step changes them by at most $8.17 \times 10^{-6}$. The matched synthetic case recovers the shared amplitude 0.62 to within $10^{-5}$ in all 48 coordinates.

| Order | Walls | Fade | A passes | B passes | C passes | B+C passes | Worst B/C C50 |
| ---: | --- | --- | ---: | ---: | ---: | ---: | ---: |
| 3 | Octave | Fixed | 41/48 | 43/48 | 35/48 | 78/96 | 2.594 dB |
| 3 | Octave | Fitted | 40/48 | 42/48 | 35/48 | 77/96 | 3.009 dB |
| 3 | Broadband | Fitted | 42/48 | 40/48 | 36/48 | 76/96 | 4.090 dB |
| 2 | Octave | Fitted | 41/48 | 37/48 | 35/48 | 72/96 | 3.443 dB |
| 3 | Broadband | Fixed | 42/48 | 39/48 | 32/48 | 71/96 | 3.879 dB |
| 2 | Broadband | Fitted | 38/48 | 36/48 | 33/48 | 69/96 | 4.199 dB |
| 2 | Octave | Fixed | 40/48 | 36/48 | 30/48 | 66/96 | 3.347 dB |
| 2 | Broadband | Fixed | 42/48 | 33/48 | 28/48 | 61/96 | 4.156 dB |

B+C now chooses third-order images, regularised octave walls and a fixed 10 ms fade with 78/96 passes. The distance-gauge winner also had 78/96 under its old fit. Its option set now gets 72/96 with the ridge. D's first score was 37/48 in the distance-gauge step. The new winner's 40/48 is a second look at D. D was excluded from both fitting and ranking.

| Placement | T60 passes | Worst T60 | C50 passes | Worst C50 | Curve passes | Worst curve RMS | Total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| A (fit) | 16/16 | 8.366% | 11/16 | 1.933 dB | 14/16 | 2.052 dB | 41/48 |
| B (selection) | 15/16 | 17.280% | 13/16 | 2.594 dB | 15/16 | 1.722 dB | 43/48 |
| C (selection) | 13/16 | 15.653% | 9/16 | 1.783 dB | 13/16 | 1.915 dB | 35/48 |
| D (second look) | 15/16 | 11.563% | 11/16 | 2.762 dB | 14/16 | 1.661 dB | 40/48 |
| E (final holdout) | 14/16 | 19.281% | 4/16 | 3.308 dB | 12/16 | 2.081 dB | 30/48 |

E failed final acceptance with 30 of 48 limits met. The pair was declared before its sole scoring run at midpoint (7.7, 0.65, 2.15) m and heading 1.65 rad, and the saved fit, configuration and limits remained fixed after scoring. Its reference distance is 4.890 m. The per-band outcome is in `training/results/t076/scores_E.csv`.

The full eight-way results and band/channel tables are in `training/results/t076/`. The demo uses the new selection. The streaming cost tables above describe their respective earlier fits.

## Open

T-076 remains in progress. D's second look misses 1 T60, 5 C50 and 2 decay-curve limits. These results leave transfer of early-to-late balance and decay shape open. [[t-017-partitioned-convolution|T-017]] covers real-time convolution.

**Cost of the selected configuration** (third-order images, regularised octave walls, 10 ms fade; `t076_room.jl rust-setup` → `room_cost`, 48 kHz, block 128, 300 callbacks, Ryzen 7 7800X3D, idle machine): 113,251 late frames and 15,699 reflection FIR frames, 113,083 convolution taps, 67.9 µs per input sample, 8.881 ms peak callback (budget 2.667 ms). Without the reflection FIR: 67.2 µs, 8.740 ms. These are the direct-form timings. See [[t-017-partitioned-convolution|T-017]] for the partitioned timings.

**Review of the extensions (GLM-5.3).** F1, 8 of 48 octave wall logits at the optimiser's step bound (unidentifiable): right, fixed by the broadband-centred ridge above, with a stationarity test. F2, three default-pin assertions compare a call with itself: right, kept as regression pins. F3, new files untracked: right, added at commit.

## Conclusion (2026-12-12)

Closed by the maintainer's decision after the fresh holdout E (declared before its only run, nothing changed after): **30 of 48** limits (T60 14/16, C50 4/16, curve 12/16). The model carries decay times and decay-curve shape to new positions; it does not carry the **early-to-late balance** (C50, errors up to 3.3 dB, worst near a wall) — the first 50 ms depend on the placement in more detail than 62 image paths with octave walls and one diffuse tail capture. For a real room the early part would be fitted per placement (or measured), with the late part shared. The model is usable as the room for listening renders and the products ([[t-078-room-in-the-products|T-078]]); an SSM late part is planned in [[t-079-ssm-reverb|T-079]]; real-time convolution is T-017.
