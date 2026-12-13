---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-084-date-release-tags|T-084]] (release tags `YYYYMMDD.N`, `cargo xtask release-version`; the first release is the maintainer's) and [[t-090-note-settings-from-a-right-click-on-a-key|T-090]] are done. T-090: a right click on a key of the editor's keyboard, in Play or Edit, opens a popup with that note's fields (the inspector's rows), *Reset note* and *Open in the inspector*, without striking the key. egui-baseview 0.9 drops F10 and the Menu key, so in the plugin Enter on the focused keyboard opens it (D3's keys work once the adapter passes them). Codex implemented both, GLM reviewed both. The DAW check of T-090 (right click, Enter, the popup over a host's window) is the maintainer's.

## Next task

If the Pi 3 is reachable (`ssh pi true`), [[t-078-room-in-the-products|T-078]] part C's measurement. Otherwise the next open task in `docs/backlog/backlog.md` whose decisions are made; ask the maintainer for open D's.

**Read for that:** the chosen task's page and the pages under its *Read for that*.

## Hints for the next session

- New editor text: a label with a description goes in `ui_texts!`, any other visible string in `ui_strings!` in the showing crate's namespace; add both translations or the catalogue test fails. Catalogue texts (English too) must be Latin-1: no `…`, no `−`.
- After a change to `zh-Hans.toml`, a character outside GB 2312 level 1 fails `the_subset_covers_chinese_text_and_native_name`: download `LXGWWenKaiScreen.ttf` (github.com/lxgw/LxgwWenKai-Screen releases) and run `scripts/subset-cjk-font.sh <path>`.
- The header is full: anything new in it must pass `the_header_fits_at_every_size_and_shows_the_model_name_only_when_wide` (no overlap at 480–2560 points in every language).
- agy (Gemini) quota was used up on 2026-12-13 (resets about 10 h later); GLM took the reviews.
- `release-test` holds a throwaway commit with version `20261213.1.0` (T-084's check); never tag it.
- egui `Area` popups: the first frame is an invisible sizing pass; GUI tests must run one more frame before clicking into one.
- Codex's sandbox cannot run X11, the Nix daemon or clap-validator's subprocess mode; run the smoke test and the validator yourself.
