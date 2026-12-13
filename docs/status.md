---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-092-uncoupled-strings|T-092]] is done (2026-12-13). Format v10 adds `strings = "uncoupled"` (`coupled_soundboard_modes = 0`) with a block-outer SIMD, single-barrier multithreaded Rust core, fused 2-pass self-term-subtracted passive sympathetic bridge, and contiguous SIMD bass phantom slopes; `t092_uncoupled.jl` fits two-stage fast/slow decays on T-061's split and exports `models/piano/salamander-c5-physical-uncoupled/2026-12-13/`. In [[t070-variants|T-070 variants]], `uncoupled` is a clear D6 finalist: −65% 1T CPU (`0.098` RTF, `0.69 ms` worst block; `0.068` RTF without phantoms) and best Salamander raw (`5.72 dB`), aligned (`5.95 dB`), 0.3–2 s envelope (`6.11 dB`) and MAESTRO band MAE (`4.66 dB`), with darker bass centroid bias (`−148 c`) and expected soft-pedal regression (`+0.96 dB`). Pending: the maintainer's blinded listening (`data/t022/t092-2026-12-13/` and `t070-2026-12-13/`) and the Pi 3 CPU column.

## Next task

The Pi 3 measurements: T-078 part C, T-055 part B and the T-070 / T-092 Pi CPU column (`pi_passage --variant`, including `salamander-c5-physical-uncoupled/2026-12-13`). They need the Pi to be reachable (`ssh pi`). If the Pi is still unavailable or still short of CPU on block 0, go on to [[t-091-precomputed-hammer-pulses|T-091]].

**Read for that:** [[t-055-profiling-on-the-raspberry-pi-3|T-055]], [[t-078-room-in-the-products|T-078]] part C, [[t070-variants|T-070 variants]] (the CPU section).

## Hints for the next session

- After the listening answers: if `attack-t063` wins, T-063's attack replaces the refitted one in the physical model; if `no-phantom` shows no loss, it becomes the low quality setting's phantom amount on the Pi (T-070 D6 table).
- `t022_eval.jl listening --models NAME=DIR@VARIANT` gives each model its own variant. Ten MAESTRO pieces is the protocol; `--maestro 50` takes about an hour.
- New editor text: a label with a description goes in `ui_texts!`, any other visible string in `ui_strings!` in the showing crate's namespace; add both translations or the catalogue test fails. Catalogue texts (English too) must be Latin-1: no `…`, no `−`.
- After a change to `zh-Hans.toml`, a character outside GB 2312 level 1 fails `the_subset_covers_chinese_text_and_native_name`: download `LXGWWenKaiScreen.ttf` (github.com/lxgw/LxgwWenKai-Screen releases) and run `scripts/subset-cjk-font.sh <path>`.
- The header is full: anything new in it must pass `the_header_fits_at_every_size_and_shows_the_model_name_only_when_wide`.
- `release-test` holds a throwaway commit with version `20261213.1.0` (T-084's check); never tag it.
- egui `Area` popups: the first frame is an invisible sizing pass; GUI tests must run one more frame before clicking into one.
- Codex's sandbox cannot run X11, the Nix daemon or clap-validator's subprocess mode; run the gates in nix, the smoke test and the validator yourself.
- The T-090 DAW check of the editor keyboard's right-click and Enter popup is with the maintainer.
