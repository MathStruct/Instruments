---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-026-standalone-app|T-026]] done**: `piano-standalone` plays the piano without a DAW (how to run it: the task page, *Using it*). The parameter table, presets and model moved into `crates/piano-core`, shared with the plugin. Also fixed on the way: T-024's workers would have held a core all the time under real-time priority.

**Maintainer:** T-026 was started before [[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]] asked for T-071 first, so T-071 now has the standalone app to move too. T-026's D1–D7 and T-024's D1–D7 were built without your confirmation; say if one is wrong. Nobody has heard the app or tried a real keyboard yet.

## Next task

**[[t-071-one-plugin-for-all-instruments|T-071]]** (one plugin and one app for all instruments, ADR-0009): **D1–D5 wait for the maintainer**. Otherwise, with the Pi at hand: **T-028** steps 3–4 (USB audio, latency, default quality), **T-055** part B (`piano-standalone --stats`) and T-024's `pi_passage --sweep`. Or, after the blinded T-061 listening test in `data/t022/t061-2026-12-10/`, decide whether the plugin's default moves from `measured-modal` to `physical`.

Also open: **[[t-070-model-variants-and-selector|T-070]]** (model variants, spike): **D1–D6 wait for the maintainer**. The maintainer was asked whether the CP-70/80 may become a piano variant ([[t-073-electric-piano-series|T-073]]).

- **Read for that (T-071):** its page names the pages; also [[t-026-standalone-app|T-026]] (D1).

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
