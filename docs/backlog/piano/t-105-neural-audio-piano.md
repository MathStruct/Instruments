---
title: "T-105 — Plan: black-box neural audio piano (TCN / WaveNet / GRU / FiLM)"
---
# T-105 — Plan: black-box neural audio piano (TCN / WaveNet / GRU / FiLM)

**Status:** open (planning; D1–D5 proposed, waiting for the maintainer) · **Area:** julia, rust, piano · **Depends on:** [[adr-0010-interchangeable-model-kinds|ADR-0010]] (accepted), [[t-093-physical-reference-tier-and-live-budget|T-093]] (done)

**Read for that:** [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[t-087-physical-model-as-teacher|T-087]], [[t-093-physical-reference-tier-and-live-budget|T-093]], [[t-022-evaluation-protocol|T-022]], [[t-066-performance-error-measure|T-066]], [[piano-14-computational-cost|Piano 14]].

**Why:** to complete the modelling toolbox across modern black-box neural audio paradigms (2026-12-16), this task evaluates direct waveform/frame **recurrent and convolutional neural audio models** (causal WaveNet / TCN, small GRU/LSTM, FiLM-conditioned neural synths) alongside physical, spectral, DDSP, and SSM models on the exact same T-022 / T-066 / CPU / latency benchmark. Even where a full 88-voice sample-rate neural model is too heavy for a Raspberry Pi 3, hybrid uses (e.g. a shared neural soundboard/body or neural hammer-transient generator, or a desktop-only neural piano kind) are genuinely useful to measure and compare.

## What

A **plan and Julia feasibility spike** for `model = "neural-audio"`:

1. **Candidate architectures (D1):**
   - **Causal dilated TCN / WaveNet with FiLM conditioning:** maps pitch/velocity/pedal control trajectories (or cheap linear-string output) directly to stereo audio with controlled receptive field and zero lookahead latency.
   - **Lightweight GRU / LSTM recurrent synth:** compact hidden state (e.g. 16–64 units) running per active voice or as a shared stereo body/nonlinear processor — easy to run in pure Rust with SIMD and zero allocations.
2. **Full-note vs hybrid role (D2):** compare (a) **standalone neural note/polyphonic synth** (pure black-box baseline: how well can a tiny recurrent/TCN network synthesise piano audio directly?) vs (b) **hybrid neural transient/body + cheap string core** (using the neural net where linear/modal models struggle most: hammer knock, nonlinear bass attack, body colouration, or pedal-down complexity).
3. **Training & teacher data (D3):** train on dense `Reference`-tier physical renders (Salamander CC BY 4.0 or [[t-096-piano-from-published-physical-measurements|T-096]] MIT) plus real recordings with combined time-domain (ESR/DC) + multi-resolution STFT losses, always validated on held-out real recordings (T-022, T-066).
4. **Honest cost & editability report (D4):** measure exact FLOPs/sample, polyphony scaling (1 vs 16 vs 32 simultaneous keys), memory footprint, sample-rate portability (48 vs 96 kHz), and which editor controls can vs cannot be supported (ADR-0010 §3).

## Decisions (proposed, waiting for the maintainer)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Primary black-box architectures | (a) **Prototype both a small causal GRU (best recurrent CPU/latency) and a compact causal FiLM-TCN (stronger transient/receptive-field fidelity) in the Julia spike**; (b) WaveNet only | **(a)**: directly contrasts recurrent vs dilated-conv trade-offs |
| **D2** | Standalone vs hybrid scope | (a) **Test both standalone per-voice/polyphonic neural synthesis and a shared neural body/transient post-stage in the spike**; (b) Standalone only | **(a)**: standalone is the pure benchmark; shared neural body may actually be live-viable on desktop & Pi |
| **D3** | Rust inference implementation | (a) **Pure Rust SIMD kernels reading raw `f32`/`f16` weights from `model.safetensors` (no external ML runtime, strictly allocation-free audio thread)**; (b) Link ONNX Runtime / libtorch | **(a)**: matches the rest of the workspace and keeps the CLAP plugin self-contained and real-time safe |
| **D4** | Sample-rate handling | (a) **Train at 48 kHz and run the neural core at a fixed 48 kHz internal rate using `crates/dsp/src/resample.rs` when the host runs at another rate**; (b) Retrain per sample rate | **(a)**: black-box discrete networks do not analytically rescale to arbitrary rates; we already have zero-alloc Kaiser resamplers |
| **D5** | Scope | (a) **Plan + Julia spike + honest T-022/T-066/CPU scorecard first; Rust `model = "neural-audio"` in a follow-up task** | **(a)** |

## Done when

- Written architecture comparison (GRU vs causal FiLM-TCN, standalone vs shared body), FLOP/polyphony/latency budgets, and sample-rate policy.
- Julia feasibility training run on `Reference`-tier renders + Salamander, with T-022 objective scores, listening clips, and desktop/Pi CPU projections against `physical`, `measured-modal`, and T-104 SSM.
