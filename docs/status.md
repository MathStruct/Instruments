---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-094-measured-modal-student-from-reference-renders|T-094]] done (2026-12-14, listening check pending). Implemented `InstrumentsTraining.Piano.ModalTeacher` + `training/scripts/t094_teach_modal.jl` (`render|fit|select|export|check`, 83 keys × 12 layers via `instruments-demos eval-notes --quality reference` on `salamander-c5-physical/2026-12-10`, leak-free nested CV selecting `delta, λ_vel=1.0, λ_key=0.25`), exported `models/piano/salamander-c5-student/2026-12-14/` (v8, 12 layers, `CC-BY-4.0`, Rust golden parity verified, live desktop `pi_passage` 0.046 vs 0.045 RTF), committed scorecard [[t094-student|T-094 student]] (separated CC BY / CC BY-NC-SA tables) and blinded pack in `data/t022/t094-2026-12-14/`. Shipped plugin default stays on `salamander-c5/2026-12-09/` pending maintainer listening.

## Next task

All accepted piano implementation tasks are done. Choose the next task with the maintainer:
- Review and accept proposals in [[t-085-models-from-maps-and-maestro|T-085]] (MAPS/MAESTRO physical fits), [[t-086-keys-outside-the-instruments-range|T-086]] (keys beyond A0–C8), or [[t-079-ssm-reverb|T-079]] (SSM reverb), **or** start **T-027** (egui web remote for the standalone app).

**Read for that** — [[backlog|Backlog]], plus the chosen task's page (`docs/backlog/piano/` or `docs/backlog/core-engine/`).

## Hints for the next session

- Use normal scheduling on isolated core 3 on the Pi; cross-build locally and run one measurement at a time. T-055 B still needs USB audio; T-094 Pi 3 timing command is in [[t094-student|T-094 student]].
- Listening packs pending with the maintainer: T-094 (`data/t022/t094-2026-12-14/`), T-091 (`data/t022/t091-2026-12-14/listening/`), T-092 (`data/t022/t092-2026-12-13/`), T-070 (`data/t022/t070-2026-12-13/`).
- `t022_eval.jl listening --models NAME=DIR@VARIANT` gives each model its own variant. Ten MAESTRO pieces is the protocol; `--maestro 50` takes about an hour.
- `instruments-demos eval-notes --quality reference` trims `PianoEngine::latency_samples()` (40 host samples) automatically so teacher WAVs are sample-aligned with Ultra and recordings.
- New editor text: `ui_texts!` (label + description) or `ui_strings!` in the showing crate's namespace, Latin-1 only (no `…`, no `−`), both translations added; non-GB2312 Chinese chars require `scripts/subset-cjk-font.sh`.
- Header is full (must pass `the_header_fits_at_every_size_and_shows_the_model_name_only_when_wide`); egui `Area` popups need an extra sizing frame before clicking; `release-test` is throwaway (never tag).
- Codex's sandbox cannot run X11, the Nix daemon, or `clap-validator` subprocess mode; run those in Nix yourself. T-090 DAW check of the keyboard popup is with the maintainer.
