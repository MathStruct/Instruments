---
title: "T-076 — Differentiable stereo room reverb"
---
# T-076 — Differentiable stereo room reverb

**Status:** open · **Scope:** julia, rust, dsp · **Depends on:** T-074 (T-017 for real-time convolution)

**Read for that:** [[piano-11-radiation-and-room|Piano radiation and room]], [[treble-review|Treble review]].

**What:** Prototype stereo convolution with calibrated room impulse responses in Julia. Use a short direct/early component and an energy-decaying late component. Start with differentiable wet gain and band-decay controls. Constrain decay times positive and keep the response causal. Measure the direct arrival, establish gain and delay conventions with T-077, and test on a dry source first. A measured full source-to-mic response can also serve as an end-to-end reference.

**Done when:** Check analytic or AD gradients against central differences on wet gain and decay. Verify identity bypass, stereo timing, energy decay per band and a held-out room response. Compare Julia and streamed Rust impulses across rates and block sizes, tail on note-off, added latency, peak callback time and zero audio-thread allocations. Publish level-matched dry/wet comparisons.
