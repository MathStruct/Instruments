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
| [[t-120-standalone-midi-timing\|T-120]] | Standalone MIDI at its time within the block | rust, standalone | — | open (proposed) |
| [[t-121-reverb-crate\|T-121]] | A reverb crate of its own: true stereo, adjustable, after the instrument | rust, dsp, julia, plugin, standalone | T-122 (steps 1–2) | open (proposed) |
| [[t-122-engine-structure-before-new-kinds\|T-122]] | Engine structure before the next model kind or instrument | rust, architecture | — | in progress |
| [[t-123-events-for-the-next-instruments\|T-123]] | Performance events the next instruments need | rust, architecture | T-122 | open (proposed) |
| [[t-124-standalone-recorder-and-player\|T-124]] | Record and play back in the standalone app | rust, gui, standalone | — | open (proposed) |
| [[t-125-sound-and-speed-regression-check\|T-125]] | A regression check for sound and speed | ci, rust, julia | — | open (proposed) |
| [[t-133-assemble-the-instruments\|T-133]] | Assemble the instruments built on separate branches into one plugin and app | rust, architecture, docs | the instrument branches | in progress |
| [[t-142-standalone-crackle-under-load\|T-142]] | Standalone crackles under many keys: real-time priority through RealtimeKit, two threads by default on desktop | rust, docs | T-112, T-024 | in progress (implemented 2026-12-22, review and listening pending) |
| [[t-143-midi-assignment-in-the-standalone\|T-143]] | MIDI assignment in the standalone, and pedals that can be inverted | rust, gui, plugin, standalone | T-082, T-112 (done) | A implemented, review pending; B, C proposed |
