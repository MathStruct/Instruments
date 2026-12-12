---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-089-translate-the-remaining-editor-text|T-089]] is done: the editor shows no English in German or Chinese except names, the host's parameter names and value text, and OS or parser error details. One-string texts use `ui_strings!` (`UiString::text`/`fill`), value labels are `<ns>.<key>.value.<n>`, units `unit.<slug>`; both catalogues have 364 keys. German now fits the Edit dock at 480 × 360, guarded by a layout test per language. At the maintainer's request the Chinese font is now a calligraphic one: a subset of LXGW WenKai Screen, renamed *Instruments Kai SC* because its OFL reserves the name. Codex implemented, GLM reviewed twice.

## Next task

[[t-082-midi-mapping-per-control|T-082]] MIDI mapping per control: right click to learn, forget, invert or limit, with a lock-free CC table. All decisions are made. If the Pi 3 is reachable (`ssh pi true`), [[t-078-room-in-the-products|T-078]] part C's measurement can go first.

**Read for that:** [[t-082-midi-mapping-per-control|T-082]] and the pages under its *Read for that*.

## Hints for the next session

- New editor text: a label with a description goes in `ui_texts!`, any other visible string in `ui_strings!` in the showing crate's namespace; add both translations or the catalogue test fails. A heading needs a `group_text` entry.
- After a change to `zh-Hans.toml`, a character outside GB 2312 level 1 fails `the_subset_covers_chinese_text_and_native_name`: download `LXGWWenKaiScreen.ttf` (github.com/lxgw/LxgwWenKai-Screen releases) and run `scripts/subset-cjk-font.sh <path>`.
- German is tight: 106 points for labels, 150 for value labels, and the 480 px Edit dock; the tests name the offender.
- Codex's sandbox cannot run X11, the Nix daemon or clap-validator's subprocess mode; run the smoke test and the validator yourself.
