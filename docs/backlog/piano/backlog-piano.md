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
| [[t-085-models-from-maps-and-maestro\|T-085]] | Physical models fitted from MAPS (both setups) and MAESTRO (one year first); unrecorded keys and velocities from the fit's curves; separate CC BY-NC-SA downloads | julia, data, piano | T-061, T-014 | open (D1–D5 proposed) |
| [[t-086-keys-outside-the-instruments-range\|T-086]] | *Key range* option: keys beyond A0–C8 extrapolated by Julia into the model file (physical only) | julia, rust, piano | T-061 | open (D1–D5 proposed) |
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
| [[t-115-literature-pianos-listening-and-scores\|T-115]] | Literature pianos (T-096): listening clips and acceptance per design, the hybrid's T-022/T-066 scores against Salamander | julia, piano, docs | T-096, T-116 (done), T-022, T-066 | open (clips & scores ready; listening verdict pending) |
| [[t-126-bridge-and-radiation-per-key\|T-126]] | The bridge and the radiation of each key: a place on the soundboard | julia, rust, piano | T-099 or measured data for the shapes (to decide) | open (proposed) |
| [[t-127-damper-motion-and-release-velocity\|T-127]] | Dampers that move: release speed, position and felt | julia, rust, piano | T-123 (release velocity) | open (proposed) |
| [[t-128-lid-and-microphone-position\|T-128]] | Lid and microphone position (Spec 001's missing controls) | julia, rust, gui, piano | T-126, T-077 | open (proposed) |
| [[t-129-exact-block-wise-bridge\|T-129]] | Solve the bridge per block instead of per sample | rust, dsp, piano | T-091, T-092 (done) | open (proposed) |
| [[t-130-strike-to-strike-variation\|T-130]] | No two strikes alike | rust, piano | — | open (proposed) |
| [[t-131-duplex-scale-and-pitch-glide\|T-131]] | Duplex scale and pitch glide: measure, then decide | julia, piano, docs | — | open (proposed) |
