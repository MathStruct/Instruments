---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-065-attack-rises-with-the-contact|T-065]] done** (model `salamander-c5` **2026-12-07-r4**, format v5): the click at each note's start was back (maintainer, listening to 505167b's demos). T-063's attack noise started at full level on the strike's sample while the modes rise over the hammer contact. Each attack voice's power is now multiplied by $C(n/L)^2$ (T-042's Hann rise, the key's own contact, the editor's factor included), in the engine and the Julia reference. r4 = r3's tables with new golden output; r3 is deleted. The no-click test checks the full engine again. Open points: on T-065's page (C8: the attack at velocity 0.3 is louder than at 0.6, ~15 dB above the modes) and T-064's (the soft pedal and the attack's soft slope); T-062's soft-pedal strike level.

## Next task

No task is asked for. First: the maintainer listens to the refreshed demos for the click. Unblocked: T-066 (measure the model on MAESTRO performances by context; informs T-056/T-058/T-061), T-056, T-057 (mechanical noises; the attack's noise bank could carry them), T-058 (physical strings, format v6), T-030. Worth doing soon: the attack's soft rows at the top keys (T-065 *Open*), measuring the attack bank on the Pi (T-028's `pi_passage`), rerunning T-048's MAESTRO velocity fit against r4.

- **Read for that:** the chosen task's page, [[piano-notes|Piano notes]] for piano tasks. `data/t012/`, `data/t063/`, `data/t051/` are not in git: refitting the attack needs the T-012 residual run (~4 h) and `t012_analyse.jl` first; `t051_soft_layers.jl fit` rebuilds the soft layers from the committed curves (~15 min); the fitted tables are committed in `training/results/salamander/`.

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
