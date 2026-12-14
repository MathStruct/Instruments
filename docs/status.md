---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-091-precomputed-hammer-pulses|T-091]] done (2026-12-14). The v11 model cuts Pi 3 attack time by 24%. Post-contact cost is still 4.5× real time on the 10-note chord. Keep it for renders. See [[t070-variants|scorecard]].

## Next task

Review [[t-087-physical-model-as-teacher|T-087]] with the maintainer. The remaining Pi cost is sustained string processing. D1–D4 are proposals awaiting decisions.

**Read for that** — [[t-087-physical-model-as-teacher|T-087]] and its reading list, [[t070-variants|T-070 variants]].

## Hints for the next session

- Use normal scheduling on isolated core 3. The Pi rebooted during a FIFO attempt. T-055 B still needs USB audio.
- Cross-build locally and run one measurement at a time on the Pi. The Pi checkout has older sources and untracked results. Keep benchmark files separate.
- T-091 listening (fitted and pulse) is pending in `data/t022/t091-2026-12-14/listening/`. Check soft pedal and restrikes.
- T-092 listening is pending in `data/t022/t092-2026-12-13/` and `t070-2026-12-13/`.
- After the listening answers: if `attack-t063` wins, T-063's attack replaces the refitted one in the physical model; if `no-phantom` shows no loss, it becomes the low quality setting's phantom amount on the Pi (T-070 D6 table).
- `t022_eval.jl listening --models NAME=DIR@VARIANT` gives each model its own variant. Ten MAESTRO pieces is the protocol; `--maestro 50` takes about an hour.
- New editor text: a label with a description goes in `ui_texts!`, any other visible string in `ui_strings!` in the showing crate's namespace; add both translations or the catalogue test fails. Catalogue texts (English too) must be Latin-1: no `…`, no `−`.
- After a change to `zh-Hans.toml`, a character outside GB 2312 level 1 fails `the_subset_covers_chinese_text_and_native_name`: download `LXGWWenKaiScreen.ttf` (github.com/lxgw/LxgwWenKai-Screen releases) and run `scripts/subset-cjk-font.sh <path>`.
- The header is full: anything new in it must pass `the_header_fits_at_every_size_and_shows_the_model_name_only_when_wide`.
- `release-test` holds a throwaway commit with version `20261213.1.0` (T-084's check); never tag it.
- egui `Area` popups: the first frame is an invisible sizing pass; GUI tests must run one more frame before clicking into one.
- Codex's sandbox cannot run X11, the Nix daemon or clap-validator's subprocess mode; run the gates in nix, the smoke test and the validator yourself.
- The T-090 DAW check of the editor keyboard's right-click and Enter popup is with the maintainer.
