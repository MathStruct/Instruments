---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-061-fit-and-validate|T-061]] done** (D1–D6 accepted; format v8 unchanged, shipped plugin stays on `measured-modal` pending 3-way blinded listening in `data/t022/t061-2026-12-10/`): built exact chunk-checkpointed discrete reverse-mode adjoint + Implicit Function Theorem Newton hammer differentiation (`InstrumentsTraining.PhysicalFit`, `training/src/PhysicalFit.jl`, `4.99e-8` worst FD across all 22 `NoteGrad` fields) and leakage-free 3-stage Salamander refinement (`training/scripts/t061_refine.jl`, 24 training keys × 6 layers strictly excluding T-022's 5 frozen keys and 4 interior velocity layers, CC BY 4.0 only), refitted 7-key bass `[phantom]` and 24-key D5 `[attack]` with linear dB interpolation, and exported `models/piano/salamander-c5-physical/2026-12-10/`. [[t061-validation|T-061 validation]] (Rust engine): Salamander held-out MRSTFT dropped 7.52 → **6.20 dB** (5-key unseen 7.63 → **6.41 dB**, Spearman $r$ **0.980**), partial envelopes 7.91/9.09 → **5.66/6.50 dB**, centroid MAE 376 → **164 cents** (`A0–B1` **63.2** vs `measured-modal` 178.9), MAESTRO 10-piece aligned MRSTFT 7.75 → **6.60 dB**, and 50-piece MAESTRO band MAE 6.05 → **5.02 dB** (`pedal_down` −2.46 → **−1.25 dB**, `soft_pedal` **−0.22 dB**, `restrike` **+0.01 dB**, `notes_8plus` **−1.17 dB**). DeepSeek V4.1 Flash spec tests, Codex impl, and GLM-5.3 + DeepSeek live-probe reviews (0 high/0 med, 1 low L1 noise-floor fix + regression test) all green: 523 nextest, 128 single-process piano, 14,368 Julia tests.

## Next task

**T-030 (Piano settings export/import from the GUI)** — write the task page first and confirm design decisions with the maintainer before coding (versioned file, validated on load, file I/O off the audio thread, round-tripping all user settings/edits/tunings). Or, if the maintainer prefers, **T-029** (quality levels & cost settings in the engine), **T-024** (multithreading across keys for Raspberry Pi 3 Ultra), or (after taking the blinded T-061 listening test) deciding whether to switch the shipped CLAP plugin default from `measured-modal` to `physical`.

- **Read for that (T-030):** [[spec-003-piano-editor|Spec 003 (editor)]], [[t-019-state-and-presets|T-019]], [[t-020-piano-editor|T-020]], [[t-047-editor-inspector|T-047]], [[t-068-editor-string-scope|T-068]], [[t-049-mts-esp-and-scala|T-049]], [[backlog-piano|Piano backlog]], [[piano-notes|Piano notes]].

## Hints for the next session

Piano drivers, engine, editor and model files: [[piano-notes|Piano notes]] (read only for piano tasks).

- **Small ARM machines (1 GB RAM):** a full `cargo build --release --workspace` OOMs; build only the needed crates with `CARGO_BUILD_JOBS=2` (`-p modal-bench --bin scenario`, `-p instruments-dsp --example pi_passage` build fine, ~3 min each). Heavy gates (clippy, nextest) are best left to CI or a bigger machine; a `-p modal-bench --lib` cargo test is affordable.
- **On the Pi:** log the clock on every measurement run (`scripts/pi-clock-log.sh LOGFILE CMD [ARGS…]`; heatsink, no fan) and pin to the isolated core (`taskset -c 3`); judge worst blocks per run or by percentile. Governor `performance`, `perf`, real-time priority without sudo (`chrt`) and `cyclictest` are set up: [[t-028-raspberry-pi-3|T-028]] *Pi setup*.
- **Data in a cloud session:** use the personal environment **`instruments`** (allows freepats.zenvoid.org, archive.org, pkg.julialang.org …). Then `julia --project=training training/scripts/download.jl salamander` (~2 min). Samples are **faded out** over their last ~1.5 s.
- **Cloud sessions:** use `scripts/nix-develop-git.sh` instead of `nix develop` (same arguments). Run Julia scripts with absolute paths; the wrapper `cd`s to the repo.
- Plugin gates only when Rust plugin code changes (bundle + `clap-validator`; GUI: `scripts/nix-develop-git.sh .#gui-test -c scripts/gui-smoke-test.sh`; if it cannot reach the X server, see [[piano-notes|Piano notes]], *Editor*: start Nix's Xvfb by hand).
- CI runs on every push to `main` and on PRs, not on other branches: check that it is green after pushing (`gh api repos/MathStruct/Instruments/commits/<sha>/check-runs`). Julia ≥ 1.13 is required (`training/Project.toml` compat, `minJulia` in the flake); a change to `training/Project.toml` changes the manifest's `project_hash`, so run `Pkg.resolve()` and commit the manifest with it.
- The git remote reports that the repository moved to `MathStruct/Instruments`; pushes still work.
- `scripts/test-libmts.sh` (dev shell) runs the MTS-ESP client against ODDSound's real `libMTS.so` (cloned into `target/mts-esp`); it is not in CI.
- **Shared machine:** when told to limit cores, use `CARGO_BUILD_JOBS=2`, `nextest -j 2`, `nice`; for helpers `taskset -c 0,1`.
