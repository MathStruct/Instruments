---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-068-editor-string-scope|T-068]] done** (D1–D6 accepted; shipped CLAP plugin stays on `salamander-c5` v7 `measured-modal`, 12 MB unchanged): completed Spec 003's **`Instrument → Note → String`** inspector across DSP, state/presets, and GUI. Added `StringField` / `StringEdits` (`crates/dsp/src/piano/edits.rs`: *Detune*, *Sustain*, *Release*, *Inharmonicity*, *Bridge coupling*, *Polarisation coupling*), `SettingsRequests::set_string_edits` (with `watch_strings = false` on measured workers so measured models skip wasted rebuilds), and exact passive per-string mapping in `PhysicalCoeffSet::build` (neutral-bit-identical, layout-invariant). Added optional state v4 section `STRG` v1 and preset TOML `[strings.<note>."<1..=3>"]` with model/string-count validation (keeping compatible clamped edits and logging dropped targets in one warning). Added the inspector's *String* scope (read-only notice on `measured-modal`; 1–3 string pills with monochrome override dots, `selected_string` persistence/clamping across keys and tabs, 4 grouped sections, resets, and a label/group search box across all three scopes), plus thread-local `testing::use_physical_model` and `GUI_SMOKE_MODEL=physical` / `GUI_SMOKE_SCOPE=string` with 6 X11 captures (`docs/assets/t-068-*.png`). Spec tests (GLM-5.3, 30 tests), implementation (Codex `gpt-6.2-astra` + main-session UI polish), and independent review (GLM-5.3, 0 high/0 medium, F1 & F2 reproduced with failing regression tests and fixed) all green: 477 nextest, 128 single-process piano, 13,557 Julia, `clap-validator` 38/38, GUI smoke 1/1 + 6/6 physical captures.

## Next task

**T-060 (Phantom partials in the bass)** — write the task page first and confirm design decisions with the maintainer before coding. Or, if the maintainer prefers after listening to `data/t066/`, `data/t056/`, `data/t057/`, `data/t058/`, and `data/t067/` clips, **T-061** (differentiable refinement + MAESTRO validation) or **T-022** / **T-024** / **T-029** / **T-030**.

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
