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
| [[t-079-ssm-reverb\|T-079]] | Plan: a state-space-model reverb as an opt-in alternative to convolution | julia, rust, dsp | T-076, T-078 | open (D1(a) listening pack & Pi 3 bench done; waiting for maintainer) |
| [[t-107-model-selector-and-comparison-toolbox\|T-107]] | Plan: model-kind selector, external model loading, A/B switcher, and unified modelling comparison toolbox | rust, gui, plugin, standalone, docs | ADR-0010, T-070, T-030, T-027 | open (planning, D1–D5 proposed) |
