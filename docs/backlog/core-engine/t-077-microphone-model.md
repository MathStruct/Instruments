---
title: "T-077 — Differentiable microphone position and response"
---
# T-077 — Differentiable microphone position and response

**Status:** done · **Scope:** julia, rust, dsp · **Depends on:** T-074

**Read for that:** [[piano-11-radiation-and-room|Piano radiation and room]], [[treble-review|Treble review]].

**What:** Model source-to-capsule distance, fractional delay, gain, orientation/directivity and per-channel frequency response. Use a measured position and calibrated on-axis response as the reference. Keep board radiation, reflected paths and capsule colour independently identifiable. Start in Julia with smooth delay interpolation and bounded stable filters. Hold one known mic placement out of calibration.

**Done when:** Verify delay and level for a known source displacement, left/right swaps, mono compatibility and neutral bypass. Check gradients for position, angle and response coefficients against finite differences away from coincident positions. Score held-out stereo level, arrival time and spectrum. Check Julia/Rust impulse parity, bounded callback cost and no audio-thread allocation. Document which embedded model outputs already include microphone colour.

## Design (2026-12-11)

**Reference.** No measured microphone position or calibrated capsule response exists for Salamander. The reference is therefore a **synthetic scene with known geometry**, rendered by an independent frequency-domain method (exact delay $e^{-i\omega\tau}$ on a long zero-padded FFT, analytic filter responses). A measured capture (calibrated impact, mic pressure at several positions; [[treble-review|Treble review]], alternative 2) can replace it later without changing the model.

