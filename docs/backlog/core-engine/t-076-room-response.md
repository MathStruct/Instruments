---
title: "T-076 — Differentiable stereo room reverb"
---
# T-076 — Differentiable stereo room reverb

**Status:** in progress · **Scope:** julia, rust, dsp · **Depends on:** T-074 (T-017 for real-time convolution)

**Read for that:** [[piano-11-radiation-and-room|Piano radiation and room]], [[treble-review|Treble review]].

**What:** Prototype stereo convolution with calibrated room impulse responses in Julia. Use a short direct/early component and an energy-decaying late component. Start with differentiable wet gain and band-decay controls. Constrain decay times positive and keep the response causal. Measure the direct arrival, establish gain and delay conventions with T-077, and test on a dry source first. A measured full source-to-mic response can also serve as an end-to-end reference.

**Done when:** Check analytic or AD gradients against central differences on wet gain and decay. Verify identity bypass, stereo timing, energy decay per band and a held-out room response. Compare Julia and streamed Rust impulses across rates and block sizes, tail on note-off, added latency, peak callback time and zero audio-thread allocations. Publish level-matched dry/wet comparisons.

## Design (2026-12-12)

**Scope.** Offline in Julia, plus a Rust implementation that computes the same impulse response and streams it with a direct-form convolver: correct, allocation-free and measured, but not real-time viable for long tails. [[backlog|T-017]] replaces the convolver later without changing the response. Not wired into the piano or the plugin: the shipped models already contain the Salamander room ([[t-077-microphone-model|T-077]], *Embedded microphone colour*).

**Signal path.** One mono dry source $x$ feeds two channels:

$$y_c = m_c * x + w\,\frac{\ell_c}{\lVert \ell \rVert} * x$$

- **Direct and early part** $m_c$: T-077's microphone model unchanged, with the room's low-order wall image sources as its `images` ($\rho_p$ per wall). The $r_0$ gauge and the 24-sample latency come from there.
- **Late part** $\ell_c$: decaying noise, time-aligned to the same gauge: sample $n$ of $\ell_c$ is at time $(n - 24)/f_s$ after the reference arrival.
- **Wet gain** $w \ge 0$ (raw $w = \operatorname{softplus}(u_w)$). $\lVert \ell \rVert^2$ is the mean over the two channels of $\sum_n \ell_c[n]^2$, so the late part's energy is $w^2$ at every rate and decay setting: $w$ is the reverberant-to-direct energy ratio of a unit direct path, and cannot trade off against the decay times. $w = 0$ with a neutral microphone scene is the identity bypass (the input delayed by 24 samples).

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

**Calibration.** Two source–mic placements in the reference room (spaced pair, as in T-077). Fit on placement A: the six wall amplitudes $\rho$ from the direct path and the first- and second-order image responses (time-domain error before $t_0$, positions known), then $w$, $t_0$, $T_b$, $L_b$ on the band-wise Schroeder curves (dB, down to −50 dB, both channels). Placement B is held out: it gets placement A's late parameters and its own geometry. Enzyme forward mode, as in T-077.

**Code.** Julia `InstrumentsTraining.RoomModel` (`training/src/RoomModel.jl`, tests `training/test/roommodel.jl`), reference renderer and driver `training/scripts/t076_room.jl calibrate | golden | demo`. Rust `instruments_dsp::room` (`crates/dsp/src/room.rs`): `LateParams` → `LateResponse::compute(&params, rate)` (off the audio thread, allocates), `RoomStage::prepare(rate, max_block, max_delay_s, max_late_len)` = a `MicStage` plus a direct-form convolver that skips the leading zeros of $\ell$; `set_response(&MicCoeffs, &LateResponse)` copies without allocating; `process(input, left, right)`; `tail_samples()`.

