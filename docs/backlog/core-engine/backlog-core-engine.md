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
| T-027 | Spike (GO, 2026-12-15), then build: the egui editor as web remote (WebAssembly) over WebSocket served by the standalone app; pairing code — [[t-027-egui-web-remote\|page]] | rust, web | T-026 | in progress (step 2) |
| [[t-079-ssm-reverb\|T-079]] | Plan: a state-space-model reverb as an opt-in alternative to convolution | julia, rust, dsp | T-076, T-078 | open (planning) |
