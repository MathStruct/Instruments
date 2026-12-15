---
title: "T-106 — Plan: real-time neural latent / codec piano (RAVE-style multiband autoencoder)"
---
# T-106 — Plan: real-time neural latent / codec piano (RAVE-style multiband autoencoder)

**Status:** open (planning; D1–D5 proposed, waiting for the maintainer) · **Area:** julia, rust, piano · **Depends on:** [[adr-0010-interchangeable-model-kinds|ADR-0010]] (accepted), [[t-093-physical-reference-tier-and-live-budget|T-093]] (done); pairs well with [[t-085-models-from-maps-and-maestro|T-085]] and [[t-096-piano-from-published-physical-measurements|T-096]]

**Read for that:** [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[t-087-physical-model-as-teacher|T-087]], [[t-093-physical-reference-tier-and-live-budget|T-093]], [[t-022-evaluation-protocol|T-022]], [[t-066-performance-error-measure|T-066]], [[spec-002-synthesizer|Spec 002]].

**Why:** neural latent audio models such as **RAVE** (Caillon & Esling 2021 — variational autoencoder + multiband PQMF causal decoder) and lightweight neural audio codecs occupy a distinct corner of the modelling landscape (2026-12-16): instead of modelling individual strings or partials, a single shared causal decoder maps a low-rate latent trajectory conditioned on MIDI/control events to full-band stereo audio at roughly **constant CPU regardless of polyphony**. While less precise for per-string physical voicing or microtuning than modal/physical engines, a latent model is uniquely compelling in the toolbox for **polyphony-independent neural synthesis, continuous timbral morphing between pianos** (e.g. Salamander ↔ MAPS ↔ literature grand), and future creative/synthesizer exploration ([[spec-002-synthesizer|Spec 002]]).

## What

A **plan and feasibility spike** for `model = "neural-latent"`:

1. **Architecture (D1):**
   - **RAVE-style causal multiband PQMF decoder** (e.g. 16-band Pseudo-QMF analysis/synthesis filterbank with causal strided/upsampling conv blocks + optional noise-generator branch) running at a low latent frame rate (~48–187 Hz), driven by a lightweight **MIDI/control-to-latent prior** (mapping active notes, velocities, and pedal trajectories to latent frames).
   - Compare **streaming causal** (minimal algorithmic latency, e.g. ~5–20 ms, reported accurately via `PianoEngine::latency_samples()`) vs higher-latency offline quality.
2. **Training data (D2):** train on dense single-note and polyphonic performance renders from the physical `Reference` tier (T-093, Salamander CC BY 4.0 or T-096 MIT; optionally multi-piano with T-085 under CC BY-NC-SA for morphing experiments) using multi-scale STFT + optional adversarial/feature-matching refinement (RAVE two-stage training).
3. **Evaluation & honest trade-offs (D3):** measure T-022 single-note pitch/inharmonicity accuracy, T-066 polyphonic performance score, algorithmic latency (ms), model size (MB), and desktop/Pi CPU — explicitly documenting pitch-accuracy, microtuning, and latency limits vs physical/modal/spectral kinds.
4. **Toolbox & morphing use case (D4):** expose a compact latent-space / timbre-interpolation control (e.g. morphing between trained pianos or latent perturbation) when this kind is loaded, while dimming per-string physical controls per ADR-0010 §3.

## Decisions (proposed, waiting for the maintainer)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Latent model family | (a) **Causal RAVE-style multiband PQMF VAE + lightweight MIDI-to-latent conditioner (fast streaming CPU, proven real-time music architecture)**; (b) Autoregressive / diffusion audio codec | **(a)**: autoregressive/diffusion models cannot run at interactive live latency on CPU |
| **D2** | Conditioning interface | (a) **Polyphonic frame-rate piano-roll + velocity + pedal conditioning into one shared decoder (constant CPU regardless of voice count)**; (b) One decoder instance per active key | **(a)**: constant-CPU polyphony is the signature strength of latent decoders |
| **D3** | Latency & host reporting | (a) **Strictly causal convolutions + causal PQMF; report exact total latency via `PianoEngine::latency_samples()` (target ≤ 15 ms at 48 kHz)**; (b) Non-causal high-latency decoder | **(a)**: playable live in a DAW with automatic latency compensation |
| **D4** | Training stack & Rust inference | (a) **Train in Julia (or documented reproducible Python/Julia training script if GPU-accelerated, exporting weights strictly to `model.safetensors`), run inference in pure Rust with zero audio-thread allocations**; (b) Embed a Python/ONNX runtime | **(a)**: keeps the Rust plugin pure, self-contained, and real-time safe |
| **D5** | Scope | (a) **Plan + feasibility spike + latency/CPU/T-022/T-066 report first; Rust `model = "neural-latent"` core in a follow-up task** | **(a)** |

## Done when

- Written design covering PQMF bands, latent rate, causal latency budget, MIDI-to-latent conditioner, weight size, and desktop/Pi CPU estimate.
- Feasibility prototype trained on physical `Reference` renders with T-022 / T-066 scores, latency measurement, and listening clips (single notes, chords, polyphonic passage, and optional timbre interpolation) so the maintainer can decide whether to build the Rust core.
