---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**T-005 closed** without code: T-008's golden-vector tests already cover it (`crates/dsp/tests/piano.rs`, block sizes 1, 64, 513); the optional `ccall` parity test was dropped. **[[t-012-spike-soundboard-radiation-responses|T-012]] page written** (soundboard radiation responses): the measured model's per-mic gains already hold the soundboard at the partial frequencies, so the spike measures what it misses (the residual: board ring, knock, room; the attack's 3–5 dB; P-007) and estimates $h_	ext{rad}$ two ways for T-058; D1–D6 proposed. Before that: [[t-010-pedals|T-010]] pedals (listening renders in `data/t010/`, not yet heard by the maintainer).

## Next task

**T-012, once the maintainer has reviewed D1–D6** (if accepted as proposed, start with D2 (c)'s four keys to check the alignment). It decides whether **T-017** (convolution) comes before T-058 or with it. Other unblocked tasks: T-056 sympathetic resonance, T-057 mechanical noises (decide first how noise reaches the plugin, ADR-0007), T-058 physical strings, T-051, T-030. T-028 steps 3–6 and T-055 part B wait for T-026; T-024 is needed on the Pi for Ultra and the attack spikes.

- **Read for that:** the [[t-012-spike-soundboard-radiation-responses|T-012]] page and the pages its *Read for that* lists. Data: Salamander via the `instruments` environment (hint below). For the other tasks see their rows on [[backlog-piano|Piano]] (T-056–T-061 have no page yet: write it first).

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
