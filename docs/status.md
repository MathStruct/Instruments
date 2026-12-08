---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-067-rust-physical-engine|T-067]] done** (D1–D6 accepted; listening check pending; shipped CLAP plugin stays on `salamander-c5` v7 `measured-modal` with bit-identical audio): Format v7 (`PianoModelV7`, `PianoModelFile.jl`) now carries both `measured-modal` and `physical` (100 % sample-rate independent, golden kinds 1–7). Exported `models/piano/salamander-c5-physical/2026-12-08/` (CC BY 4.0, 2.8 MB, 15,930 string + 334 board modes, D5 residual knock, T-057 noises, golden). Built the real-time Rust physical engine (`crates/dsp/src/piano/physical/`, internal dispatch inside `PianoEngine`, single-dispatch `pulp` SIMD `f32` string/FF board + `f64` bridge/Hunt–Crossley Newton hammer, real una corda, exact `coeff_trapezoid_f32` passivity, zero audio-thread allocs) and `--model DIR` in `instruments-demos`. Desktop release CPU on 8 demo pieces (594.5 s): **24.9 %** of 1 core (4.0× real-time) vs **6.7 %** measured-modal. 50-piece T-066 MAESTRO A/B (`training/results/maestro/t067_physical_context.txt`, CC BY-NC-SA validation only): `restrike` −0.37 → **−0.02 dB**, `soft_pedal` `|dB|` +0.36 → **−0.15 dB**, `notes_8plus` on-partial −1.15 → **−0.07 dB**, overall mean `|err|` 6.05 vs 3.74 dB (confirms T-061 refinement needed before switching plugin). A/B WAV pairs in `data/t067/`. Spec tests (Claude Sonnet, 45/45), implementation (GLM-5.3 + main-session fixes/SIMD hoist), and two independent reviews (Claude Opus + Mistral Large 4.0) all triaged with regression tests; all Rust (439 nextest, 112 single-process piano, `clap-validator` 38/38, GUI smoke 1/1) and Julia (13,557/13,557) gates green.

## Next task

**T-068 (Editor inspector *String* scope: `Instrument → Note → String`)** or **T-060 (Phantom partials in the bass)** — write the task page first and confirm design decisions with the maintainer before coding. Or, if the maintainer prefers after listening to `data/t066/`, `data/t056/`, `data/t057/`, `data/t058/`, and `data/t067/` clips, **T-061** (differentiable refinement + MAESTRO validation) or **T-022** / **T-024** / **T-029** / **T-030**.

- **Read for that (T-068):** [[spec-003-piano-editor|Spec 003]], [[t-047-editor-inspector|T-047]], [[t-067-rust-physical-engine|T-067]], [[backlog-piano|Piano backlog]], [[piano-notes|Piano notes]].
- **Read for that (T-060):** [[piano-08-nonlinear-string|Piano 08]], [[t-058-physical-strings|T-058]], [[t-067-rust-physical-engine|T-067]], [[piano-model-file|Piano model file]], [[backlog-piano|Piano backlog]], [[piano-notes|Piano notes]].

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
