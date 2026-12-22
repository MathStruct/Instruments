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
| [[t-118-notes-across-engine-swaps\|T-118]] | Notes played during an engine swap: lost under the pedal, or up to 34 dB too loud | rust, piano, plugin, standalone (bug) | — | implemented (2026-12-22; review pending) |
| [[t-119-midi-and-clap-conformance\|T-119]] | MIDI and CLAP conformance: tail, All Notes Off, high-resolution velocity | rust, plugin, standalone | — | implemented 2026-12-22, review pending |
| [[t-120-standalone-midi-timing\|T-120]] | Standalone MIDI at its time within the block | rust, standalone | — | open (proposed) |
| [[t-121-reverb-crate\|T-121]] | A reverb crate of its own: true stereo, adjustable, after the instrument | rust, dsp, julia, plugin, standalone | T-122 (steps 1–2) | open (proposed) |
| [[t-122-engine-structure-before-new-kinds\|T-122]] | Engine structure before the next model kind or instrument | rust, architecture | — | open (proposed) |
| [[t-123-events-for-the-next-instruments\|T-123]] | Performance events the next instruments need | rust, architecture | T-122 | open (proposed) |
| [[t-124-standalone-recorder-and-player\|T-124]] | Record and play back in the standalone app | rust, gui, standalone | — | open (proposed) |
| [[t-125-sound-and-speed-regression-check\|T-125]] | A regression check for sound and speed | ci, rust, julia | — | open (proposed) |
| [[t-132-green-gates-on-every-machine\|T-132]] | A green gate on every machine: exact floats in Julia, a 50 ms deadline in Rust | julia, rust, ci (bug) | — | implemented (2026-12-22; review pending) |
