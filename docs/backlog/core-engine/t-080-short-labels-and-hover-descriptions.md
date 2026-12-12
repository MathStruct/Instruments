---
title: "T-080 — Short labels on the controls, a longer description on hover"
---
# T-080 — Short labels on the controls, a longer description on hover

**Status:** open (D1–D3 decided by the maintainer 2026-12-12, as proposed) · **Area:** rust, gui, plugin · **Depends on:** — ; before [[t-081-localisation|T-081]]

**Read for that:** [[adr-0006-gui-with-egui|ADR-0006]], [[spec-003-piano-editor|Spec 003]], `crates/params/src/lib.rs` (`ParamDesc`), `crates/gui/src/slider.rs`, `crates/gui/src/controls.rs`, `crates/piano/src/params.rs` (46 parameters).

**Why:** the maintainer wants the editor to show a short name on each control and the full explanation only on hover (2026-12-12). Today `ParamDesc` has one `name`, which is both the label and the host's parameter name, and only a handful of controls carry an `on_hover_text` (the note picker, the zoom, *Rescan*).

## What

1. Every parameter gets a **short label** (what the editor shows, a word or two) and a **description** (one to three sentences: what it does, its range in plain words, what it costs if it costs CPU).
2. Every other control of the editor (buttons, tabs, the inspector's fields, the quality selector, the meters) gets a description too.
3. A hover on a control shows its description after egui's usual delay; also on keyboard focus, so it is reachable without a mouse.
4. The texts are written so [[t-081-localisation|T-081]] can translate them (D3): no text built from pieces at run time.

## Decisions (decided by the maintainer 2026-12-12: the proposals)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Where the texts live | (a) **`ParamDesc` gets `short` and `description` next to `name`; `name` stays what the host shows (CLAP `name` field, automation lanes), `short` is the editor's label; the editor's other controls take their texts from one table per crate**; (b) the editor keeps its own table keyed by parameter id; (c) the host also gets the short label | **(a)**: one source per parameter, a test can check that no parameter lacks a description; host names stay descriptive because hosts show them without context |
| **D2** | Which host name | (a) **keep today's names as the host names**; (b) the host gets the short label | **(a)**: changing host names is free before the first release but they are already the longer form |
| **D3** | How the texts are keyed for T-081 | (a) **each text has a stable key (`param.room_level.short`, `param.room_level.description`); English is the fallback and the source**; (b) English strings as keys (gettext style) | **(a)**: an English wording fix does not orphan the translations |

## Done when

- A test fails for any parameter or editor control without a short label and a description.
- In the editor (GUI smoke test screenshot plus a hover in a DAW), each control shows its short label and its description on hover and on focus.
- [[spec-003-piano-editor|Spec 003]] says the rule.
