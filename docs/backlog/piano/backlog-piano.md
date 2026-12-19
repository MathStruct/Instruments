---
title: "Piano — open tasks"
---
# Piano — open tasks

The physical-model piano.

**Pages:** [[spec-001-physical-piano|Spec 001]] · [[spec-003-piano-editor|Spec 003 (editor)]] · [[piano-00-overview|Piano series]] · [[piano-model-file|Piano model file]]

**Working notes** (drivers, engine, editor, data): [[piano-notes|Piano notes]].

Done tasks: [[done|Done]]. The rules: [[backlog|Backlog]].

| Task | What | Area | Depends on | Status |
| --- | --- | --- | --- | --- |
| [[t-085-models-from-maps-and-maestro\|T-085]] | Physical models fitted from MAPS (both setups) and MAESTRO (one year first); unrecorded keys and velocities from the fit's curves; separate CC BY-NC-SA downloads | julia, data, piano | T-061, T-014 | in progress (D1–D8 accepted) |
| [[t-086-keys-outside-the-instruments-range\|T-086]] | *Key range* option: keys beyond A0–C8 extrapolated by Julia into the model file (physical only) | julia, rust, piano | T-061 | in progress (D1–D8 accepted) |
| [[t-095-physical-units-in-editor-and-model\|T-095]] | Relate editor and piano parameters as closely as possible to physical quantities and units | rust, piano, plugin, gui, docs | T-068, T-080, T-089 | in progress (D1–D8 accepted) |
| [[t-096-piano-from-published-physical-measurements\|T-096]] | First-principles physical piano built from published acoustics-literature measurements (MIT-licensed model) | julia, data, piano, docs | T-058, T-060, T-067 | in progress (five models on `main`, reviewed; listening, the hybrid's T-022/T-066 scores open; culling → T-114) |
| [[t-097-spectral-modelling-piano\|T-097]] | Plan: a spectral-modelling piano kind (SMS sinusoids + residual, oscillator bank vs IFFT), trained on physical-model renders | julia, rust, piano | T-093, T-094, ADR-0010 | open (planning, D1–D5 proposed) |
| [[t-098-digital-waveguide-piano\|T-098]] | Plan: digital waveguide (DWG) and commuted-synthesis piano kind (fast physical modelling, cost independent of partial count) | julia, rust, piano | ADR-0010, T-070, T-093 | open (planning, D1–D5 proposed) |
| [[t-099-fdtd-fem-offline-teacher-piano\|T-099]] | Plan: offline FDTD/FEM PDE piano (1D nonlinear strings + 2D ribbed spruce soundboard) as gold-standard physical teacher | julia, piano, docs | T-096, T-087, T-093 | open (planning, D1–D5 proposed) |
| [[t-100-functional-transformation-method-piano\|T-100]] | Plan: Functional Transformation Method (FTM) for spatially inhomogeneous wound bass strings and localised felt dampers | julia, rust, piano | T-058, T-096, ADR-0010 | open (planning, D1–D5 proposed) |
| [[t-101-wdf-and-port-hamiltonian-piano\|T-101]] | Plan: Wave Digital Filter (WDF) and Port-Hamiltonian (PHS) passive physical blocks (hammer, damper, bridge; reusable in `crates/dsp`) | julia, rust, dsp, piano | T-058, T-067, ADR-0010 | open (planning, D1–D5 proposed) |
| [[t-102-wavetable-and-source-filter-piano\|T-102]] | Plan: ultra-performant wavetable, spectral-morphing, and source–filter (LPC/body) piano kinds | julia, rust, piano | ADR-0010, T-093 | open (planning, D1–D5 proposed) |
| [[t-103-ddsp-learnable-oscillator-piano\|T-103]] | Plan: DDSP / learnable-function oscillator + filtered-noise piano kind | julia, rust, piano | ADR-0010, T-093, T-094 | open (planning, D1–D5 proposed) |
| [[t-104-ssm-piano\|T-104]] | Plan: State-Space Model (SSM) piano kind (structured diagonal linear & shallow nonlinear SSMs) | julia, rust, dsp, piano | ADR-0010, T-079, T-093 | open (planning, D1–D5 proposed) |
| [[t-105-neural-audio-piano\|T-105]] | Plan: black-box neural audio piano (causal GRU / FiLM-TCN / WaveNet, standalone & hybrid body) | julia, rust, piano | ADR-0010, T-093 | open (planning, D1–D5 proposed) |
| [[t-106-neural-latent-codec-piano\|T-106]] | Plan: real-time neural latent / codec piano (RAVE-style causal multiband PQMF autoencoder) | julia, rust, piano | ADR-0010, T-093 | open (planning, D1–D5 proposed) |
| [[t-109-missing-string-energy\|T-109]] | String energy the measured model lacks, uncovered by T-108: partials above 60 at A0–D#1 (8–21 dB above 2 kHz), the first 100 ms at D#7–C8 (4 dB). A0–C2 fixed as model version `2026-12-17` (partials on their lines, up to 5 kHz); F#3–C8's first 100 ms as `2026-12-18` (a fast partial 1) | julia, rust, piano | T-108 | open (both fixed, `2026-12-18` the default; C8's whole note left) |
| [[t-114-golden-parity-without-culling\|T-114]] | Golden parity measured with culling off (all models 1e-4); culling's cost pinned by its own test | rust, piano | T-096, T-029 | open |
