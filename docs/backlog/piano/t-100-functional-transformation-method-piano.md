---
title: "T-100 — Plan: Functional Transformation Method (FTM) for inhomogeneous piano strings"
---
# T-100 — Plan: Functional Transformation Method (FTM) for inhomogeneous piano strings

**Status:** open (planning; D1–D5 proposed, waiting for the maintainer) · **Area:** julia, rust, piano · **Depends on:** [[t-058-physical-strings|T-058]] (done), [[t-096-piano-from-published-physical-measurements|T-096]], [[adr-0010-interchangeable-model-kinds|ADR-0010]] (accepted)

**Read for that:** [[piano-01-the-ideal-string|Piano 01]], [[piano-03-losses|Piano 03]], [[piano-04-stiffness-and-inharmonicity|Piano 04]], [[piano-05-the-hammer|Piano 05]], [[piano-09-dampers-pedals-sympathetic|Piano 09]], [[piano-model-file|Piano model file]], [[t-058-physical-strings|T-058]], [[t-096-piano-from-published-physical-measurements|T-096]].

**Why:** our current modal `physical` engine assumes uniform strings with sinusoidal eigenfunctions $\sin(n\pi x/L)$. Real piano bass strings are **inhomogeneous** (copper over-winding stops short of the bridge and agraffe, changing linear mass density $\mu(x)$ and bending stiffness $EI(x)$ along the length), and real dampers act on a **localised spatial interval** rather than uniformly across the string. The Functional Transformation Method (Rabenstein & Trautmann) applies Sturm–Liouville integral transforms to spatially varying PDEs with general boundary conditions, yielding an exact diagonal/transfer-function state-space representation that runs in real time like modal synthesis while capturing true spatial inhomogeneity.

## What

A **plan and Julia feasibility spike**:

1. **Sturm–Liouville eigenproblem for non-uniform strings (D1):** solve for exact spatial eigenfunctions $\phi_n(x)$ and complex eigenvalues $s_n$ for wound bass strings (core wire + copper-wrapped section + bare end zones) and realistic finite-impedance terminations (bridge + agraffe/capo bar).
2. **Localised hammer & damper projection (D2):** project finite-width hammer contact $g_H(x)$ and localised felt damper contact $g_D(x)$ onto the non-sinusoidal eigenfunctions $\phi_n(x)$, capturing mode-dependent damping and strike-point weighting more faithfully than uniform-string $\sin(n\pi x_0/L)$ formulas.
3. **Runtime integration (D3):** determine whether FTM's output can be exported directly into our existing modal `physical` tables (replacing uniform-string frequencies, mode shapes, and damper decays with FTM-computed ones at zero extra Rust runtime cost!) or requires a small `model = "ftm"` extension (e.g. cross-mode damper coupling matrix).
4. **Comparison:** compare FTM bass strings against uniform modal strings, [[t-099-fdtd-fem-offline-teacher-piano|T-099]]'s 1D FDTD reference, and Salamander bass recordings (A0–C3).

## Decisions (proposed, waiting for the maintainer)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Where FTM is applied | (a) **Wound bass strings first (A0–G#2, where spatial inhomogeneity is largest) plus localised damper modelling across all damped keys**; (b) All 88 strings uniformly | **(a)**: plain treble steel wire is nearly uniform; bass overwinding and localised dampers are where FTM changes the physics most |
| **D2** | Runtime form | (a) **Export exact FTM eigenfrequencies, strike weights, and diagonal damper rates into the existing `physical` format first; evaluate cross-mode damper coupling separately in the spike**; (b) Always run a dense coupled FTM matrix in Rust | **(a)**: diagonal FTM gives immediate real-time gains with zero CPU overhead, while the spike measures whether off-diagonal damper coupling is audible |
| **D3** | Boundary conditions | (a) **Include finite complex bridge impedance $Z_b(\omega)$ in the Sturm–Liouville boundary problem (or keep resistive/modal bridge coupling modular as in T-058)**; (b) Rigid pinned ends only | **(a)** (modular bridge coupling so sympathetic resonance and soundboard switching stay intact) |
| **D4** | Validation reference | (a) **Compare against 1D inhomogeneous FDTD (T-099) on identical geometry and against Salamander bass notes (T-022)** | **(a)** |
| **D5** | Licence | (a) **MIT when built from T-096 literature geometry; inherits recording licence if fitted** | **(a)** |

## Done when

- Written FTM formulation for wound bass strings and localised felt dampers, plus a comparison of diagonal vs cross-coupled damper accuracy.
- Julia prototype computing exact FTM modes for A0–C3, validated against 1D FDTD and scored on Salamander bass notes, with a clear decision on whether to feed `physical` directly or add a `model = "ftm"` variant.
