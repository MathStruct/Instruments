---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-060-phantom-partials|T-060]] done** (D1–D6 accepted; shipped CLAP plugin stays on `salamander-c5` v8 `measured-modal`, 12 MB unchanged; listening check pending in `data/t060/`): added Bank–Sujbert parity-split longitudinal phantom-partial resonators in the bass (`A0–G#2`, 4 modes/key) across Julia (`PhysicalPiano.jl`, `t060_phantom.jl`), format v8 (`PianoModelFile.jl`, `crates/model-format` `PianoModelV8` with optional `[phantom]` + 5 `phantom.*` tensors on `physical` only, models bumped to `2026-12-09/`), and Rust (`crates/dsp/src/piano/physical/`, contiguous SIMD `f32` FMA slope accumulator `phantom_slope_regular` + `f64` longitudinal resonators, `set_phantom_amount`, zero audio-thread allocations, exact transverse passivity preserved). Salamander bass fit cut clean even/odd phantom MAE from **39.15 → 16.79 dB** and **37.98 → 16.17 dB** with 0.00 dB transverse impact (`8.05 dB`); 8-piece release CPU benchmark is **155.8 s** (26.2 % of 1 core, 3.8× real-time, only +1.3 % core over T-067's 148.0 s). Spec tests (Mistral Large 4.0: 262 Julia + 23 Rust), implementation (GLM-5.3 + main-session fit/SIMD optimization/block-size `bridge_any_moved` fix), and independent live-probe review (Mistral Large 4.0: 0 high, 0 medium, 9 probes) all green: 501 nextest, 128 single-process piano, 13,822 Julia, `clap-validator` 38/38.

## Next task

**T-022 (Evaluation protocol & listening tests)** — prerequisite for **T-061 (Differentiable refinement of the physical model & MAESTRO validation, M5)**; write the task page first and confirm design decisions with the maintainer before coding. Or, if the maintainer prefers, **T-030** (settings export/import from GUI), **T-029** (quality levels & cost settings), or **T-024** (multithreading across keys for Raspberry Pi 3 Ultra).

- **Read for that (T-022 / T-061):** [[testing-and-evaluation|Testing and evaluation]], [[piano-12-fitting-to-recordings|Piano 12]], [[t-066-performance-error-measure|T-066]], [[t-058-physical-strings|T-058]], [[t-067-rust-physical-engine|T-067]], [[t-060-phantom-partials|T-060]], [[backlog-piano|Piano backlog]], [[piano-notes|Piano notes]].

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
