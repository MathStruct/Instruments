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
| T-027 | Spike, then build: Dioxus web remote over WebSocket served by the standalone app; pairing code; fallback plain HTML/JS | rust, web | T-026 | open |
| T-028 | Raspberry Pi 3: cross-build (Nix), USB audio interface, latency measurements, quality levels, Wi-Fi hotspot mode, Bluetooth LE MIDI — [[t-028-raspberry-pi-3\|page]] | rust, ops | T-026, T-011 | in progress (steps 1–2) |
| T-055 | Profiling on the Raspberry Pi 3: whole engine offline, an A53-tuned kernel, clock and throttling logged; after T-026 the real-time callback (worst case, xruns) — [[t-055-profiling-on-the-raspberry-pi-3\|page]] | rust, piano | T-028 (steps 1–2), T-008; part B: T-026 | in progress — part A done (engine RTF 0.887 / worst block 208 % on one core; K = 6/8 rejected; clock 1.2 GHz unthrottled) |
| [[t-078-room-in-the-products\|T-078]] | The room in the demos (best quality), the plugin (off by default) and the standalone app (latency/quality compromise as default) | rust, dsp, plugin, standalone | T-076; B, C: T-017 | in progress (A, B done; C implemented, Pi 3 measurement open) |
| [[t-079-ssm-reverb\|T-079]] | Plan: a state-space-model reverb as an opt-in alternative to convolution | julia, rust, dsp | T-076, T-078 | open (planning) |
| [[t-089-translate-the-remaining-editor-text\|T-089]] | Translate what T-081 left in English: value labels, units, group headings, pedals, legend, messages | rust, gui | T-081 | open |
| [[t-082-midi-mapping-per-control\|T-082]] | Right-click MIDI menu per control: learn, forget, invert, range, channel, toggle/momentary, pick-up; lock-free CC table | rust, gui, plugin, standalone | — | open (D1–D6 decided) |
| [[t-083-transpose-and-octave\|T-083]] | Transpose in semitones and octave buttons; a key remap before the instrument, held notes safe | rust, plugin, gui | — | open (D1–D4 decided) |
| [[t-084-date-release-tags\|T-084]] | Release tags `YYYYMMDD.N`; Cargo version `YYYYMMDD.N.0`; `xtask release-version` | ci, rust | T-023 | open (D1–D2 decided) |
