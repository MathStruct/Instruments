---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-022-evaluation-protocol|T-022]] done** (D1–D5 accepted; baseline listening session pending in `data/t022/baseline-2026-12-10/`): built the frozen evaluation protocol and blinded ABX/MUSHRA listening-test kit across Rust (`crates/demos`: `wav::wav32f` + `render-demos eval-notes`), Julia (`InstrumentsTraining.EvalProtocol` with zero new `Project.toml` deps: multi-res STFT, partial freq/decay, 16-layer centroid curve, BS.1770-4 K-weighted loudness matching, deterministic harmonic low anchor, RFC 8259 JSON, seeded blinding, exact binomial/Clopper–Pearson/Wilcoxon statistics, and `training/scripts/t022_eval.jl`), and Python (`scripts/listening-test.py`: zero-dep stdlib `127.0.0.1` Web Audio ABX/MUSHRA server). Ran the v8 Rust-engine baseline ([[t022-baseline|T-022 baseline]], separated CC BY 4.0 Salamander / CC BY-NC-SA 4.0 MAESTRO tables): `measured-modal` leads on held-out MRSTFT (**4.72** vs 7.52 dB), envelope MAE (**3.54** vs 9.09 dB), and MAESTRO band MAE (**3.96** vs 6.15 dB), while `physical` (+ T-060) already leads on 16-layer velocity-centroid rank correlation (**0.922** vs 0.739; bass **0.974** vs 0.361) and real una corda `soft_pedal` (**+0.17** vs −1.36 dB). Spec tests (GLM-5.3 + Mistral Large 4.0), Codex impl, and Mistral Large 4.0 live-probe review (0 high, 0 medium; 3 low/minor defects + loopback 413 fix all backed by regression tests) all green: 523 nextest, 128 single-process piano, 14,070 Julia, 8/8 Python localhost tests.

## Next task

**T-061 (Fit and validate, M5: differentiable refinement of the physical model & MAESTRO validation)** — write the task page first and confirm design decisions with the maintainer before coding; use T-022's frozen 5-key held-out slice (`F#1, D#3, C4, A4, F#5`), 116-note held-out velocity set, and 10-piece MAESTRO slice to measure progress against [[t022-baseline|T-022 baseline]]. Or, if the maintainer prefers, **T-030** (settings export/import from GUI), **T-029** (quality levels & cost settings), or **T-024** (multithreading across keys for Raspberry Pi 3 Ultra).

- **Read for that (T-061):** [[t-022-evaluation-protocol|T-022]], [[t022-baseline|T-022 baseline]], [[t-058-physical-strings|T-058]], [[t-067-rust-physical-engine|T-067]], [[t-060-phantom-partials|T-060]], [[t-066-performance-error-measure|T-066]], [[piano-12-fitting-to-recordings|Piano 12]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[backlog-piano|Piano backlog]], [[piano-notes|Piano notes]].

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
