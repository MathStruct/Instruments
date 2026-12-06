---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-010-pedals|T-010]] — pedals**, after its page split the old M4/M5 row (D0) into T-056–T-061. CC 64 is now the sustain's travel: in a half-pedal zone (parameters *Half-pedal start/end*, default 35–65 %) a released key decays at a blend of its free and damped rates, computed per key and chunk (`Decay::Blended`); 0 and 127 play bit-identically to before. CC 66 (sostenuto) catches the keys held when it goes down; CC 67 (soft) strikes at the velocity whose level is *Soft pedal depth* (default 3 dB) lower, from a per-key strike-level table in the `CoeffSet`; CC 121 releases all three. The dock shows Up / Down / *Half n %*; the three parameters are on **Edit** (deviation from D6: on Play they pushed the meters out of the default view). Demo renders unchanged (their MIDI uses only 0/127). Listening renders in `data/t010/`, not yet heard by the maintainer.

## Next task

**To be chosen by the maintainer.** Unblocked: **T-056** sympathetic resonance (now that the pedals exist), **T-057** mechanical noises (decide first how noise reaches the plugin, ADR-0007), **T-058** physical strings (the big one: format v5, Julia fit; then T-059 coupled hammer and T-060 phantom partials), T-051 (v1/v2 as excitation layers), T-030 (export/import from the GUI). T-028 steps 3–6 and T-055 part B wait for T-026 (standalone); T-024 (multithreading) is needed on the Pi for Ultra and the attack spikes.

- **Read for that:** the chosen task's row on [[backlog-piano|Piano]] (none of T-056–T-061 has a page yet: write it first); for T-056 [[piano-09-dampers-pedals-sympathetic|Piano 09]], [[piano-13-real-time-implementation|Piano 13]] (*88 key states*, *Threads*) and [[t-010-pedals|T-010]] (*Outcome*: damping per key and chunk); for T-057 [[piano-10-mechanical-noises|Piano 10]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]] and [[t-039-release-fit|T-039]] (`rel1–88`); for T-058 [[piano-05-the-hammer|Piano 05]], [[piano-07-unisons-and-coupled-strings|Piano 07]], [[piano-model-file|Piano model file]] and [[t-035-velocity-timbre|T-035]] (*Outcome*); for T-051 [[t-035-velocity-timbre|T-035]] and [[t-050-shaped-velocity-response|T-050]] D1; for T-030 [[t-019-state-and-presets|T-019]], [[t-047-editor-inspector|T-047]] and [[t-049-mts-esp-and-scala|T-049]] D6.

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
