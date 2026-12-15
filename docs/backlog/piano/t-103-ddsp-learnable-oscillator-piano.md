---
title: "T-103 — Plan: DDSP / learnable-function oscillator piano kind"
---
# T-103 — Plan: DDSP / learnable-function oscillator piano kind

**Status:** open (planning; D1–D5 proposed, waiting for the maintainer) · **Area:** julia, rust, piano · **Depends on:** [[adr-0010-interchangeable-model-kinds|ADR-0010]] (accepted), [[t-093-physical-reference-tier-and-live-budget|T-093]] (done), [[t-094-measured-modal-student-from-reference-renders|T-094]] (done); complements [[t-097-spectral-modelling-piano|T-097]]

**Read for that:** [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[t-087-physical-model-as-teacher|T-087]], [[t-093-physical-reference-tier-and-live-budget|T-093]], [[t-094-measured-modal-student-from-reference-renders|T-094]], [[t-097-spectral-modelling-piano|T-097]], [[t-022-evaluation-protocol|T-022]], [[t-066-performance-error-measure|T-066]].

**Why:** the maintainer explicitly highlighted building models from **oscillators and other learnable functions** (2026-12-16) — the Differentiable DSP (DDSP, Engel et al. 2020) paradigm. While [[t-097-spectral-modelling-piano|T-097]] explores classic Spectral Modeling Synthesis (explicit analysed sinusoid trajectories + residual tables), DDSP keeps a fixed, interpretable, zero-latency DSP core (inharmonic oscillator bank + filtered noise + optional differentiable body filter) and replaces large lookup tables with **compact learnable control functions** (small MLPs, low-rank tensor/spline factorisations, or neural-ODE envelopes) trained end-to-end with multi-resolution STFT loss. This yields tiny model files, continuous interpolation across pitch/velocity/pedal (including smooth extrapolation outside 88 keys), and interpretable DSP controls.

## What

A **plan and Julia feasibility spike** for `model = "ddsp"`:

1. **DSP synthesis core (D1):**
   - **Inharmonic oscillator bank:** per-key partial frequencies $f_p(k) = p f_0 \sqrt{1 + B_k p^2}$ (+ optional learned pitch-glide $\Delta f_p(t, v)$ for loud bass strikes), driven by smoothly interpolated control-rate envelopes (e.g. every 64 or 128 samples, zero frame latency).
   - **Filtered noise / transient generator:** broadband noise shaped by a learnable time-varying filterbank or FIR/IIR envelope for hammer knock and body noise.
   - **Optional differentiable body / radiation block:** shared short FIR/IIR or diagonal SSM body filter so per-note generators focus on string dynamics rather than re-learning the soundboard 88 times.
2. **Learnable control-function architectures (D2):** compare (a) tiny pure-Rust-friendly **MLP / gated network** mapping `(key, velocity, pedal, t_or_state)` → partial amplitudes, decays, and noise gains at control rate, vs (b) **low-rank spline / basis-function factorisation** (even faster, deterministic, trivial to inspect and edit).
3. **Training & teacher data (D3):** train end-to-end in Julia (Zygote/Enzyme + multi-resolution STFT + loudness/onset losses) on dense `Reference`-tier physical renders (from `salamander-c5-physical` CC BY 4.0 or [[t-096-piano-from-published-physical-measurements|T-096]] MIT) plus real Salamander recordings where available, always validating on held-out real recordings (ADR-0010 §5).
4. **Live control & polyphony (D4):** handle continuous damper release, half-pedalling, and re-strikes cleanly via stateful envelope dynamics (rather than pure stateless $f(t)$ lookup) so keys respond naturally to live playing.

## Decisions (proposed, waiting for the maintainer)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Control-function family | (a) **Compare compact control-rate MLP (tiny weights in safetensors, zero ML-framework runtime deps in Rust) vs low-rank learnable basis/splines in the Julia spike**; (b) Deep neural network only | **(a)**: lets us measure the exact parameter-count / CPU / sound trade-off between neural and spline learnable functions |
| **D2** | Control rate & latency | (a) **Control-rate evaluation (e.g. every 64 samples = 1.33 ms at 48 kHz) with linear per-sample ramp into the SIMD oscillator bank — zero added audio latency**; (b) Sample-rate network evaluation | **(a)**: sample-rate MLPs blow the Pi 3 budget; control-rate ramps match our block architecture cleanly |
| **D3** | Stateful vs time-indexed envelopes | (a) **Stateful / autoregressive control step (taking current pedal/damper state and restrike impulses)**; (b) Pure $t$-indexed envelope $g(k, v, t)$ | **(a)** for live playability (half-pedal & restrikes); benchmark **(b)** as a fast baseline |
| **D4** | Rust inference dependencies | (a) **Pure Rust SIMD matrix/spline evaluation directly from `model.safetensors` (no ONNX/PyTorch/Candle runtime, zero audio-thread allocations)** | **(a)**: preserves our small binary, determinism, and real-time audio-thread guarantees |
| **D5** | Scope | (a) **Plan + Julia spike + T-022/T-066/CPU comparison against T-094 `measured-modal` and T-097 SMS first; Rust `model = "ddsp"` in a follow-up task** | **(a)** |

## Done when

- Written DDSP architecture, weight-count/memory budget, and control-rate CPU estimate on desktop and Pi 3.
- Julia prototype trained on `Reference`-tier renders with multi-resolution STFT loss, scored on held-out Salamander recordings (T-022) and compared directly against `measured-modal` (T-094) and `physical`.
