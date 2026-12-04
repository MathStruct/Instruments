---
title: "T-052 — Reject piano models with overflowing excitation"
---
# T-052 — Reject piano models with overflowing excitation

**Status:** done · **Area:** rust

[GitHub issue #23](https://github.com/MathStruct/Instruments/issues/23) follows up on [[t-035-velocity-timbre|T-035]].

## Scope

Check the per-mode excitation in the Rust reader and Julia writer. Cover the extrapolated soft endpoint and keep the shipped model unchanged.

## Outcome

Rust and Julia validate mode amplitudes at the velocity layers and at the extrapolated soft endpoint. The regression fixtures combine individually valid tilt, pivot and velocity-layer values to exceed the amplitude limit. The bundled model and its golden vectors are unchanged.
