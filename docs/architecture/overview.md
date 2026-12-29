---
title: "Overview — Rust plays, Julia learns, a model file sits between them"
---
# Overview — Rust plays, Julia learns, a model file sits between them

```text
samples / recordings
        │
        ▼
Julia  training/  ──export──▶  models/<instrument>/<version>/
                                 model.safetensors · manifest.toml · golden.safetensors
        ▲                               │
        │ ccall (optional parity test)  ▼
        └──────────────────────  Rust  crates/<instrument> on crates/dsp  (inference, allocation-free)
                                        │
                                        ▼
                                 crates/plugin  (clack: CLAP) ──▶ crates/vst3 (clap-wrapper: VST3; AU later)
                                        │
                                        ▼
                                   host / DAW
```

## Repository layout

| Path | What | Language |
| --- | --- | --- |
| `crates/dsp/` (`instruments-dsp`) | Framework-free DSP that knows no instrument: the `Processor` trait (no allocation in `event`/`render`), the resonator bank, resampling, the thread pool, the test sound `SineVoices` | Rust |
| `crates/model-format/` (`instruments-model-format`, T-015) | Reads model files (safetensors + manifest + golden vectors); each instrument's schema is in its own crate | Rust |
| `crates/instrument/` (`instruments-instrument`, T-071) | The interface between an instrument and its front ends: the `Instrument` and `Engine` traits, the state envelope, preset files, the user's Scala files, the editor's notes; no CLAP, no egui | Rust |
| `crates/gui/` (`instruments-gui`, T-071) | Shared egui widgets, the chooser for Scala files, and the traits between editor shell and instrument (`EditorHost`, `InstrumentEditor`); no CLAP ([[adr-0006-gui-with-egui\|ADR-0006]]) | Rust |
| `crates/piano/` (`instruments-piano`) | The piano: engine (`dsp/`), model-file reader (`PianoModelV8`, [[piano-model-file\|Piano model file]]), the built-in `salamander-c5` model, parameters, presets, tuning; with the cargo feature `editor` also its editor panels. No CLAP | Rust |
| `crates/tonewheel-organ/` (`instruments-tonewheel-organ`, H-002) | The tonewheel organ: engine, parameters, presets; with the feature `editor` its editor. No CLAP | Rust |
| `crates/combo-organ/` (`instruments-combo-organ`, C-001) | Two transistor combo organs: engine, parameters, presets; with the feature `editor` their editor. No CLAP | Rust |
| `crates/electric-piano/` (`instruments-electric-piano`, E-008) | The electric pianos: the readers of their two kinds of model file ([[electric-piano-model-file\|Electric piano model file]]) and `bars::BarEngine`, the engine of the Tine Piano and the Reed Piano ([[e-011-bar-pickup-engine\|E-011]]); the instrument *Electric Piano* on it ([[e-013-choose-the-instrument\|E-013]]) with its three built-in models; with the feature `editor` its editor. The Electric Clavichord's engine follows. No CLAP | Rust |
| `crates/pipe-organ/` (`instruments-pipe-organ`, [[spec-005-pipe-organ\|Spec 005]]) | The pipe organ: engine (`dsp/`), the `small-organ` model, parameters, presets; with the feature `editor` its editor. No CLAP | Rust |
| `crates/plugin/` (`instruments-plugin`) | The CLAP plugin on clack, generic over the instrument: one CLAP plugin per instrument from one bundle (`instruments.rs` lists them), ports, params, state, the editor's window and shell; tests with an in-process host | Rust |
| `crates/vst3/` (`instruments-vst3`, T-110) | Thin `cdylib` wrapping `instruments-plugin` as a self-contained VST3 via `clap-wrapper`, keeping `Instruments.clap` pure Rust | Rust / C++ |
| `crates/demos/` (`instruments-demos`, T-040) | Offline demo renders: reads MIDI files (midly), plays them through `PianoEngine` with the built-in model in 64-sample blocks, writes WAV; `compose` writes the pieces that are the project's own | Rust |
| `crates/params/` (`instruments-params`, T-025) | Framework-free parameter descriptions, atomic value and gesture exchange, text conversion and state for the piano plugin and editor | Rust |
| `crates/tuning/` (`instruments-tuning`, T-049) | Microtuning shared by all instruments: Scala `.scl`/`.kbm` parsing and mapping, and the MTS-ESP client (a Rust port of ODDSound's loader, libMTS loaded at run time; the workspace's only FFI) | Rust |
| `crates/standalone/` (`instruments-standalone`, T-026) | The instruments without a DAW: `cpal` audio, `midir` MIDI, headless, a settings file, `--instrument` ([[t-026-standalone-app\|T-026]]) | Rust |
| `crates/remote-ui` (planned, T-027) | egui web remote (WebAssembly) for the standalone app ([[standalone-and-remote-control\|Standalone and remote]]) | Rust |
| `crates/xtask/` | `cargo xtask bundle [--release]` → `target/bundled/Instruments.{clap,vst3}` (AU later); `cargo xtask render-demos` → `target/demos/` | Rust |
| `scripts/` | `nix-develop-git.sh` (dev shell in cloud sessions), `gui-smoke-test.sh` (X11 editor test on Xvfb), `publish-demos.sh` (demo renders to the `listening` branch) | shell |
| `training/` (T-004) | Julia project (`Project.toml` + `Manifest.toml`): data loading, model, training, export | Julia |
| `models/<instrument>/<version>/` | Exported model files and golden vectors (Git LFS if large): neural models and fitted physical parameters alike | data |
| `demos/` (T-040) | The demo set's MIDI files, their sources and licences (`README.md`), and `CHANGES.md` (one line per refresh of the renders, which live on the `listening` branch) | MIDI / Markdown |
| `docs/` | This vault | Markdown |
| `site/` | Builds the vault with Quartz | shell / TS |

**One plugin and one standalone app for all instruments** ([[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]], built in [[t-071-one-plugin-for-all-instruments|T-071]]). A new instrument is a crate implementing `Instrument` and `Engine`, plus one line in `crates/plugin/src/instruments.rs` and one in `crates/standalone/src/instruments.rs`.

Two seams keep the parts replaceable: the **DSP core** knows nothing about plugin formats ([[adr-0002-dsp-core-independent-of-the-plugin-framework|ADR-0002]]), and Rust and Julia share only the **model file** ([[adr-0003-julia-trains-rust-infers-via-safetensors|ADR-0003]]).
