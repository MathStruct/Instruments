---
title: "Roadmap — physical instruments first (piano, then three more), the synthesizer last"
---
# Roadmap — physical instruments first (piano, then three more), the synthesizer last

## Project 1 — the physical-model piano ([[spec-001-physical-piano|Spec 001]])

A piano made purely by physical modelling, explained step by step in the [[piano-00-overview|piano series]] and fitted to recordings in Julia.

| Milestone | Content | Pages |
| --- | --- | --- |
| M1 Analysis | datasets, per-note analysis in Julia, parameter curves across the keyboard | [[piano-12-fitting-to-recordings\|12]] |
| M2 Reference model | modal piano in Julia (offline), golden vectors | [[piano-01-the-ideal-string\|01]]–[[piano-07-unisons-and-coupled-strings\|07]], [[piano-13-real-time-implementation\|13]] |
| M3 Real-time stage 1 | Rust modal strings, precomputed hammer, dampers, soundboard convolution; CLAP plugin with egui GUI | [[piano-13-real-time-implementation\|13]] |
| M4 Real-time stage 2 | coupled hammer, pedals and sympathetic resonance, noises, phantom partials (pedals: T-010, done; the rest T-056–T-060) | [[piano-05-the-hammer\|05]], [[piano-08-nonlinear-string\|08]]–[[piano-10-mechanical-noises\|10]] |
| M5 Fit and validate | differentiable refinement, MAESTRO validation, listening tests | [[piano-12-fitting-to-recordings\|12]] |
| M6 Standalone and remote | `crates/params` (earlier: before the editor grows), standalone app for PC and Raspberry Pi, egui web remote over Wi-Fi (Dioxus as fallback), Bluetooth LE MIDI; quality levels for the Pi | [[standalone-and-remote-control\|Standalone and remote]] |

## After the piano — more physical instruments

Only once the piano is **completely finished**, the same steps (own spec, explanatory series, analysis and fitting, reference model, real-time engine, plugin) for, in this order: an **electric piano** (T-031: Rhodes, Wurlitzer and Clavinet, tasks [[backlog-electric-piano|E-001 to E-028]]), a **Hammond organ** (T-032), a **pipe organ** (T-033). All of them come before Project 2.

**Exception:** the maintainer had all of them started in parallel (2026-12-23), each on its own branch: the pipe organ, from published physics without recordings ([[spec-005-pipe-organ|Spec 005]], tasks on [[backlog-organ-pipes|Organ pipes]]), the [[backlog-hammond-organ|Hammond organ]] with two [[backlog-combo-organ|combo organs]], and the electric piano. [[t-133-assemble-the-instruments|T-133]] puts them together.

## Project 2 — the synthesizer ([[spec-002-synthesizer|Spec 002]], last priority)

Starts after all physical instruments. The synthesizer is the **second implementation variant of each instrument**: piano, electric piano, Hammond organ and pipe organ rebuilt from oscillators, modulating functions and systems, and learned SSM blocks, with a **UI in which these blocks are editable**; each is compared with its physical model. Project 1's fitting pipeline, model-file format and golden-vector tests are reused, and its residuals (what the physical model misses) are natural training targets for SSM components.

## Not planned

An Android or iOS app ([[adr-0008-standalone-instrument-with-web-remote|ADR-0008]]): phones are browser remotes of a standalone instrument on a PC or Raspberry Pi.
