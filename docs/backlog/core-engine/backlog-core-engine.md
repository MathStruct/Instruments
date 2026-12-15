---
title: "Core engine (shared by all instruments) — open tasks"
aliases: ["backlog/platform/backlog-platform"]
---
# Core engine (shared by all instruments) — open tasks

Workspace, `crates/params`, model-file tooling, CI, packaging, standalone app. Used by every instrument.

**Pages:** [[overview|Overview]] · [[plugin-formats|Plugin formats]] · [[model-pipeline|Model pipeline]] · [[testing-and-evaluation|Testing and evaluation]] · [[toolchain|Toolchain]] · [[releases|Releases]] · [[standalone-and-remote-control|Standalone and remote]]

Done tasks: [[done|Done]]. The rules: [[backlog|Backlog]].

| Task | What | Area | Depends on | Status |
| --- | --- | --- | --- | --- |
| T-027 | Spike, then build: the egui editor as web remote (WebAssembly) over WebSocket served by the standalone app; pairing code; fallback Dioxus — [[t-027-egui-web-remote\|page]] | rust, web | T-026 | open |
| T-028 | Raspberry Pi 3: cross-build (Nix), USB audio interface, latency measurements, quality levels, Wi-Fi hotspot mode, Bluetooth LE MIDI — [[t-028-raspberry-pi-3\|page]] | rust, ops | T-026, T-011 | in progress (steps 1–3 done; step 4 decision ready) |
| [[t-079-ssm-reverb\|T-079]] | Plan: a state-space-model reverb as an opt-in alternative to convolution | julia, rust, dsp | T-076, T-078 | open (planning) |
