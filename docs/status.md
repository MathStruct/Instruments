---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-057-mechanical-noises|T-057]] done** (listening check pending; demos refreshed): format **v6** (`PianoModelV6`, model `models/piano/salamander-c5/2026-12-08/`, 3.45 MB; `2026-12-07-r4/` deleted) adding parametric third-octave key-release noise (`rel1–88`, 30 keys, 4.71 dB error) and sustain pedal-down/up thumps (`pedalD1–2`/`pedalU1–2`, 6.10 / 5.35 dB) sharing `AttackBank`'s 28-band RBJ filterbank, plus physical pedal-down string "breath" (146 damped low partials excited over a 30 ms Hann rise, 4.22 dB tail error) without lighting up editor keys (`KeyState::struck`), continuous CC 64 hysteresis/debounce/speed scaling (`PedalNoiseTracker`), and CLAP parameters id 18 (*Key release noise*) and id 19 (*Pedal noise*, 0–200 %, default 100 %, *Resonance & noises*). Golden parity 3.62e-5 across 1/64/513; 50-piece MAESTRO validation (not fitted, ADR-0007) showed zero regression (`pedal_down` −1.00 → −0.97 dB, `silent` +2.56 → +0.35 dB). Listening clips in `data/t057/*.wav`; Codex implemented Rust, Claude Sonnet wrote 38 spec tests, Mistral Large 4.0 & GLM-5.3 reviewed (2 real bugs reproduced & fixed: mid-contact `pedal_breath` stranding/smearing and non-finite `NoteOn` velocity panic).

## Next task

**T-058 (physical strings: `model = "physical"`, format v7, fitted in Julia, modal soundboard from T-012, real una corda)** — or, if the maintainer prefers after listening to T-066's excerpts, T-056's clips, and T-057's clips, a **T-039 damper-decay refit** (T-066 found `after_release` +1.78 dB: dampers too slow) or one of the remaining open piano/platform tasks (**T-022**, **T-024**, **T-029**, **T-030**). No task page yet for T-058: write `docs/backlog/piano/t-058-physical-strings.md` first (and split if needed) and check design choices with the maintainer before coding. Still asked of the maintainer: listen to T-066's excerpts (`data/t066/excerpts/*_pair.wav`), T-056's clips (`data/t056/*.wav`), T-057's clips (`data/t057/*.wav`), and the refreshed demos.

- **Read for that:** [[piano-05-the-hammer|Piano 05]], [[piano-06-bridge-and-soundboard|Piano 06]], [[t-012-spike-soundboard-radiation-responses|T-012]] (*What 4*, `t012_modal.csv`), [[t-035-velocity-timbre|T-035]], [[piano-model-file|Piano model file]], [[backlog-piano|Piano backlog]], [[piano-notes|Piano notes]].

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
