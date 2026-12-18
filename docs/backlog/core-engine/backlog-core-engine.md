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
| [[t-112-standalone-as-a-desktop-app\|T-112]] | `instruments-standalone` as a normal Linux desktop app: plays on any distribution (a Nix-shell build cannot reach the system's PipeWire ALSA plugin; cpal's native PipeWire/Pulse/JACK hosts), opens the egui editor in an eframe window where there is a screen and the web remote where there is none, and a *Setup* page (window and web remote) for audio system, device, rate, buffer and MIDI inputs, saved to `standalone.toml` | rust, standalone, gui, nix | T-026, T-027, T-028 | open (D1–D6 proposed) |
