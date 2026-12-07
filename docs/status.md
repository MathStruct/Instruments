---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-062-fast-fourth-component|T-062]] done** (model `salamander-c5` 2026-12-07, S = 4, format still v4): a fast fourth component for partials 1–2, kept per key where the tables render better (partial 1 at A2–A3, partial 2 at D#1–F#4); C3's first half second 9.5 → 1.6 dB (P-007), partials 1–2 early 3.1 → 2.9 and 3.0 → 2.2 dB overall. The page's *Results* says why the beat is held and why a per-key selection was needed. Open side effect: the soft pedal's strike level counts the fast component's power in full (depth 9 gives 8.3 dB on C4). Also committed, not yet used: T-063's building blocks (`training/src/Attack.jl`, `crates/dsp/src/piano/attack.rs`, the attack in `ReferencePiano`, `t063_attack.jl`, the fitted table in `training/results/salamander/t063_attack/`).

## Next task

**[[t-063-parametric-attack|T-063]]** (asked for by the maintainer): run `t063_attack.jl check` against the 2026-12-07 tables, record the numbers on its page, then format v5 (writer, validator, Rust reader `PianoModelV5`, engine `AttackBank`), a new model, gates, demos. Other unblocked tasks: T-056, T-057, T-058, T-051, T-030.

- **Read for that:** the T-063 page, the T-012 page (*What 2*, *What 6*), [[piano-notes|Piano notes]] (the paths a new model touches), [[piano-model-file|Piano model file]] (*Planned: v5*). `data/t012/` and `data/t063/` are not in git: in a new container the T-012 residual run (~4 h, resumable) and `t012_analyse.jl` (~15 min) must be repeated before `t063_attack.jl fit`/`check`. Salamander and MAESTRO: the `instruments` environment (hint below).

## Hints for the next session

Piano drivers, engine, editor and model files: [[piano-notes|Piano notes]] (read only for piano tasks).

- **Small ARM machines (1 GB RAM):** a full `cargo build --release --workspace` OOMs; build only the needed crates with `CARGO_BUILD_JOBS=2` (`-p modal-bench --bin scenario`, `-p instruments-dsp --example pi_passage` build fine, ~3 min each). Heavy gates (clippy, nextest) are best left to CI or a bigger machine; a `-p modal-bench --lib` cargo test is affordable.
- `target/release/scenario`, `precision` and `examples/pi_passage` are built on the Pi (runnable there); `target/release/build` was deleted as unusable — do not expect incremental builds.
- **On the Pi:** log the clock on every measurement run (`scripts/pi-clock-log.sh LOGFILE CMD [ARGS…]`; heatsink, no fan) and pin to the isolated core (`taskset -c 3`); judge worst blocks per run or by percentile. Governor `performance`, `perf`, real-time priority without sudo (`chrt`) and `cyclictest` are set up: [[t-028-raspberry-pi-3|T-028]] *Pi setup*.
- **Data in a cloud session:** use the personal environment **`instruments`** (allows freepats.zenvoid.org, archive.org, pkg.julialang.org …). Then `julia --project=training training/scripts/download.jl salamander` (~2 min). Sample names: `data/salamander/samples/SalamanderGrandPianoV3_48khz24bit/48khz24bit/C4v8.wav`; the samples are **faded out** over their last ~1.5 s.
- **Cloud sessions:** use `scripts/nix-develop-git.sh` instead of `nix develop` (same arguments). Run Julia scripts with absolute paths; the wrapper `cd`s to the repo.
- For plots in a session: a Python venv in the scratchpad with matplotlib works (`python3 -m venv`, `pip install matplotlib`); nothing is installed globally.
- The cloud VM (4 vCPU) is noisy: ±20 % on timings, and single slowest blocks there are scheduler jitter. Plugin gates only when Rust plugin code changes (bundle + `clap-validator`; GUI: `scripts/nix-develop-git.sh .#gui-test -c scripts/gui-smoke-test.sh`; if it cannot reach the X server, see [[piano-notes|Piano notes]], *Editor*: start Nix's Xvfb by hand).
- CI runs on every push to `main` and on PRs, not on other branches: check that it is green after pushing (`gh api repos/MathStruct/Instruments/commits/<sha>/check-runs`). Work done on the Pi (no clippy/nextest there) gets the Rust gates on a bigger machine before it reaches `main` — the `raspberry` branch once failed clippy that way. Julia ≥ 1.13 is required (Project.toml compat, `minJulia` in the flake); a change to `training/Project.toml` changes the manifest's `project_hash`, so run `Pkg.resolve()` and commit the manifest with it.
- The git remote reports that the repository moved to `MathStruct/Instruments`; pushes still work.
- `scripts/test-libmts.sh` (dev shell) runs the MTS-ESP client against ODDSound's real `libMTS.so` (cloned into `target/mts-esp`); it is not in CI.
- **Shared machine:** when told to limit cores, use `CARGO_BUILD_JOBS=2`, `nextest -j 2`, `nice`; for helpers `taskset -c 0,1`.
