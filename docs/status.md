---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-012-spike-soundboard-radiation-responses|T-012]] What 2–6** (page, *Step 3*; `t012_analyse.jl`, `t012_plot.py`, `t012_*.csv`, `t012_soundboard.png`): the residual's first 0.3 s is knock and ring (board, case and room together, T60 0.55–1.1 s like the release noises'; no separable room), 15–35 dB below the note from A0 to F#5 but most of the attack from G5 up. $h_\text{rad}$ is fixed by the recordings only up to the hammer's spectrum (two estimates agree on L/R above 500 Hz and on the shape to ~1 kHz). P-007: C3's fast fundamental sits by a 125.5 Hz resonance; elsewhere it is not explained. A recorded attack sample (A) halves the treble's attack error (9.3 → 5.2 dB), better than a designed modal response (B, 6.9).

## Next task

**The maintainer decides T-012's recommendation** (page, *Recommendation*): an attack sample for the measured model (a new task, before T-017), the modal design for T-058, P-007's fourth component. Listen first to `data/t012/renders/` (C2 v8, F#3 v12, C4 v12, C6 v8: recording, reference, + A, + B, B alone). Then T-012 is done (follow-up rows on the piano backlog). Other unblocked tasks: T-056, T-057, T-058, T-051, T-030.

- **Read for that:** the [[t-012-spike-soundboard-radiation-responses|T-012]] page (*Step 3*), `training/results/salamander/t012_soundboard.png`. `data/t012/` (residuals, cache, renders) is not in git: in a new container the residual run (~4 h, resumable after each 2 h limit) and `t012_analyse.jl` (~15 min) must be repeated. Salamander: the `instruments` environment (hint below); `data/salamander` must be downloaded again in a new container.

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
