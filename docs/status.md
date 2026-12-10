---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-030-settings-export-import|T-030]] done** (D1–D6 accepted, D2 = (b); zero new deps; default sound unchanged): built pure in-editor **Presets** overlay (`crates/piano/src/gui/presets.rs`, header pill beside *Details*) reusing T-019's `.inpiano` TOML format v1 to round-trip all 19 parameters, `[model]`, embedded Scala `[tuning]`, `[notes]`, and `[strings]` off the audio thread. Includes Factory & lazily scanned User preset lists (*Rescan*, skipped/error reporting), editable-path Import & Export (`~/` expansion, relative paths resolved inside user presets dir, Windows reserved-name safe slugs), atomic temp-file writes refusing symlinks/non-regular targets, named inline overwrite confirmation (cleared on target/view change), pinned Latin-1 feedback banner, main-thread `apply_snapshot` hop (`ApplyReport`, `HostParams::rescan`, `HostState::mark_dirty`, `HostPresetLoad::loaded`, superseded by host `state.load`/`preset-load`), and `GUI_SMOKE_VIEW=presets`. Claude Sonnet spec tests (28 + 2 `no_alloc`), Codex + GLM-5.3 impl, and Claude Opus read-only review (17 confirmed findings fixed with regression tests) all green: 569 nextest, 174 single-process piano, 14,368 Julia, 38 clap-validator, 7 X11 smoke/capture runs.

## Next task

**T-029 (Quality levels and cost settings in the engine)** — write the task page first and confirm design decisions with the maintainer before coding (culling, separate low partials, $f_\text{max}$, sympathetic multirate, engine rate cap, adaptive quality, offline Ultra via CLAP `render`). Or, if the maintainer prefers, **T-024** (multithreading across keys for Raspberry Pi 3 Ultra) or (after taking the blinded T-061 listening test in `data/t022/t061-2026-12-10/`) deciding whether to switch the shipped CLAP plugin default from `measured-modal` to `physical`.

- **Read for that (T-029):** [[piano-14-computational-cost|Piano 14 (computational cost)]], [[piano-13-real-time-implementation|Piano 13]], [[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]], [[t-055-profiling-on-the-raspberry-pi-3|T-055]], [[t-025-crates-params|T-025]], [[backlog-piano|Piano backlog]], [[piano-notes|Piano notes]].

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
