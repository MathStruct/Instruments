---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-052-profiling-on-the-raspberry-pi-3|T-052]] part A done** (steps 1–4): on the Pi 3 itself, every run under the new `scripts/pi-clock-log.sh` stayed at 1.2 GHz, unthrottled (≤ 62.3 °C) — **T-011 §4 confirmed, no number corrected**. The whole engine measured (`crates/dsp/examples/pi_passage.rs`, committed model, 48 kHz, block 64): dense pedalled passage **RTF 0.887 on one core, ~5.35 ns per resonator-sample (~2× the bare banks), slowest block 208 % of the budget** at a 40-key peak attack (the mean fits, the spike does not — T-024 or adaptive quality must absorb it); 10-note chord attack 32 % of real time. A53 kernels K = 6/8 added to `modal-bench` and measured: **slower** (4.0/4.4 vs 2.3 ns; register spills) — **K = 4 stays**, no change to `crates/dsp`. `perf` not installed, step 4 skipped. Engine number added to `tools/piano_cost_model.py`, Piano 14 and P-004 updated. Raw outputs + clock logs in `spikes/modal-bench/results/2026-12-05-pi3-*`. **Review** (cloud session): clippy fixed in `pi_passage.rs` (it failed the gate), the example now prints the slowest block per run and a 99.9th percentile (a single max catches OS jitter; warm estimate for the 40-key contact block ≈ 1.3× the deadline); with the engine's 5.35 ns **only Medium fits one core** (High ~126 % peak) — T-011, Piano 14, P-004 and the standalone page corrected; AArch64 has 32 NEON registers, not 16.

## Next task

**To be chosen by the maintainer.** Unblocked: T-051 (experiment: v1 and v2 as excitation layers, compared with T-035's tilt), T-030 (export/import from the GUI; carries note edits through the preset format), T-010 (coupled hammer, pedals, sympathetic resonance; brings the String scope). T-028 continues with steps 3–6 (USB audio + latency, the quality-level default — decide with T-052's engine numbers: on one thread only Medium fits at peak (High ~126 %) — hotspot, BLE MIDI) once T-026 (standalone) exists; T-052 part B (callback histograms, xruns) waits for the same; T-024 (multithreading) is needed on the Pi for Ultra and for the engine's attack spikes.

- **Read for that:** the chosen task's page or row ([[backlog|Backlog]]; write its page first if it has none); for T-051 [[t-035-velocity-timbre|T-035]] (*Outcome*) and [[t-050-shaped-velocity-response|T-050]] D1; for T-030 [[t-019-state-and-presets|T-019]], [[t-047-editor-inspector|T-047]] (*Outcome*: `[notes]`) and [[t-049-mts-esp-and-scala|T-049]] D6.

## Hints for the next session

Piano drivers, engine, editor and model files: [[piano-notes|Piano notes]] (read only for piano tasks).

- **Small ARM machines (1 GB RAM):** a full `cargo build --release --workspace` OOMs; build only the needed crates with `CARGO_BUILD_JOBS=2` (`-p modal-bench --bin scenario`, `-p instruments-dsp --example pi_passage` build fine, ~3 min each). Heavy gates (clippy, nextest) are best left to CI or a bigger machine; a `-p modal-bench --lib` cargo test is affordable.
- `target/release/scenario`, `precision` and `examples/pi_passage` are built on the Pi (runnable there); `target/release/build` was deleted as unusable — do not expect incremental builds.
- Clock/throttle logging for any measurement run: `scripts/pi-clock-log.sh LOGFILE CMD [ARGS…]` (samples `vcgencmd` clock/temp/`get_throttled` every 30 s, prints a min-clock/nonzero-throttle summary). The governor cannot be set (no sudo) but stayed at 1.2 GHz under load in every run so far.
- **Data in a cloud session:** use the personal environment **`instruments`** (allows freepats.zenvoid.org, archive.org, pkg.julialang.org …). Then `julia --project=training training/scripts/download.jl salamander` (~2 min). Sample names: `data/salamander/samples/SalamanderGrandPianoV3_48khz24bit/48khz24bit/C4v8.wav`; the samples are **faded out** over their last ~1.5 s.
- **Cloud sessions:** use `scripts/nix-develop-git.sh` instead of `nix develop` (same arguments). Run Julia scripts with absolute paths; the wrapper `cd`s to the repo.
- For plots in a session: a Python venv in the scratchpad with matplotlib works (`python3 -m venv`, `pip install matplotlib`); nothing is installed globally.
- The cloud VM (4 vCPU) is noisy: ±20 % on timings, and single slowest blocks there are scheduler jitter. Plugin gates only when Rust plugin code changes (bundle + `clap-validator`; GUI: `scripts/nix-develop-git.sh .#gui-test -c scripts/gui-smoke-test.sh`; if it cannot reach the X server, see [[piano-notes|Piano notes]], *Editor*: start Nix's Xvfb by hand).
- CI runs on every push to `main` and on PRs, not on other branches: check that it is green after pushing (`gh api repos/MathStruct/Instruments/commits/<sha>/check-runs`). Work done on the Pi (no clippy/nextest there) gets the Rust gates on a bigger machine before it reaches `main` — the `raspberry` branch once failed clippy that way. Julia ≥ 1.13 is required (Project.toml compat, `minJulia` in the flake); a change to `training/Project.toml` changes the manifest's `project_hash`, so run `Pkg.resolve()` and commit the manifest with it.
- The git remote reports that the repository moved to `MathStruct/Instruments`; pushes still work.
- `scripts/test-libmts.sh` (dev shell) runs the MTS-ESP client against ODDSound's real `libMTS.so` (cloned into `target/mts-esp`); it is not in CI.
- **Shared machine:** when told to limit cores, use `CARGO_BUILD_JOBS=2`, `nextest -j 2`, `nice`; for helpers `taskset -c 0,1`.
