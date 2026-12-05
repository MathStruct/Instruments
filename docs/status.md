---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-028-raspberry-pi-3|T-028]] steps 1–2 done** (`raspberry` branch, PR #29): T-028's page, the Pi 5 → Pi 3 rename, and a **real benchmark run on the maintainer's Pi 3** (`modal-bench` `scenario`, ~25 min): ~2.25 ns per resonator-sample (pulp NEON, ~33× the AVX-512 core); High fits one core (peak 65 %), Ultra needs 1.4 cores → T-024 on the Pi. Tables on [[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]] §4 (T-011 fully done); P-004, Piano 13/14, `tools/piano_cost_model.py`, standalone page updated. Review fixes: stale "projection"/"pending" wording removed, T-024's row and Piano 13 *Threads* say threads are needed on the Pi (own worker threads in the standalone app, no CLAP host there), new task **[[t-052-profiling-on-the-raspberry-pi-3|T-052]]** (whole engine on the Pi, A53 kernel K = 6/8, clock/throttling log; later the real-time callback). Not checked: clippy/nextest (docs + Python only).

## Next task

**To be chosen by the maintainer.** Unblocked: **T-052 part A** (on the Pi 3: clock log, whole-engine benchmark, A53 kernel variants), T-051 (v1 and v2 as excitation layers vs T-035's tilt), T-030 (export/import from the GUI), T-010 (coupled hammer, pedals, sympathetic resonance). T-028 steps 3–6 wait for T-026 (standalone).

- **Read for that:** the chosen task's page or row ([[backlog|Backlog]]; write its page first if it has none); for T-052 its page and what it names; for T-051 [[t-035-velocity-timbre|T-035]] (*Outcome*) and [[t-050-shaped-velocity-response|T-050]] D1; for T-030 [[t-019-state-and-presets|T-019]], [[t-047-editor-inspector|T-047]] (*Outcome*: `[notes]`) and [[t-049-mts-esp-and-scala|T-049]] D6.

## Hints for the next session

Piano drivers, engine, editor and model files: [[piano-notes|Piano notes]] (read only for piano tasks).

- **Data in a cloud session:** use the personal environment **`instruments`** (allows freepats.zenvoid.org, archive.org, pkg.julialang.org …). Then `julia --project=training training/scripts/download.jl salamander` (~2 min). Sample names: `data/salamander/samples/SalamanderGrandPianoV3_48khz24bit/48khz24bit/C4v8.wav`; the samples are **faded out** over their last ~1.5 s.
- **Cloud sessions:** use `scripts/nix-develop-git.sh` instead of `nix develop` (same arguments). Run Julia scripts with absolute paths; the wrapper `cd`s to the repo.
- **On the Pi 3** (aarch64, 1 GB RAM): a full `cargo build --release --workspace` OOMs; build only the needed crates (`-p …`) with `CARGO_BUILD_JOBS=2`, or build on an aarch64 machine and copy the binaries over ([[t-028-raspberry-pi-3|T-028]] D1). Leave clippy/nextest to CI. The maintainer's Pi has `target/release/scenario` and `precision` prebuilt (no incremental build cache).
- For plots in a session: a Python venv in the scratchpad with matplotlib works (`python3 -m venv`, `pip install matplotlib`); nothing is installed globally.
- The cloud VM (4 vCPU) is noisy: ±20 % on timings. Plugin gates only when Rust plugin code changes (bundle + `clap-validator`; GUI: `scripts/nix-develop-git.sh .#gui-test -c scripts/gui-smoke-test.sh`; if it cannot reach the X server, see [[piano-notes|Piano notes]], *Editor*: start Nix's Xvfb by hand).
- CI runs on every push to `main` and on PRs (not on other branches): check that it is green after pushing (`gh api repos/MathStruct/Instruments/commits/<sha>/check-runs`). Julia ≥ 1.13 is required (Project.toml compat, `minJulia` in the flake); a change to `training/Project.toml` changes the manifest's `project_hash`, so run `Pkg.resolve()` and commit the manifest with it.
- The git remote reports that the repository moved to `MathStruct/Instruments`; pushes still work.
- `scripts/test-libmts.sh` (dev shell) runs the MTS-ESP client against ODDSound's real `libMTS.so` (cloned into `target/mts-esp`); it is not in CI.
- **Shared machine:** when told to limit cores, use `CARGO_BUILD_JOBS=2`, `nextest -j 2`, `nice`; for helpers `taskset -c 0,1`.