**Signal path.** One mono dry source $x$ (the board's radiated pressure at 1 m on its own axis) feeds C = 2 channels. Channel $c$ is

$$y_c = H_c * \sum_{p} \rho_p\, D_c(\theta_{pc})\, \frac{r_0}{r_{pc}}\, \delta(t - (r_{pc} - r_0)/v) * x$$

over paths $p$: the direct path ($\rho = 1$) and optional image sources for reflections (floor, lid) with broadband coefficient $\rho_p \in [0, 1)$. $r_{pc}$ is the distance from (image) source to capsule, $v = 343$ m/s, and $\theta_{pc}$ the angle between the capsule axis and the direction to the source.

- **Convention (shared with T-076).** $r_0$ is the scene's reference distance, by default the shortest direct path over the channels: the nearest capsule's direct path has geometric gain $r_0/r = 1$ and geometric delay 0 (its directivity factor still applies). Distances are clamped below at $r_\text{min} = 0.05$ m.
- **Directivity:** first-order $D(\theta) = \alpha + (1-\alpha)\cos\theta$, $\alpha = \sigma(a) \in (0, 1)$ (1 omni, ½ cardioid). Axis from azimuth and elevation. Broadband: off-axis colour is out of scope.
- **Capsule colour** $H_c$: low shelf, two peaks, high shelf (RBJ biquads, `f64`). Bounded by construction: $f = f_\text{lo}(f_\text{hi}/f_\text{lo})^{\sigma(u)}$ with $f_\text{hi} < 0.45 f_s$, gain $= 12\tanh(w)$ dB, $Q \in [0.3, 4]$ via σ. A gain factor normalises $|H_c(1\,\text{kHz})| = 1$ (the calibrated on-axis gauge), so source level and capsule gain cannot trade off.
- **Fractional delay:** windowed sinc, N = 48 taps, window $\cos^2(\pi x/N)$ on $|x| \le N/2$. The window and its slope vanish at the edges, so the response is $C^1$ in the delay across integer boundaries. Fixed latency N/2 = 24 samples (N = 32 misses the group-delay bound: 0.021 samples); at integer delays the filter is an exact unit impulse.
- **Identifiability:** the source spectrum is common to all capsules and placements, the capsule colour is fixed per capsule across placements, and paths are separated by their delays. Board radiation (upstream, in the piano model), reflected paths ($\rho_p$, image geometry) and capsule colour ($H_c$) are separate parameter sets.

**Calibration.** Five placements of a spaced pair around one source, with a floor reflection. Fit capsule colour, α per capsule, $\rho$ and a 4-band source tilt with positions known; hold placement 5 out. Separately, start one capsule 10 cm off and fit its position. Loss: multi-resolution log-spectral distance plus time-domain error.

**Code.** Julia module `InstrumentsTraining.MicModel` (`training/src/MicModel.jl`, tests `training/test/micmodel.jl`), driver `training/scripts/t077_mic.jl calibrate | golden`. Rust module `instruments_dsp::mic` (`crates/dsp/src/mic.rs`): `MicScene` → `MicCoeffs::compute(&scene, rate)` (off the audio thread, may allocate), `MicStage::prepare(rate, max_block, max_delay_s)` allocates the delay lines, `set_coeffs` copies without allocating, `process(input, left, right)` streams. A coefficient change takes effect at the next block, with no smoothing: moving a mic live belongs to the later plugin task. The stage is **not** wired into the piano or the plugin in T-077, and gets no parameters.

**Thresholds.** Held-out placement: per-channel level error ≤ 0.5 dB, inter-channel level difference error ≤ 0.3 dB, arrival time error ≤ 0.05 samples, third-octave spectrum error ≤ 1 dB RMS over 50 Hz–16 kHz. Position fit within 1 cm. Delay filter: magnitude within 0.1 dB and group delay within 0.02 samples up to 0.4 $f_s$. Gradients agree with central differences to a relative error of 1e-4. Julia/Rust impulses agree to 1e-5 at 44.1, 48 and 96 kHz, and for block sizes 1, 64 and 1000.

**Embedded microphone colour (current models).** Everything the plugin outputs now already includes the Salamander microphones and room. In `measured-modal`, the complex `partial.out_gain` $G_c$ per partial and channel holds position, capsule and room, and the attack, release and pedal noises are fitted to the recorded channels. In `physical`, `soundboard.out_gain` and `bridge.direct_gain` per channel are fitted to the recordings, and so are the D5 knock and the T-057 noises. Applying `MicStage` to either colours them twice. It is meant for a dry source (a future radiation model with a dry output, or a T-070 variant), or for measurements.

## Result (2026-12-12)

Built as designed. Julia `InstrumentsTraining.MicModel` (`training/src/MicModel.jl`), tests `training/test/micmodel.jl`, driver `training/scripts/t077_mic.jl calibrate | golden`, results `training/results/t077/`. Rust `instruments_dsp::mic` (`crates/dsp/src/mic.rs`), tests `crates/dsp/tests/mic.rs` against the golden file `crates/dsp/tests/data/t077_mic_golden.txt`, timing example `crates/dsp/examples/mic_cost.rs`.

- **Checks:** neutral scene = input delayed by exactly 24 samples; integer delay = unit impulse; mirrored scene swaps channels exactly; mono sum matches $|1 + g\,e^{-i\omega\Delta\tau}|$; delay filter worst 0.007 dB and 0.008 samples up to 0.4 $f_s$; colour filters stable for raw parameters to ±50; Enzyme gradients for source position, azimuth, elevation, directivity, reflection and peak f/gain/Q agree with central differences (rtol 1e-4), also across an integer delay boundary; geometry and RBJ coefficients against independently written formulas.
- **Held-out placement:** all eight limits pass with margins of four to eight orders (e.g. level 6e-6 dB, arrival 6e-5 samples, position 7e-8 m). This mostly measures optimiser convergence and the delay filter: the reference shares the coefficient code with the fit and differs only in how the delay is applied. The independent-formula tests cover the shared code; a measured capture is the real test.
- **Rust:** golden parity 6e-11 at 44.1/48/96 kHz and blocks 1, 64, 1000; no allocation in `process` or `set_coeffs` (`assert_no_alloc`); 115 ns per input sample (stereo, two reflections, release, Ryzen 7 7800X3D), about 0.6 % of a core at 48 kHz. `set_coeffs` rejects a rate mismatch or a delay beyond the prepared maximum without changing anything; `MicCoeffs::compute` rejects paths shorter than $r_0$ (Julia renders them offline).
- **Fixed in review:** section gains spanned ±24 dB in both languages (RBJ $A = 10^{\text{dB}/40}$ with factor 0.6); now ±12 dB, with a test.

**Open:** Enzyme reverse mode aborts (TypeTree `UNREACHABLE`) on objectives that differentiate all four colour sections or build the scene in helper functions; the calibration uses forward mode, which handles all of them. The reference's Nyquist bin takes the real part (harmless for band-limited inputs). Rust tests do not yet cover two paths on the same tap or the ring wrapping mid-stream (checked by emulation in review).
