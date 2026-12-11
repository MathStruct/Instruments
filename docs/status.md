---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-021-ci|T-021]] done**: every push now also runs `cargo deny`, `clap-validator` and the GUI smoke test on GitHub; a weekly run checks advisories and the Nix build and reports benchmarks. T-023 (packaging, releases) before it; no tag has been pushed yet.

**Maintainer:** whether and when to tag `v0.1.0` is yours; *T-023* says how. Nobody has tried the plugin in a DAW yet, on any platform. The plugin id changed in T-071: projects saved with the old *Instruments Piano* do not find it, and an old `Instruments Piano.clap` in `~/.clap` should be deleted. T-021's D1–D5, T-023's D1–D7, T-026's D1–D7 and T-024's D1–D7 were built without your confirmation; say if one is wrong.

## Next task

With the Pi at hand: **T-028** steps 3–4 (USB audio, latency, default quality), **T-055** part B (`instruments-standalone --stats`) and T-024's `pi_passage --sweep`. Or, after the blinded T-061 listening test in `data/t022/t061-2026-12-10/`, decide whether the plugin's default moves from `measured-modal` to `physical`. Without either: **T-017** (partitioned convolution), which T-070's convolution soundboard needs; it has no page yet.

Also open: **[[t-070-model-variants-and-selector|T-070]]** (model variants, spike): **D1–D6 wait for the maintainer**. The maintainer was asked whether the CP-70/80 may become a piano variant ([[t-073-electric-piano-series|T-073]]).

- **Read for that (T-028, T-055):** [[t-028-raspberry-pi-3|T-028]], [[t-055-profiling-on-the-raspberry-pi-3|T-055]].

## Hints for the next session

Piano drivers, engine, editor and model files: [[piano-notes|Piano notes]] (read only for piano tasks).

- **Small ARM machines (1 GB RAM):** a full `cargo build --release --workspace` OOMs; build only the needed crates with `CARGO_BUILD_JOBS=2` (`-p modal-bench --bin scenario`, `-p instruments-piano --example pi_passage` build fine, ~3 min each). Heavy gates (clippy, nextest) are best left to CI or a bigger machine; a `-p modal-bench --lib` cargo test is affordable.
- **On the Pi:** log the clock on every measurement run (`scripts/pi-clock-log.sh LOGFILE CMD [ARGS…]`; heatsink, no fan) and pin to the isolated core (`taskset -c 3`); judge worst blocks per run or by percentile. Governor `performance`, `perf`, real-time priority without sudo (`chrt`) and `cyclictest` are set up: [[t-028-raspberry-pi-3|T-028]] *Pi setup*.
- **Data in a cloud session:** use the personal environment **`instruments`** (allows freepats.zenvoid.org, archive.org, pkg.julialang.org …). Then `julia --project=training training/scripts/download.jl salamander` (~2 min). Samples are **faded out** over their last ~1.5 s.
- **Cloud sessions:** use `scripts/nix-develop-git.sh` instead of `nix develop` (same arguments). Run Julia scripts with absolute paths; the wrapper `cd`s to the repo.
- Plugin gates only when Rust plugin code changes (bundle + `clap-validator`; GUI: `scripts/nix-develop-git.sh .#gui-test -c scripts/gui-smoke-test.sh`; if it cannot reach the X server, see [[piano-notes|Piano notes]], *Editor*: start Nix's Xvfb by hand).
- CI runs on every push to `main` and on PRs, not on other branches: check that it is green after pushing (`gh api repos/MathStruct/Instruments/commits/<sha>/check-runs`). Julia ≥ 1.13 is required (`training/Project.toml` compat, `minJulia` in the flake); a change to `training/Project.toml` changes the manifest's `project_hash`, so run `Pkg.resolve()` and commit the manifest with it.
- The git remote reports that the repository moved to `MathStruct/Instruments`; pushes still work.
- `scripts/test-libmts.sh` (dev shell) runs the MTS-ESP client against ODDSound's real `libMTS.so` (cloned into `target/mts-esp`); it is not in CI.
- **Shared machine:** when told to limit cores, use `CARGO_BUILD_JOBS=2`, `nextest -j 2`, `nice`; for helpers `taskset -c 0,1`.
