---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-055-profiling-on-the-raspberry-pi-3|T-055]] §2c addendum — RT vs stock kernel on the Pi 3** (no code change; `pi_passage` 3× per kernel, same clean setup both times — governor `performance`, core 3 isolated, `chrt -f 80 taskset -c 3`, all six runs clock-logged 1.2 GHz unthrottled): **the RT kernel costs no engine throughput** (RTF 0.887–0.893 vs stock 0.885–0.887, 5.35–5.39 vs 5.34–5.35 ns per resonator-sample — within run-to-run spread); block 0 stays the slowest block everywhere (warm 176–185 % of the budget), one warm outlier on stock (2,958 µs, a single sample — no tail difference shown), and the clean setup changes no §2b mean (`ondemand` already held 1.2 GHz) — Piano 14 and P-004 keep their numbers, T-028's D3 bullet carries the result. Raw outputs and clock logs in `spikes/modal-bench/results/2026-12-06-pi3-pi-passage-{rt,stock}-*`; note the RT kernel's first boot came up with governor `ondemand` despite the `cmdline.txt` parameter — check the governor after an RT reboot.

After it, three fixes from GitHub issues, each with its own task page and PR: **[[t-052-piano-v4-excitation-overflow|T-052]]** (#23): the Julia writer and the Rust reader refuse piano models whose modal excitation overflows `f32`, also at the extrapolated velocity 0; **[[t-053-scala-negative-degrees|T-053]]** (#24): Scala `.kbm` maps accept negative degrees (entries and formal octave, signed 32-bit); **[[t-054-clap-exact-editor-size|T-054]]** (#25): `get_size` returns the host's exact size (odd pixels at 2× no longer come back rounded), and on Windows the window now gets the host's physical size like X11 — not tried on Windows.

## Next task

**To be chosen by the maintainer.** Unblocked: T-051 (experiment: v1 and v2 as excitation layers, compared with T-035's tilt), T-030 (export/import from the GUI; carries note edits through the preset format), T-010 (coupled hammer, pedals, sympathetic resonance; brings the String scope). T-028 continues with steps 3–6 (USB audio + latency, the quality-level default — decide with T-055's engine numbers: on one thread only Medium fits at peak (High ~126 %) — hotspot, BLE MIDI) once T-026 (standalone) exists; T-055 part B (callback histograms, xruns) waits for the same; T-024 (multithreading) is needed on the Pi for Ultra and for the engine's attack spikes.

- **Read for that:** the chosen task's page or row ([[backlog|Backlog]]; write its page first if it has none); for T-051 [[t-035-velocity-timbre|T-035]] (*Outcome*) and [[t-050-shaped-velocity-response|T-050]] D1; for T-030 [[t-019-state-and-presets|T-019]], [[t-047-editor-inspector|T-047]] (*Outcome*: `[notes]`) and [[t-049-mts-esp-and-scala|T-049]] D6.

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
