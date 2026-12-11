---
title: "T-077 — Differentiable microphone position and response"
---
# T-077 — Differentiable microphone position and response

**Status:** open · **Scope:** julia, rust, dsp · **Depends on:** T-074

**Read for that:** [[piano-11-radiation-and-room|Piano radiation and room]], [[treble-review|Treble review]].

**What:** Model source-to-capsule distance, fractional delay, gain, orientation/directivity and per-channel frequency response. Use a measured position and calibrated on-axis response as the reference. Keep board radiation, reflected paths and capsule colour independently identifiable. Start in Julia with smooth delay interpolation and bounded stable filters. Hold one known mic placement out of calibration.

**Done when:** Verify delay and level for a known source displacement, left/right swaps, mono compatibility and neutral bypass. Check gradients for position, angle and response coefficients against finite differences away from coincident positions. Score held-out stereo level, arrival time and spectrum. Check Julia/Rust impulse parity, bounded callback cost and no audio-thread allocation. Document which embedded model outputs already include microphone colour.
