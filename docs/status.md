---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-066-performance-error-measure|T-066]] done** (listening check pending; `render-demos measure`, `PerformanceError.jl`, `t066_context.jl`, 50 MAESTRO pieces on `salamander-c5` `2026-12-07-r4`): pooled regression with per-piece intercepts, frequency-band and on/off-partial splits, and 10 listening excerpts in `data/t066/excerpts/*_pair.wav`. Findings: (1) `pedal_down` (−1.11 dB; `half_pedal` −0.56 dB) sits almost entirely **on** the sounding notes' partials (−1.12 vs −0.19 dB; in 250–1000 Hz, −1.13 vs +0.20 dB) → **T-056** (sympathetic resonance), not the room; (2) polyphony (`notes_2to3/4to7/8plus`, −1.27…−1.59 dB) grows mostly **off-partial** (−1.47 → −3.66 dB) → room reverb; (3) `after_release` (+2.02 dB, mostly < 1 kHz) and `silent` (+2.56 / +2.34 dB in 250 Hz–4 kHz) show T-039's dampers are too slow even against a hall; (4) `soft_pedal` (−0.94 dB, largest active `|dB|` excess +0.36 dB, −1.50 dB < 250 Hz and −1.30 dB ≥ 4 kHz) → **T-058** (real una corda) / T-064 open points; (5) `onset` (+2.62 dB) is mostly dry-vs-reverberant contrast + T-063 attack over a dry floor; `restrike` (−0.37 dB) is minor (T-059).

## Next task

**T-056 (sympathetic resonance with the sustain pedal)** — directly motivated by T-066's on-partial sustain-pedal deficit (−1.12 dB). No task page yet: write `docs/backlog/piano/t-056-sympathetic-resonance.md` first and check design choices with the maintainer before coding (or, if the maintainer prefers after listening to T-066's excerpts, a T-039 damper-decay refit or T-064/T-065 soft-pedal/C8 follow-up). Still asked of the maintainer: listen to T-066's excerpts (`data/t066/excerpts/*_pair.wav`) and confirm whether T-065's refreshed demos click.

- **Read for that:** [[t-066-performance-error-measure|T-066]] (*Outcome*), [[piano-09-dampers-pedals-sympathetic|Piano 09]], [[piano-13-real-time-implementation|Piano 13]], [[backlog-piano|Piano backlog]], [[piano-notes|Piano notes]]. `data/t012/`, `data/t063/`, `data/t051/` are not in git: refitting the attack needs the T-012 residual run (~4 h) and `t012_analyse.jl` first; `t051_soft_layers.jl fit` rebuilds the soft layers from the committed curves (~15 min); the fitted tables are committed in `training/results/salamander/`.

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
