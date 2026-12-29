---
title: "O-002 — Flue pipes that sound by themselves"
---
# O-002 — Flue pipes that sound by themselves

**Status:** in progress (built 2026-12-23; reviewed by two other model families 2026-12-29, [[t-133-assemble-the-instruments|T-133]]) · **Scope:** julia, rust, dsp · **Depends on:** O-001

**Read for that:** [[spec-005-pipe-organ|Spec 005]], [[pipe-organ-04-the-flue-jet-and-labium|Pipe organ 04]], [[pipe-organ-05-speech-attack-noise-voicing|05]].

**What:** principal, flute, string and stopped pipes as a waveguide bore driven by an air jet.

**How:**

- The bore is one delay loop (third-order Lagrange read) with a one-pole loss filter. The sign of the reflection makes the pipe open or stopped.
- The air moving through the mouth deflects the jet, which reaches the labium after a delay set by its speed. A tanh turns the deflection into flow, whose change drives the bore. The vortex loss at the labium is solved in closed form in every sample, so it adds no delay and stays stable.
- Julia sets the jet's gain from the wanted growth rate, then tunes and levels each pipe by running it, at 44.1 and 48 kHz. Units are SI: Pa, m/s, m³/s.

**Checked:** worst tuning error of all pipes 0.71 cent (an oboe pipe, O-003). Rust matches Julia within 0.2 % of the peak over the golden onset. The coefficients are calibrated at these two rates only; what other host rates do is on [[o-004-organ-engine|O-004]].

**Left:** the comparison with real pipes ([[o-007-compare-with-real-pipes|O-007]]).
