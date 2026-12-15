---
title: "T-099 — Plan: offline FDTD/FEM PDE piano as the gold-standard physical teacher"
---
# T-099 — Plan: offline FDTD/FEM PDE piano as the gold-standard physical teacher

**Status:** open (planning; D1–D5 proposed, waiting for the maintainer) · **Area:** julia, piano, docs · **Depends on:** [[t-096-piano-from-published-physical-measurements|T-096]], [[t-087-physical-model-as-teacher|T-087]] (done), [[t-093-physical-reference-tier-and-live-budget|T-093]] (done)

**Read for that:** [[piano-01-the-ideal-string|Piano 01]]–[[piano-11-radiation-and-room|Piano 11]], [[t-087-physical-model-as-teacher|T-087]], [[t-093-physical-reference-tier-and-live-budget|T-093]], [[t-096-piano-from-published-physical-measurements|T-096]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[t-022-evaluation-protocol|T-022]].

**Why:** the maintainer wants the project to cover the whole spectrum up to the **gold standard** of physical modelling (2026-12-16). Our modal `Reference` tier (T-093) is already a strong offline teacher, but it still simplifies geometry: uniform modal strings, approximated tension-modulation/phantom coupling, lumped bridge coupling, and a reduced modal/IR soundboard. A full spatial-temporal PDE simulator (FDTD / FEM, following Chabassier–Chaigne–Joly 2013 and Bilbao 2009) solves the coupled 1D nonlinear strings + 2D orthotropic ribbed soundboard plate (+ acoustic radiation) directly in space and time — never intended for live play, but ideal as the **gold-standard offline reference and teacher** for generating exact soundboard IRs, bridge mobilities, nonlinear bass dynamics, and MIT-clean training datasets for every live model kind.

## What

A **plan and Julia prototype** for an offline energy-conserving PDE simulator in `training/`:

1. **1D geometrically nonlinear stiff strings (FDTD / energy-quadratised scheme):** coupled transverse (both polarisations) and longitudinal displacement fields along $x \in [0, L]$, naturally producing exact phantom partials, tension-modulation pitch glides, and spatially varying copper-winding mass/stiffness on bass strings.
2. **Spatially extended hammer & damper contact:** finite-width hysteretic felt hammer interacting over multiple grid points (producing natural contact dynamics and re-strikes on vibrating strings) and spatially distributed felt dampers.
3. **2D orthotropic ribbed soundboard plate + bridge (FEM or FDTD):** Sitka spruce plate ($E_L, E_R, G_{LR}, \nu, \rho$, variable thickness), spruce ribs, maple/beech bridge, and clamped/simply-supported rim — yielding physically derived bridge mobility $Y_b(\omega)$, soundboard modal basis, and near-field acoustic radiation (Rayleigh integral / dipole-monopole radiation, or optional 3D acoustic box).
4. **Teacher & extractor outputs:** export (a) exact high-resolution audio renders of single notes, chords, and restrikes, (b) derived soundboard modal tables / stereo IRs for the live modal and waveguide engines, and (c) MIT-licensed teacher datasets when driven purely by [[t-096-piano-from-published-physical-measurements|T-096]]'s literature constants.

## Decisions (proposed, waiting for the maintainer)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Discretisation method | (a) **Energy-conserving FDTD for 1D nonlinear strings + FEM (or finite-difference orthotropic plate) for the 2D ribbed soundboard + Rayleigh-integral acoustic radiation (no 3D air mesh in v1)**; (b) Full 3D acoustic FEM/FDTD box from day one | **(a)**: 3D air meshes multiply runtime by 100×+; Rayleigh integral from 2D plate velocity already gives realistic stereo radiation at practical offline Julia speeds |
| **D2** | Where it lives | (a) **Julia-only offline module in `training/` (never in Rust live plugin); feeds the existing `model.safetensors` / teacher pipeline**; (b) Rust offline binary | **(a)**: matches ADR-0003 (modelling & teaching in Julia) and leverages Julia's sparse linear algebra / GPU/SIMD ecosystem |
| **D3** | First milestone | (a) **Single nonlinear 1D bass string (e.g. A0, C2) + 2D ribbed soundboard plate coupling, verified by discrete energy conservation ($E(t)$ non-increasing to machine precision)**; (b) All 88 keys immediately | **(a)**: proves numerical stability, exact pitch-glide & phantom-partial physics, and realistic board IR extraction before scaling to 88 keys |
| **D4** | Relation to live models | (a) **Used both to validate live approximations (e.g. T-060 phantoms, T-058 modal coupling) and to generate MIT-clean training renders & board IRs from T-096's physical constants**; (b) Standalone research script only | **(a)**: directly upgrades the whole toolbox |
| **D5** | Licence | (a) **MIT when driven by T-096 literature geometry (zero recordings); CC BY 4.0 if calibrated to Salamander** | **(a)** |

## Done when

- Written PDE formulation, discrete energy-balance proof, and runtime/memory estimate for rendering an 88-key teacher grid on a workstation.
- Working Julia prototype of the coupled 1D nonlinear string + 2D orthotropic ribbed soundboard plate passing exact discrete energy-conservation tests, with rendered bass/mid/treble comparison clips and an extracted board IR tested inside the live engine.
