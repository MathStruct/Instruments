---
title: "T-101 — Plan: Wave Digital Filter (WDF) and Port-Hamiltonian (PHS) passive physical blocks"
---
# T-101 — Plan: Wave Digital Filter (WDF) and Port-Hamiltonian (PHS) passive physical blocks

**Status:** open (planning; D1–D5 proposed, waiting for the maintainer) · **Area:** julia, rust, dsp, piano · **Depends on:** [[t-058-physical-strings|T-058]] (done), [[t-067-rust-physical-engine|T-067]] (done), [[adr-0010-interchangeable-model-kinds|ADR-0010]] (accepted)

**Read for that:** [[piano-05-the-hammer|Piano 05]], [[piano-06-bridge-and-soundboard|Piano 06]], [[piano-09-dampers-pedals-sympathetic|Piano 09]], [[t-058-physical-strings|T-058]], [[t-067-rust-physical-engine|T-067]], [[electric-piano-08-preamp-amplifier-and-speaker|Electric piano 08]], [[hammond-organ-08-preamp-expression-and-overdrive|Hammond organ 08]], [[pipe-organ-04-the-flue-jet-and-labium|Pipe organ 04]].

**Why:** Wave Digital Filters (Fettweis; Werner et al.) and Port-Hamiltonian Systems (Falaize & Hélie) discretise nonlinear physical subsystems with **structural passivity** (guaranteed energy stability without arbitrary tuning) and clean modular interconnection. On the piano, they offer an alternative to our Newton-trapezoid hammer/bridge solver — especially for hysteretic/viscoelastic felt contact, nonlinear damper contact, and coupled string–bridge junctions at 48 kHz without heavy oversampling. Equally important for the toolbox: reusable WDF/PHS primitives in `crates/dsp` directly benefit later instruments (electric piano preamps/pickups, Hammond overdrive, pipe-organ reeds/jets).

## What

A **plan and Julia/Rust feasibility spike**:

1. **Piano nonlinear blocks in WDF / PHS (D1):**
   - **Hammer–string contact:** Port-Hamiltonian / WDF hysteretic Hunt–Crossley or Stulov viscoelastic felt port coupled cleanly to modal or waveguide strings (comparing stability and accuracy at 48 kHz vs T-058's Newton-trapezoid and T-093's 2× oversampled `Reference`).
   - **Damper–string contact:** passive nonlinear felt-damper port for realistic half-pedal buzz/chatter and smooth touch-down.
   - **Coupled string–bridge scattering junction:** passive WDF adaptor network connecting strings, bridge impedance, and soundboard modes.
2. **Reusable core primitives (D2):** design small, allocation-free WDF/PHS building blocks (ports, series/parallel adaptors, R-type junctions, passive nonlinearities) that can later live in `crates/dsp` for T-031/T-032/T-033 as well as piano.
3. **Benchmark & comparison:** measure energy conservation, contact-force accuracy vs 4×/8× oversampled reference, and per-sample CPU vs T-067's coupled Newton loop on desktop and Pi 3.

## Decisions (proposed, waiting for the maintainer)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | First piano subsystem to prototype | (a) **Nonlinear hysteretic hammer–string contact + half-pedal damper contact as passive PHS/WDF ports**; (b) Entire piano rewritten as a single WDF tree | **(a)**: targets the exact places where nonlinearity and 48 kHz discretisation error matter most, while plugging into existing modal/waveguide strings |
| **D2** | Framework choice (WDF vs PHS) | (a) **Prototype both on the hammer contact in Julia (WDF wave-variable scattering vs discrete-gradient PHS energy-quadratisation) and compare accuracy, simplicity, and CPU**; (b) Pick one upfront | **(a)**: WDF shines on modular circuit/junction trees; PHS shines on nonlinear mechanical potentials like felt hysteresis |
| **D3** | Code home when promoted | (a) **Generic passive port primitives in `crates/dsp`, piano blocks in `crates/piano` (selectable engine variant or model kind per T-070/ADR-0010)**; (b) Piano-only | **(a)**: directly reusable for electric piano, Hammond, and pipe organ |
| **D4** | Validation criteria | (a) **Passivity (zero energy creation for any velocity/restrike/sample rate 44.1–192 kHz), hammer force error vs Reference, half-pedal realism, and desktop/Pi CPU** | **(a)** |
| **D5** | Scope of this task | (a) **Plan + Julia spike + Rust microbenchmark first; full engine integration in a follow-up task** | **(a)** |

## Done when

- Written WDF & PHS formulations for the hammer contact, damper contact, and bridge junction, with stability proofs.
- Julia prototype comparing WDF, PHS, and T-058 Newton-trapezoid against an 8× oversampled reference across velocities and restrikes, plus a cost/reuse recommendation for `crates/dsp`.
