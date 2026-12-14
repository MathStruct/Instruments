---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-087-physical-model-as-teacher|T-087]] (D1–D4 accepted) and [[t-093-physical-reference-tier-and-live-budget|T-093]] done (2026-12-14). Offline-only `Reference` tier (`QualityLevel::Reference`, 2× physical oversampling with exact-40-sample 163-tap Kaiser `Decimator`, full 16-sweep Newton hammer ignoring v11 pulses, all sympathetic/phantom modes, no culling, `1e-12`/`1e-9` tails, DAW `RenderMode::Offline` upgrade, `instruments-demos --quality reference` with latency trim) and checked desktop live CPU budget gate (`live_budget_spec` + `pi_passage --check-budget`) are green; live `Ultra` is bit-identical.

## Next task

[[t-094-measured-modal-student-from-reference-renders|T-094]] — First student: render a dense training grid with `instruments-demos eval-notes --quality reference` on `salamander-c5-physical` and refit `measured-modal` on Salamander recordings + teacher renders where recordings are missing, scored strictly on held-out T-022 / T-066.

**Read for that** — [[t-094-measured-modal-student-from-reference-renders|T-094]], [[t-087-physical-model-as-teacher|T-087]], [[t-093-physical-reference-tier-and-live-budget|T-093]], [[t-022-evaluation-protocol|T-022]], [[t-061-fit-and-validate|T-061]], [[piano-notes|Piano notes]].

## Hints for the next session

- Use normal scheduling on isolated core 3 on the Pi; cross-build locally and run one measurement at a time. T-055 B still needs USB audio.
- Listening packs pending with the maintainer: T-091 (`data/t022/t091-2026-12-14/listening/`), T-092 (`data/t022/t092-2026-12-13/`), T-070 (`data/t022/t070-2026-12-13/`).
- `t022_eval.jl listening --models NAME=DIR@VARIANT` gives each model its own variant. Ten MAESTRO pieces is the protocol; `--maestro 50` takes about an hour.
- `instruments-demos eval-notes --quality reference` trims `PianoEngine::latency_samples()` (40 host samples) automatically so teacher WAVs are sample-aligned with Ultra and recordings.
- New editor text: `ui_texts!` (label + description) or `ui_strings!` in the showing crate's namespace, Latin-1 only (no `…`, no `−`), both translations added; non-GB2312 Chinese chars require `scripts/subset-cjk-font.sh`.
- Header is full (must pass `the_header_fits_at_every_size_and_shows_the_model_name_only_when_wide`); egui `Area` popups need an extra sizing frame before clicking; `release-test` is throwaway (never tag).
- Codex's sandbox cannot run X11, the Nix daemon, or `clap-validator` subprocess mode; run those in Nix yourself. T-090 DAW check of the keyboard popup is with the maintainer.
