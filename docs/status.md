---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-073-electric-piano-series|T-073]] done** (docs only, maintainer's request, 2026-12-11): the electric piano's explanatory series, [[electric-piano-00-overview|Electric piano 00]]–14 in `docs/electric-piano/`. It covers the Rhodes and the Wurlitzer: clamped bars, tine and tonebar, hammers, nonlinear pickups per key, dampers, amplifiers, tremolo, fitting, real time, and cost. **Maintainer:** page 00 argues that the Yamaha CP-70/80 is physically a piano and proposes it as a **piano variant** (Spec 001's engine with a pickup output), not part of T-031. Say if you want it elsewhere. The figures marked *about* and the e-piano literature still have to be checked. There is no follow-up until T-031 starts.

**Before that:** [[t-072-hammond-organ-series|T-072]] (Hammond organ series, docs only) and [[t-069-pipe-organ-series|T-069]] (pipe organ series) are done. [[t-024-multithreading-across-keys|T-024]] is done (multithreading across keys). **Maintainer:** its D1–D7 were built without your confirmation; say if one is wrong. **The Pi is not measured**: run `pi_passage --sweep` there (command on the task page).

## Next task

**T-026** (standalone app, `cpal`/`midir`; unlocks T-028's Pi audio and T-055 part B). Or, after the blinded T-061 listening test in `data/t022/t061-2026-12-10/`, decide whether the plugin's default moves from `measured-modal` to `physical`.

Also open: **[[t-070-model-variants-and-selector|T-070]]** (spike, written 2026-12-11 at the maintainer's request): the turned-down model alternatives as selectable variants, scored; **D1–D6 wait for the maintainer** before any code. T-017's backlog row now says T-058 no longer needs it.

**[[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]] accepted** (2026-12-11, maintainer): one plugin and one standalone app for all instruments, shared crates and Julia modules. The split is **[[t-071-one-plugin-for-all-instruments|T-071]]** (D1–D5 proposed), which should come **before T-026** so the standalone app is built on the new layout.

- **Read for that (T-026):** [[standalone-and-remote-control|Standalone and remote control]], [[adr-0008-standalone-instrument-with-web-remote|ADR-0008]], [[t-024-multithreading-across-keys|T-024]] (*Result*: worker priority), [[t-028-raspberry-pi-3|T-028]].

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
