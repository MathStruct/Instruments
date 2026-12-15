---
title: "T-104 — Plan: State-Space Model (SSM) piano kind (structured linear and deep nonlinear SSMs)"
---
# T-104 — Plan: State-Space Model (SSM) piano kind (structured linear and deep nonlinear SSMs)

**Status:** open (planning; D1–D5 proposed, waiting for the maintainer) · **Area:** julia, rust, dsp, piano · **Depends on:** [[adr-0010-interchangeable-model-kinds|ADR-0010]] (accepted), [[t-079-ssm-reverb|T-079]], [[t-093-physical-reference-tier-and-live-budget|T-093]] (done)

**Read for that:** [[t-079-ssm-reverb|T-079]], [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[t-087-physical-model-as-teacher|T-087]], [[t-093-physical-reference-tier-and-live-budget|T-093]], [[piano-model-file|Piano model file]], [[t-022-evaluation-protocol|T-022]], [[t-066-performance-error-measure|T-066]].

**Why:** the maintainer explicitly mentioned **SSMs** (2026-12-16) and wants them in the modelling toolbox beyond reverb ([[t-079-ssm-reverb|T-079]]). A **diagonal complex linear SSM** (S4/S5/LRU: $x_{t+1} = \Lambda x_t + B u_t,\; y_t = \operatorname{Re}(C x_t) + D u_t$) is mathematically a generalised modal resonator bank with learned multi-input/multi-output projections, guaranteed stability ($|\Lambda_i| < 1$ at every sample rate via continuous-time parametrisation), zero latency, and fast parallel training in Julia. Stacking lightweight pointwise nonlinearities between SSM layers (a **deep/nonlinear SSM** or selective/input-gated SSM) additionally captures nonlinear hammer contact, bass tension modulation, and soundboard dynamics without hand-writing each PDE term.

## What

A **plan and Julia feasibility spike** exploring two SSM piano architectures behind `PianoEngine` ([[adr-0010-interchangeable-model-kinds|ADR-0010]]):

1. **Architecture A — Structured linear SSM per key + shared SSM soundboard:**
   - Learned continuous-time diagonal complex poles $(\sigma_i, \omega_i)$ with learned input/output projections $(B, C, D)$ driven by a compact strike impulse/envelope and continuous damper-rate modulation ($\sigma_i \to \sigma_{i,\text{damped}}$).
   - Shared stereo linear SSM soundboard (reusing [[t-079-ssm-reverb|T-079]]'s stable diagonal-SSM DSP block!) replacing the 334-mode or convolution board.
2. **Architecture B — Shallow nonlinear / deep SSM (S4D / LRU stack):**
   - 2–4 small diagonal complex SSM layers interleaved with cheap pointwise nonlinearities (e.g. GLU / tanh / SiLU) and FiLM conditioning on `(key, velocity, damper)`, tested either as a **per-note generator** or as a **shared nonlinear hammer/body post-processor** on top of cheap linear strings.
3. **Training & teacher data:** train in Julia (exact parallel FFT/associative-scan convolution during training, $O(N)$ recurrent stepping at inference!) on `Reference`-tier physical renders (Salamander CC BY 4.0 or [[t-096-piano-from-published-physical-measurements|T-096]] MIT) + real Salamander recordings, evaluated strictly on held-out recordings (T-022, T-066).
4. **Shared DSP primitives:** align pole parametrisation, rate-independent discretisation (ZOH / bilinear), and SIMD complex-diagonal stepping with [[t-079-ssm-reverb|T-079]] so one `crates/dsp` SSM kernel serves both rooms and instruments.

## Decisions (proposed, waiting for the maintainer)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Linear vs deep nonlinear SSM | (a) **Benchmark both in the Julia spike: (A) linear SSM string + SSM board, and (B) small 2–3 layer nonlinear SSM (for attack/body nonlinearity)**; (b) Linear SSM only | **(a)**: shows directly what nonlinearity buys over our existing `measured-modal` (which is already a special case of a linear diagonal SSM) |
| **D2** | Continuous-time rate independence | (a) **Store continuous-time poles $(-\sigma_i + j\omega_i)$ in `model.safetensors` and discretise at `prepare(rate)` with stability guaranteed ($|e^{(-\sigma+j\omega)/f_s}| < 1$)**; (b) Fix weights at 48 kHz only | **(a)**: works seamlessly at 44.1 / 48 / 96 / 192 kHz and shares T-079's stability contract |
| **D3** | Polyphony & damper control | (a) **Per-key linear/stateful SSM voices whose pole damping scales continuously with damper travel + optional shared nonlinear SSM body**; (b) Single monolithic polyphonic SSM | **(a)**: preserves clean 88-key polyphony, microtuning/Scala/MTS-ESP, and per-note editing |
| **D4** | Rust inference runtime | (a) **Pure Rust SIMD complex-diagonal recurrence (`crates/dsp`), zero allocations, zero ML-framework dependencies** | **(a)** |
| **D5** | Scope | (a) **Plan + Julia spike + T-022/T-066/CPU scorecard first; Rust `model = "ssm"` core in a follow-up task** | **(a)** |

## Done when

- Written SSM piano design (state dimensions, discretisation, stability proof, shared primitives with T-079, desktop + Pi 3 CPU estimate).
- Julia feasibility fit of both linear-SSM and shallow-nonlinear-SSM variants on `Reference`-tier renders + Salamander, with T-022 scores and listening comparison against `measured-modal` (T-094) and `physical`.
