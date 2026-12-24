---
title: "E-006 — Spike: the pickup map per key — aliasing and cost"
---
# E-006 — Spike: the pickup map per key — aliasing and cost

**Status:** open (proposed) · **Scope:** rust, dsp, epiano · **Depends on:** —

**Read for that:** [[electric-piano-04-the-rhodes-pickup|Electric piano 04]], [[electric-piano-06-the-wurlitzer-pickup|Electric piano 06]], [[electric-piano-13-real-time-implementation|Electric piano 13]] (*The per-key pickup*), [[electric-piano-14-computational-cost|Electric piano 14]], [[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]].

**What:** The per-key nonlinear map is the one new thing in the audio loop. In `spikes/`, for sums of a few decaying modes through a bell-shaped map:

- compare plain evaluation, first-order ADAA, 2× oversampling and both together, against a high-rate reference; test treble keys at forte, at 44.1, 48 and 96 kHz;
- compare map families (Lorentzian, rational, bell with a floor for the Wurlitzer) by cost and by how cheap their antiderivative is; check ADAA's small-difference fallback in `f32`;
- vectorise across keys and measure 10, 30 and 73 active keys on the desktop and the Pi 3.

**Done when:** Alias level and ns per key-sample per method, with buffer size, sample rate and hardware stated; a recommendation per quality level; the estimates on [[electric-piano-14-computational-cost|Electric piano 14]] replaced. Pi 3 figures marked as missing if it is not available.
