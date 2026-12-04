---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

**[[t-047-editor-inspector|T-047]] done**: Edit has an inspector. *Note* scope: six per-note fields (Tune, Level, Brightness, Sustain, Release, Hammer contact) as offsets on the fit that compose with the instrument value, a note list beside the rows (« » when narrow) sharing the selection with the keyboard, resets, a *Modified* filter, typed values with Enter/Escape. *Instrument* scope: *String sustain* and the new *Voicing* parameters (ids 11–13). The coefficient worker applies the edits per key (`CoeffSet::build`); they are kept in state (`NOTE`) and presets (`[notes.C4]`), also across a model change. Microtuning moved under the inspector. Not checked: a real DAW, macOS, Windows.

After it, three fixes from GitHub issues, each with its own task page and PR: **[[t-052-piano-v4-excitation-overflow|T-052]]** (#23): the Julia writer and the Rust reader refuse piano models whose modal excitation overflows `f32`, also at the extrapolated velocity 0; **[[t-053-scala-negative-degrees|T-053]]** (#24): Scala `.kbm` maps accept negative degrees (entries and formal octave, signed 32-bit); **[[t-054-clap-exact-editor-size|T-054]]** (#25): `get_size` returns the host's exact size (odd pixels at 2× no longer come back rounded), and on Windows the window now gets the host's physical size like X11 — not tried on Windows.

## Next task

**To be chosen by the maintainer.** Unblocked: T-051 (experiment: v1 and v2 as excitation layers, compared with T-035's tilt), T-030 (export/import from the GUI; now also carries note edits through the preset format), T-010 (coupled hammer, pedals, sympathetic resonance; it would bring the String scope).

- **Read for that:** the chosen task's page or row ([[backlog|Backlog]]; write its page first if it has none); for T-051 [[t-035-velocity-timbre|T-035]] (*Outcome*) and [[t-050-shaped-velocity-response|T-050]] D1; for T-030 [[t-019-state-and-presets|T-019]], [[t-047-editor-inspector|T-047]] (*Outcome*: `[notes]`) and [[t-049-mts-esp-and-scala|T-049]] D6.

## Hints for the next session

Piano drivers, engine, editor and model files: [[piano-notes|Piano notes]] (read only for piano tasks).

- **Data in a cloud session:** use the personal environment **`instruments`** (allows freepats.zenvoid.org, archive.org, pkg.julialang.org …). Then `julia --project=training training/scripts/download.jl salamander` (~2 min). Sample names: `data/salamander/samples/SalamanderGrandPianoV3_48khz24bit/48khz24bit/C4v8.wav`; the samples are **faded out** over their last ~1.5 s.
- **Cloud sessions:** use `scripts/nix-develop-git.sh` instead of `nix develop` (same arguments). Run Julia scripts with absolute paths; the wrapper `cd`s to the repo.
- For plots in a session: a Python venv in the scratchpad with matplotlib works (`python3 -m venv`, `pip install matplotlib`); nothing is installed globally.
- The cloud VM (4 vCPU) is noisy: ±20 % on timings. Plugin gates only when Rust plugin code changes (bundle + `clap-validator`; GUI: `scripts/nix-develop-git.sh .#gui-test -c scripts/gui-smoke-test.sh`; if it cannot reach the X server, see [[piano-notes|Piano notes]], *Editor*: start Nix's Xvfb by hand).
- CI runs on every push to `main`: check that it is green after pushing (`gh api repos/MathStruct/Instruments/commits/<sha>/check-runs`). Julia ≥ 1.13 is required (Project.toml compat, `minJulia` in the flake); a change to `training/Project.toml` changes the manifest's `project_hash`, so run `Pkg.resolve()` and commit the manifest with it.
- The git remote reports that the repository moved to `MathStruct/Instruments`; pushes still work.
- `scripts/test-libmts.sh` (dev shell) runs the MTS-ESP client against ODDSound's real `libMTS.so` (cloned into `target/mts-esp`); it is not in CI.
- **Shared machine:** when told to limit cores, use `CARGO_BUILD_JOBS=2`, `nextest -j 2`, `nice`; for helpers `taskset -c 0,1`.
