---
title: "T-071 — One plugin for all instruments: split the piano plugin into shared crates and an instrument-free front end"
aliases: ["backlog/platform/t-071-one-plugin-for-all-instruments"]
---
# T-071 — One plugin for all instruments: split the piano plugin into shared crates and an instrument-free front end

**Status:** done (2026-12-11) · **Area:** rust, julia, docs · **Depends on:** T-009 (done), T-025 (done), T-026 (done); before T-023

**Read for that:** [[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]], [[overview|Overview]] (*Repository layout*), [[plugin-formats|Plugin formats]], [[releases|Releases]], [[standalone-and-remote-control|Standalone and remote]], [[t-009-piano-clap-plugin|T-009]], [[t-019-state-and-presets|T-019]], [[t-030-settings-export-import|T-030]], [[piano-notes|Piano notes]].

**Why:** ADR-0009 makes the plugin and the standalone app one product for all instruments, built from shared crates and Julia modules. Today `crates/piano` is the piano's plugin: CLAP glue, editor, model and state in one crate, bundled as *Instruments Piano*, and `crates/dsp` holds the piano engine next to generic DSP. Doing the split now, while the piano is the only instrument and nothing is released, is cheapest; T-023 (releases) and T-026 (standalone) should be built on the new layout, not moved later.

> [!info] T-026 came first
> [[t-026-standalone-app|T-026]] was already under way when ADR-0009 was written and is done. It moved the piano's framework-free parts (parameters, presets, model, tuning slot) out of `crates/piano` into `crates/piano-core`, which is a first step of D1 (a). Left for this task besides the plugin: `crates/standalone` gets an instrument choice, and `piano-standalone` a name.

## What

1. **Crate layout** (D1): an instrument-free plugin crate (CLAP glue, instrument choice, state envelope, editor shell), the piano as an instrument crate behind a small `Instrument` interface (engine, parameters, editor panels, presets, model), and the generic DSP (resonator bank, threading, later reverb and convolution) out of the piano's code.
2. **Switching instruments** (D2) and the **state and preset** envelope that records the instrument (D3).
3. **Bundle and names** (D4): `cargo xtask bundle` without an instrument, the bundle and plugin id, the flake's one package.
4. **Julia** (D5): which modules are instrument-free, and when they become their own package.
5. Same sound and behaviour: golden vectors, nextest, clap-validator and the GUI smoke test pass unchanged apart from names.

## Decisions (accepted by the maintainer, 2026-12-11)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Crate layout | (a) **`crates/plugin` (CLAP, instrument-free) + `crates/piano` (the piano: engine, parameters, editor panels, model, presets; no CLAP) + shared crates as they are needed: `dsp` keeps only instrument-free DSP (resonator bank, thread pool, smoothing), `params`, `tuning`, `model-format`, `gui` (planned); a reverb or convolution crate when its first task comes (T-017, T-070)**; (b) one crate per instrument that also holds its CLAP glue, with a thin umbrella plugin; (c) everything in `crates/dsp` with modules per instrument | **(a)**: keeps CLAP in one place (ADR-0002), lets the standalone app reuse the same `crates/piano`, and each shared crate is testable alone. New crates only when there is code for them (ADR-0009 (4)) |
| **D2** | Switching instruments in a running plugin | (a) **request a restart on switch: deactivate, swap the instrument, `rescan(ALL)`, reactivate** (the parameter list belongs to the instrument); (b) one fixed id space for all instruments, the others' parameters hidden (`IS_HIDDEN`, `rescan(INFO)`), no restart; (c) the instrument is fixed per instance, chosen when it is created (one CLAP plugin descriptor per instrument inside the one bundle) | **(c)** first, **(a)** later if switching in place is wanted: (c) is what hosts handle best (each instrument shows up in the host's browser from the one bundle, automation lanes never change meaning), costs nothing now, and fits ADR-0009 (one bundle, one app, one code base). Needs your view: ADR-0009 (1) says the player chooses *inside* the plugin, which (c) does through the host's plugin list |
| **D3** | State and presets | (a) **a state envelope with the instrument's id and its own versioned state inside; presets filed per instrument in preset discovery; the standalone app's settings file the same**; (b) one combined state for all instruments | **(a)**: instruments' settings differ (ADR-0009 (3)); the envelope is what the plugin crate owns |
| **D4** | Names | (a) **bundle `Instruments.clap`, plugin ids `org.mathstruct.instruments.<instrument>` per D2 (c), `cargo xtask bundle [--release]`, flake package `.#instruments`**; (b) keep *Instruments Piano* until a second instrument exists | **(a)**: nothing is released yet, so renaming now is free; later it breaks projects |
| **D5** | Julia | (a) **one package `InstrumentsTraining` for now, with its modules sorted into instrument-free (`Wav`, `Datasets`, `NoteAnalysis`, `NoteFit`, `PairFit`, `EvalProtocol*`, `PerformanceError`, …) and piano (`ReferencePiano`, `PhysicalPiano`, `PhysicalFit`, `PianoModelFile`, …) in submodules; a separate shared package when the electric piano (T-031) starts**; (b) split into packages now | **(a)**: a second Julia package now only adds a second manifest and environment with one user |

## Done when

- The crates follow D1; `crates/dsp` and the shared crates do not depend on the piano.
- `cargo xtask bundle --release` builds the one bundle; clap-validator passes; the GUI smoke test passes.
- Golden vectors and renders are bit-identical to before the split.
- Overview, Releases, Plugin formats, Standalone and remote and the Piano notes describe the new layout.

## Result (2026-12-11)

Built by Codex in three steps (crates, interface, editor), each read by Claude; the Julia sorting and the flake package by Claude.

- **Crates** as D1 (a), plus `crates/instrument` (the interface: traits `Instrument` and `Engine`, state envelope, preset files) and `crates/gui`. `crates/piano-core` is gone (it is `crates/piano`). The piano's editor panels are behind the cargo feature `editor`, so the standalone app still builds without egui and CLAP.
- **D2 (c):** the bundle has one CLAP plugin per instrument. ADR-0009 (1)'s choice *inside* the plugin is therefore the host's plugin list for now. A test-only second instrument (sine voices) runs through the same code.
- **D3:** state = `INST`, version 1, id length, id, then the instrument's state; the piano's older bare state still loads. Presets already named the instrument in their format string (`instruments-piano-preset`), so that stays.
- **D4:** plugin id `org.mathstruct.instruments.piano`: **projects saved with the old id do not find the plugin**. Bundle `Instruments.clap`; delete an old `Instruments Piano.clap` from `~/.clap`. Standalone binary `instruments-standalone`. Flake package `.#instruments` (Linux).
- **D5:** `InstrumentsTraining.Piano.*` (`training/src/piano/`); the shared modules stay at the top level.

**Checked:** all 8 demo pieces bit-identical to before (SHA-256); 702 Rust tests, 14368 Julia tests; clap-validator 38 passed, 0 failed; GUI smoke test, with the editor's picture unchanged except the level meters, which differ between runs anyway. **Not checked:** a real DAW, macOS, Windows.