**Checks and thresholds.**
- Gradients of a loss with respect to $u_w$, $u_b$, $v_b$, $u_0$ agree with central differences to relative 1e-4.
- Identity bypass: neutral scene, $w = 0$ → input delayed by exactly 24 samples, in both languages.
- Stereo timing: with the late part on, each channel's direct arrival and level are still T-077's (error ≤ 0.05 samples, 0.1 dB); late onset at $t_0$ in both channels; inter-channel correlation of the late part ≤ 0.1.
- Energy decay per band: $T_{60}$ measured from each band of $\ell$ (Schroeder, −5 to −35 dB) within 5 % of $T_b$, at 44.1, 48 and 96 kHz; late energy equals $w^2$ to 1e-9.
- Held-out placement B: band $T_{60}$ error ≤ 10 %, band-wise early-to-late energy ratio ($C_{50}$) error ≤ 1 dB, Schroeder-curve RMS error ≤ 1.5 dB per band.
- Rust: impulse parity with the Julia golden file to 1e-5 at 44.1, 48, 96 kHz and blocks 1, 64, 1000; output exactly zero after `tail_samples()` once the input stops (tail on note-off); added latency 24 samples; no allocation in `process` or `set_response`; peak callback time for 128-sample blocks measured and recorded.
- Dry/wet comparison: a piano demo excerpt through the room at two wet gains, loudness-matched (RMS over the excerpt) to its dry version, in `data/t076/`.

## Result (2026-12-12)

`InstrumentsTraining.RoomModel` implements the octave decays and energy gauge. The `t076_room.jl` driver fits against an independent Allen–Berkley shoebox and writes full scoring tables in `training/results/t076/`. Its listening demo uses the supplied ballad benchmark as a mono source and writes level-matched stereo clips to `data/t076/`.

`instruments_dsp::room` streams the unchanged microphone stage and a preallocated direct-form late convolver. Julia/Rust impulse parity is within $9.313 \times 10^{-10}$ across the specified rates and blocks. Local Julia and Rust suites pass. At 48 kHz with 128-sample blocks, the 1.50 s decay prototype took about 109 µs per input sample and peaked at 18.233 ms per callback in the run alongside the workspace suites. [[backlog|T-017]] remains the real-time convolution task.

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

The two early wall windows tied on A at 42 of 48 under the same first-order late-onset bound. The production calibration retains the 52.643 ms wall-fit window and fits the late onset at 24.811 ms. This permits overlap with the second-order paths after the wall amplitudes are fixed. On B, 15 of 16 T60 and 13 of 16 curve checks pass. The largest remaining C50 error is 4.021 dB at left 125 Hz, and the sole T60 miss is 16.576% at right 1 kHz. T-076 remains in progress. Detailed channel and band rows are in `training/results/t076/scores_A.csv` and `training/results/t076/scores.csv`.

| Existing release timing at 48 kHz, block 128 | IR samples | Mean ns/sample | Peak callback |
| --- | ---: | ---: | ---: |
| Long, max T60 1.50 s | 88,584 | 108,788.9 | 18.233 ms |
| Short, max T60 0.25 s | 16,584 | 18,747.2 | 4.690 ms |

These are the existing direct-form DSP benchmark measurements with two early reflections, taken on the Ryzen 7 7800X3D during the workspace checks. The expanded calibration scene is exercised in Julia and the demo. The benchmark and late renderers retain the same implementation.

**Reviews (GLM-5.3).** Model and Rust stage: 4 findings. F1, Rust rejected raw values of −∞ that Julia accepts (onset 0, decay floor, level −12 dB): right, fixed with a test (`negative_infinite_raw_parameters_select_their_bounds`). F2/F3, Rust rejects +∞/NaN and a zero-energy response where Julia silently renders: right, accepted (Rust is the stricter side; unreachable from a fit). F4, `bypass_reset_and_finite_tail` cannot catch an over-long tail (only the golden test pins `tail_samples`): right, noted. Calibration driver: no defects; B is held out, the reference shares only the crossover filters and the Schroeder measurement with the model, the scores reproduce from the CSVs. Its one finding (the calibration test file not run by the gate) came from a stale copy given to the reviewer: false.

**Open.** Held-out B fails 13 of 48 limits: C50 in 9 bands (worst 4.0 dB, left 125 Hz; the third-order arrivals inside 50 ms are not in the 24-image early part), the curve RMS in 3, T60 at right 1 kHz (16.6 %). Candidates: third-order images, per-octave wall amplitudes, a fitted fade length. Real-time convolution is T-017. `room_cost` timings are from a run beside the test suite.
