---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-084-date-release-tags|T-084]] is done: release tags are `YYYYMMDD.N`, the workspace version `YYYYMMDD.N.0` is shown as `YYYYMMDD.N` (plugin descriptor, `--version`, archive names, `Info.plist`), `cargo xtask check-tag` checks format, a real date not after today (UTC) and the version, and `cargo xtask release-version` writes today's date and the next free N into `Cargo.toml` and `Cargo.lock`. Codex implemented, GLM reviewed (no defects); a `release-test` run built date-named archives on all four platforms. `release-test` now holds a throwaway commit with version `20261213.1.0`; it is a scratch branch, never tag it. The workspace version is still `0.1.0`; cutting the first release ([[releases|Releases]]) is the maintainer's.

## Next task

If the Pi 3 is reachable (`ssh pi true`), [[t-078-room-in-the-products|T-078]] part C's measurement. If the maintainer has decided [[t-090-note-settings-from-a-right-click-on-a-key|T-090]]'s D1–D3, T-090. Otherwise the next open task in `docs/backlog/backlog.md`.

**Read for that:** the chosen task's page and the pages under its *Read for that*.

## Hints for the next session

- New editor text: a label with a description goes in `ui_texts!`, any other visible string in `ui_strings!` in the showing crate's namespace; add both translations or the catalogue test fails. Catalogue texts (English too) must be Latin-1: no `…`, no `−`.
- After a change to `zh-Hans.toml`, a character outside GB 2312 level 1 fails `the_subset_covers_chinese_text_and_native_name`: download `LXGWWenKaiScreen.ttf` (github.com/lxgw/LxgwWenKai-Screen releases) and run `scripts/subset-cjk-font.sh <path>`.
- The header is full: anything new in it must pass `the_header_fits_at_every_size_and_shows_the_model_name_only_when_wide` (no overlap at 480–2560 points in every language).
- agy (Gemini) quota was used up on 2026-12-13 (resets about 10 h later); GLM took the review.
- Codex's sandbox cannot run X11, the Nix daemon or clap-validator's subprocess mode; run the smoke test and the validator yourself.
