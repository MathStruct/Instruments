---
title: "Platform (shared by all instruments) — open tasks"
---
# Platform (shared by all instruments) — open tasks

Workspace, `crates/params`, model-file tooling, CI, packaging, standalone app. Used by every instrument.

**Pages:** [[overview|Overview]] · [[plugin-formats|Plugin formats]] · [[model-pipeline|Model pipeline]] · [[testing-and-evaluation|Testing and evaluation]] · [[toolchain|Toolchain]] · [[releases|Releases]] · [[standalone-and-remote-control|Standalone and remote]]

Done tasks: [[done|Done]]. The rules: [[backlog|Backlog]].

| Task | What | Area | Depends on | Status |
| --- | --- | --- | --- | --- |
| T-017 | Zero-latency non-uniform partitioned convolution (fallback: reported latency); not needed by the measured model (T-012) nor by T-058, which chose a modal soundboard (D1 a); wanted for [[t-070-model-variants-and-selector\|T-070]]'s convolution-soundboard variant, external measured responses, and the pipe organ's room (Pipe organ 14) | rust | T-003 | open |
| T-021 | CI: gates, golden vectors, `clap-validator`, `cargo deny`, benchmarks (reported), Julia tests; `nix develop .#pure` with Cachix ([[testing-and-evaluation\|Testing and evaluation]]) | ci | T-003, T-004 | in progress (Rust + Julia gates on Actions, without Nix) |
| [[t-071-one-plugin-for-all-instruments\|T-071]] | One plugin and one standalone app for all instruments ([[adr-0009-one-plugin-and-one-app-for-all-instruments\|ADR-0009]]): instrument-free plugin crate, the piano as an instrument crate, shared crates, state envelope, one bundle; Julia modules sorted (D1–D5 proposed) | rust, julia, docs | T-009, T-025 | open |
| T-023 | Packaging and releases: bundles for three platforms, GitHub Releases, Nix package, macOS ad-hoc signing ([[releases\|Releases]]) | ci | T-009, T-071 | open |
| T-026 | Standalone app (`crates/standalone`): `cpal` audio, `midir` MIDI, the engine, settings file; Linux first ([[standalone-and-remote-control\|Standalone and remote]]) | rust | T-025, T-008, T-071 | open |
| T-027 | Spike, then build: Dioxus web remote over WebSocket served by the standalone app; pairing code; fallback plain HTML/JS | rust, web | T-026 | open |
| T-028 | Raspberry Pi 3: cross-build (Nix), USB audio interface, latency measurements, quality levels, Wi-Fi hotspot mode, Bluetooth LE MIDI — [[t-028-raspberry-pi-3\|page]] | rust, ops | T-026, T-011 | in progress (steps 1–2) |
| T-055 | Profiling on the Raspberry Pi 3: whole engine offline, an A53-tuned kernel, clock and throttling logged; after T-026 the real-time callback (worst case, xruns) — [[t-055-profiling-on-the-raspberry-pi-3\|page]] | rust, piano | T-028 (steps 1–2), T-008; part B: T-026 | in progress — part A done (engine RTF 0.887 / worst block 208 % on one core; K = 6/8 rejected; clock 1.2 GHz unthrottled) |
