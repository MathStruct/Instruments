---
title: "T-098 — Plan: digital waveguide (DWG) and commuted-synthesis piano kind"
---
# T-098 — Plan: digital waveguide (DWG) and commuted-synthesis piano kind

**Status:** open (planning; D1–D5 proposed, waiting for the maintainer) · **Area:** julia, rust, piano · **Depends on:** [[adr-0010-interchangeable-model-kinds|ADR-0010]] (accepted), [[t-070-model-variants-and-selector|T-070]] (done), [[t-093-physical-reference-tier-and-live-budget|T-093]] (done); interacts with [[t-096-piano-from-published-physical-measurements|T-096]]

**Read for that:** [[piano-02-digital-waveguide|Piano 02]], [[piano-04-stiffness-and-inharmonicity|Piano 04]], [[piano-05-the-hammer|Piano 05]], [[piano-06-bridge-and-soundboard|Piano 06]], [[piano-14-computational-cost|Piano 14]], [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[t-070-model-variants-and-selector|T-070]], [[t-022-evaluation-protocol|T-022]], [[t-066-performance-error-measure|T-066]].

**Why:** the maintainer wants the toolbox to cover the full modelling spectrum from offline gold standards to ultra-performant live variants (2026-12-16). Digital waveguides (Smith; Bank; Van Duyne) are the classic fast physical piano architecture: a 1D delay line per string whose per-sample cost is independent of the number of partials — making it a strong low-CPU physical counterpart to our modal `physical` core, especially for bass keys (which carry up to 60 partials in modal) and the Raspberry Pi 3.

## What

A **plan and Julia feasibility spike** first, comparing a waveguide piano against our modal `physical` and `physical-uncoupled` engines on the same T-022 / T-066 / CPU scorecard:

1. **String loop (D1):** fractional-delay line per string (Lagrange or Thiran allpass), cascaded dispersion allpass filter matching stiffness $B$ across the audible partials (Abel–Valimaki–Smith design), and low-order loop loss + damper reflection filter matching free and damped decay curves.
2. **Hammer & coupling (D2):** coupled nonlinear Hunt–Crossley hammer (or commuted excitation pulse for the ultra-fast tier), dual-polarisation / unison bridge scattering junction for two-stage decay and real una corda, plus optional resistive sympathetic bus.
3. **Soundboard (D3):** either commuted soundboard IR at the excitation (classic Van Duyne–Smith commuted synthesis) or shared modal/convolution soundboard at the bridge (reusing T-017 / T-070).
4. **Fitting & teacher data (D4):** fit waveguide parameters (dispersion allpass poles, loss filter, bridge admittance) directly from physical geometry ([[t-096-piano-from-published-physical-measurements|T-096]], MIT) or from `Reference`-tier renders + Salamander recordings (CC BY 4.0).
5. **Toolbox comparison:** evaluate objective scores (T-022, T-066), CPU/memory on desktop and Pi 3, and listening against modal `physical` and `physical-uncoupled`.

## Decisions (proposed, waiting for the maintainer)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | String polarisation & unison structure | (a) **Dual-polarisation coupled unison waveguide (1–3 strings × 2 polarisations) + single-string fast variant for low CPU**; (b) Single waveguide per key only | **(a)**: lets us measure both full waveguide realism and the cheapest possible waveguide |
| **D2** | Soundboard placement | (a) **Shared bridge-driven board (modal or T-017 convolution) for physical coupling, plus a commuted-synthesis option in the spike for minimal CPU**; (b) Commuted only | **(a)**: commuted synthesis is ultra-fast on isolated notes but complicates live sympathetic resonance and bridge-coupled restrikes |
| **D3** | Dispersion accuracy in the treble & bass | (a) **Thiran/Abel allpass cascade fitted to $B_k$ up to a frequency cap per key, reporting exact partial-frequency cent error vs modal**; (b) Fixed 4th-order allpass everywhere | **(a)**: bass inharmonicity needs higher allpass order than treble |
| **D4** | Fitting source | (a) **Support both Salamander/`Reference` fit (CC BY 4.0) and T-096 literature parameters (MIT)**; (b) Salamander only | **(a)**: clean comparison with both fitted and MIT-first-principles modal models |
| **D5** | Implementation scope | (a) **Plan + Julia spike + CPU/T-022 scorecard first; follow-up task builds `model = "waveguide"` in Rust**; (b) Rust immediately | **(a)** |

## Done when

- Written waveguide design (delay-line layout, dispersion filter order per register, passivity proof, CPU/RAM estimate vs `physical` and `physical-uncoupled`).
- Julia feasibility prototype rendering T-022 frozen keys and a dense passage, scored against Salamander recordings and `salamander-c5-physical`, ready to promote to a Rust `model = "waveguide"` core.
