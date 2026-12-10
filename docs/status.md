---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-029-quality-levels-and-cost-settings|T-029]] done** (D1–D8; zero new deps; default `Ultra` sound unchanged): built quality levels (`Ultra`/`High`/`Medium`/`Low`/`Custom`, `crates/dsp/src/piano/quality.rs`) and individual cost controls across both `measured-modal` and `physical` cores: trailing `PAD`-chunk culling (`cull_db`), $f_\text{max}$ cap, separate-string / second-polarisation folding (applying `StringEdits` pre-merge and RMS una corda weight), sympathetic partial/frequency caps & 16-tap Kaiser ¼-rate multirate, `phantom_max_key`, 32-tap Kaiser polyphase `EngineRateCap` (`resample.rs`, > 70 dB rejection), per-block `AdaptiveController` (`end_block()`), T-016 D6 layout/rate swaps (wait-free `rtrb`, immediate when silent/offline, 20 ms fade preserving pedals/held keys & replaying strikes during fade), CLAP `PluginRender` offline Ultra override (`SettingsRequests::set_offline_sync`), and parameters IDs `20..=30` (`PARAM_COUNT = 30`, group *Quality* in `EDIT_GROUPS`, `Scale::Integer`). Release 40-key dense passage speeds up 1.6× (measured) / 5.7× (physical: 625 → 110 ms) at Low. Claude Sonnet spec tests, Codex impl, Claude Opus review (14 findings fixed with regression tests), and GLM-5.3 second review (0 defects) all green: 628 nextest, 182 single-process piano, 14,368 Julia, 38 clap-validator, 2 X11 smoke runs.

## Next task

**T-024 (Multithreading across keys)** — write the task page first and confirm design decisions with the maintainer before coding (CLAP thread-pool extension in the plugin vs own real-time worker threads for standalone, key partitioning/bridge reduction, Raspberry Pi 3 Ultra target). Or, if the maintainer prefers, **T-026** (standalone app `cpal`/`midir`, unlocking T-028 Pi audio and T-055 part B) or (after taking the blinded T-061 listening test in `data/t022/t061-2026-12-10/`) deciding whether to switch the shipped CLAP plugin default from `measured-modal` to `physical`.

- **Read for that (T-024):** [[piano-13-real-time-implementation|Piano 13]] (*Threads*), [[piano-14-computational-cost|Piano 14]], [[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]] (§4), [[t-055-profiling-on-the-raspberry-pi-3|T-055]], [[backlog-piano|Piano backlog]], [[piano-notes|Piano notes]].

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
