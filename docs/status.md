---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-082-midi-mapping-per-control|T-082]] is done: a right click on any control learns a MIDI CC, pitch bend or channel pressure (pedal CCs only after a confirmation) and sets invert, range, channel, toggle/momentary and pick-up. The map is per user (`<data dir>/Instruments/<instrument>/MIDI map.toml`, shared with the standalone app, merged on save) with an optional per-project map in the state's `MIDI` section. The audio thread gets prebuilt tables through lock-free rings and sends mapped values to the host as live parameter events. Codex implemented, GLM reviewed; validator and X11 smoke test pass. [[t-090-note-settings-from-a-right-click-on-a-key|T-090]] (note settings from a right click on a key) is in the backlog, waiting for decisions.

## Next task

[[t-083-transpose-and-octave|T-083]] Transpose and octave buttons; its decisions are made. If the Pi 3 is reachable (`ssh pi true`), [[t-078-room-in-the-products|T-078]] part C's measurement can go first. If the maintainer has decided T-090's D1–D3, it can go before T-083.

**Read for that:** [[t-083-transpose-and-octave|T-083]] and the pages under its *Read for that*.

## Hints for the next session

- New editor text: a label with a description goes in `ui_texts!`, any other visible string in `ui_strings!` in the showing crate's namespace; add both translations or the catalogue test fails. German must be Latin-1 (no `…`).
- After a change to `zh-Hans.toml`, a character outside GB 2312 level 1 fails `the_subset_covers_chinese_text_and_native_name`: download `LXGWWenKaiScreen.ttf` (github.com/lxgw/LxgwWenKai-Screen releases) and run `scripts/subset-cjk-font.sh <path>`.
- MIDI in the plugin: the fixed pedals and 120/121/123 stay in `audio.rs`'s MIDI branch; any CC 0–119, bend and pressure then go through `map_midi`. A key remap (T-083) belongs before `strike`, not in the mapper.
- Codex's sandbox cannot run X11, the Nix daemon or clap-validator's subprocess mode; run the smoke test and the validator yourself.
