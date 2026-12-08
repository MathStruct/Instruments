---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-058-physical-strings|T-058]] done** (D0–D5 accepted; listening check pending; shipped v6 plugin untouched): Julia physical piano model (`InstrumentsTraining.PhysicalPiano`, `training/src/PhysicalPiano.jl`, 9,983 assertions, 0-byte `step_sample!`) with unconditionally passive delta-form trapezoidal coupled modal strings (1–3 strings × V/H polarisations), passive modal soundboard (334 modes from `t012_modal.csv`, 11 low modes `< 400 Hz` two-way coupled), coupled nonlinear hammer (safeguarded Newton, Chaigne–Askenfelt + Hunt–Crossley, absorbing T-059 per D3 a), and real una corda. Fitted to Salamander's 6 velocity layers (`t058_physical.jl fit | eval | render`, `t058_plot.py`, CC BY 4.0 results in `training/results/salamander/t058_*`): velocity tilt **1.21 dB/oct** (beats v6 1.26 with zero velocity layers stored), `A3–F#5` level MAE **2.37 dB** (beats v6 2.49), attack weighted with refitted knock (D5 a) **4.59 dB** (vs 9.23 without knock, v6 3.28), per-partial error 7.0–8.2 dB (target for T-061 refinement). Listening clips in `data/t058/` (39 WAVs). Split Rust engine/format v7 into **T-067** and editor String scope into **T-068**; GLM-5.3 wrote 24 spec-driven testsets and ran a 5-probe independent review (4 real findings reproduced as failing tests and fixed); Codex implemented the initial core before hitting its 5-hour window. Also earlier in session: T-014 MAPS Disklavier archives downloaded into `data/maps/` and checksummed in `training/data-sources.toml`.

## Next task

**T-067 (Format v7, Rust physical engine with coupled nonlinear hammer & real una corda)** — write `docs/backlog/piano/t-067-rust-physical-engine.md` first and confirm design details with the maintainer before coding (format v7 coexisting with `measured-modal` per T-058 D4 a, SIMD delta-form trapezoidal kernel, coupled Newton hammer in Rust, real una corda replacing T-010 D4, refitted knock per D5 a, golden parity with `PhysicalPiano.jl`, T-066 MAESTRO A/B comparison against v6). Or, if the maintainer prefers after listening to T-066/T-056/T-057/T-058 clips, a **T-039 damper-decay refit** or one of **T-022**, **T-024**, **T-029**, **T-030**.

- **Read for that:** [[t-058-physical-strings|T-058]] (*Outcome*, *Draft Format v7 specification*), [[piano-model-file|Piano model file]], [[piano-13-real-time-implementation|Piano 13]], [[t-010-pedals|T-010]] (D4), [[t-056-sympathetic-resonance|T-056]], [[backlog-piano|Piano backlog]], [[piano-notes|Piano notes]].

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
