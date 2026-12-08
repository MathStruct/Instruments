---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-056-sympathetic-resonance|T-056]] done** (listening check pending; demos refreshed): sample-by-sample passive resistive bridge in-place on `ModeState` (`crates/dsp/src/piano/sympathetic.rs`), compact contiguous prefix (`0..848` for 847 qualifying prompt partials 1–16 < 4 kHz, layout invariant across `CoeffSet` swaps), coupling derived from Salamander's fitted $\max(\sigma_{\text{prompt}} - \sigma_{\text{slow}}, 0)$ ($\eta_0 = 0.25$ at 100 %, self-term subtracted, Cayley denominator $1 + \frac{h}{2}S$ for unconditional passivity), covering sustain, half-pedal, silent-key holds, sostenuto, and undamped treble keys (F#6–C8); CLAP parameter id 17 (*Sympathetic resonance*, 0–200 %, default 100 %, *Resonance & noises*). Validated (not fitted, ADR-0007) on all 50 MAESTRO pieces (`pedal_down` −1.11 → −1.00 dB, on-partial −1.12 → −1.01 dB, `onset` +2.62 → +2.36 dB, `after_release` +2.02 → +1.79 dB, zero regression on `soft_pedal`/`restrike`). Listening clips in `data/t056/*.wav`; Codex implemented, Claude Sonnet wrote 41 spec tests, Claude Opus & GLM-5.3 reviewed (4 real defects reproduced & fixed).

## Next task

**T-057 (mechanical noises: release, pedal, key-bottom, hammer knock)** — or, if the maintainer prefers after listening to T-066's excerpts and T-056's clips, a **T-039 damper-decay refit** (T-066 found `after_release` +2.02 / +1.79 dB and `silent` +2.56 dB: dampers too slow) or **T-058 (physical strings / una corda / modal soundboard)**. No task page yet for T-057: write `docs/backlog/piano/t-057-mechanical-noises.md` first and check design choices (especially ADR-0007 parametric noise vs download) with the maintainer before coding. Still asked of the maintainer: listen to T-066's excerpts (`data/t066/excerpts/*_pair.wav`), T-056's clips (`data/t056/*.wav`), and the refreshed demos.

- **Read for that:** [[piano-10-mechanical-noises|Piano 10]], [[t-063-parametric-attack|T-063]] (the parametric attack noise-band pattern already shipped in v5), [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[backlog-piano|Piano backlog]], [[piano-notes|Piano notes]]. `data/t012/`, `data/t063/`, `data/t051/` are not in git: refitting the attack needs the T-012 residual run (~4 h) and `t012_analyse.jl` first; `t051_soft_layers.jl fit` rebuilds the soft layers from the committed curves (~15 min); the fitted tables are committed in `training/results/salamander/`.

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
