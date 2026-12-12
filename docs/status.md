---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

The maintainer accepted every proposed decision of T-080–T-084 (2026-12-12). [[t-080-short-labels-and-hover-descriptions|T-080]] is done. Each control shows a short label, and its description on hover and after Tab. `ParamDesc` has `key`, `short` and `description`, and host names are unchanged. The other controls take their texts from one `texts` table per crate (`instruments_gui::UiText`). Keys follow `param.` / `note.` / `string.` / `ui.<crate>.`, with English inline as the source. A test fails for any undescribed control. Codex implemented it. A GLM review raised two points, and both were fixed: the texts must stay within Latin-1, and a clicked text field kept its tooltip open. The hover check in a DAW is under *Left over* in [[backlog|Backlog]].

## Next task

[[t-081-localisation|T-081]] Localisation (English, German, Simplified Chinese): a TOML catalogue per language checked against T-080's `text_pairs()`, the language stored per user with the system locale as the default, and a Noto Sans SC subset. All decisions are made. If the Pi 3 is reachable (`ssh pi true`), [[t-078-room-in-the-products|T-078]] part C's measurement can go first.

**Read for that:** [[t-081-localisation|T-081]] (including *Notes from T-080*), [[t-080-short-labels-and-hover-descriptions|T-080]] (*Outcome*), [[spec-003-piano-editor|Spec 003]] (*Control text*).

## Hints for the next session

- T-080's catalogue test (`crates/plugin/src/gui/tests.rs`, `editor_catalogues_have_unique_keys_and_valid_text`) asserts Latin-1 and a 106-point label width at the default font; T-081 has to make both rules per language.
- `ssh pi` did not resolve on 2026-12-12 (no host entry or the Pi is off). T-078 part C's Pi steps: the T-078 page, *Part C plan*.
- The worktrees `../Instruments-codex` and `../Instruments-vibe` hold old uncommitted changes. T-080 used `../Instruments-t080`, and its review used `../Instruments-t080-review`; both can be removed.
