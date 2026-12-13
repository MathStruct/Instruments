---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-083-transpose-and-octave|T-083]] is done: *Oct -*, a transpose value (−48…+48) and *Oct +* in the editor's header shift incoming host and MIDI notes before the instrument (a key remap, so a Scala tuning moves with it); a note-off goes to the key its note-on sounded, and shifted keys outside the instrument are dropped. Saved in the project (`TRNS` section), not a CLAP parameter; the standalone app reads `[midi] transpose`. The editor's own keys are not shifted. To make room, the header shows the model's name only in *Wide* windows. Codex implemented, GLM reviewed; validator and X11 smoke test pass. The DAW checks (octave buttons, a chord held while transposing, a Scala tuning) are the maintainer's.

## Next task

[[t-084-date-release-tags|T-084]] Release tags `YYYYMMDD.N`; its decisions are made. If the Pi 3 is reachable (`ssh pi true`), [[t-078-room-in-the-products|T-078]] part C's measurement can go first. If the maintainer has decided [[t-090-note-settings-from-a-right-click-on-a-key|T-090]]'s D1–D3, it can go before T-084.

**Read for that:** [[t-084-date-release-tags|T-084]] and the pages under its *Read for that*.

## Hints for the next session

- New editor text: a label with a description goes in `ui_texts!`, any other visible string in `ui_strings!` in the showing crate's namespace; add both translations or the catalogue test fails. Catalogue texts (English too) must be Latin-1: no `…`, no `−`.
- After a change to `zh-Hans.toml`, a character outside GB 2312 level 1 fails `the_subset_covers_chinese_text_and_native_name`: download `LXGWWenKaiScreen.ttf` (github.com/lxgw/LxgwWenKai-Screen releases) and run `scripts/subset-cjk-font.sh <path>`.
- The header is full: anything new in it must pass `the_header_fits_at_every_size_and_shows_the_model_name_only_when_wide` (no overlap at 480–2560 points in every language).
- Codex's sandbox cannot run X11, the Nix daemon or clap-validator's subprocess mode; run the smoke test and the validator yourself.
