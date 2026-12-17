---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-107-model-selector-and-comparison-toolbox|T-107]] **Model-kind selector & modelling comparison toolbox** (2026-12-17, D1–D5 accepted): implemented generic `ModelCatalog`, `ModelCapabilities`, `EngineTelemetry`, and wait-free `rtrb` whole-engine `AudioEngineSlot` (15 ms fade-out / 5 ms fade-in, pedal & pedalled-staccato strike replay, zero audio-thread alloc/lock/drop) in `crates/instrument`; decoupled `Piano`'s `LoadedPianoModel` & `param_disabled_reason` across all 6 variants; wired shared `crates/gui` **Models** overlay, header **A | B** toggle (≥ 2 models), **Details** live telemetry, `en`/`de`/`zh-Hans` disabled-reason tooltips, CLAP `PluginLatency`, missing-model project-state preservation, standalone `--models-dir` + RT thread-priority switches, and path-redacted `remote-protocol`/`remote-ui` support; added `cargo xtask toolbox-bench` and living scorecard [[modelling-toolbox|docs/evaluation/modelling-toolbox.md]]. Independently reviewed by Claude Opus (0 Critical; 5 Major + 11 Minor all confirmed & fixed with regression tests).

## Next task

Maintainer listens to `data/t079/` (`pairs_equal_direct/` recommended for D3/D4 bass checks) and decides on [[t-079-ssm-reverb|T-079]] (D1(b) Rust `FdnRoom` vs shelve), or selects the next proposed piano task (e.g., [[t-096-piano-from-published-physical-measurements|T-096]] MIT physical piano, [[t-109-missing-string-energy|T-109]] missing string energy, or one of [[t-097-spectral-modelling-piano|T-097]]–[[t-106-neural-latent-codec-piano|T-106]]).

**Read for that** — [[t-079-ssm-reverb|T-079]] (§7–§8, if implementing `FdnRoom`), [[modelling-toolbox|modelling-toolbox.md]] (toolbox scorecard), or [[backlog|Backlog]] to select the next task.

## Hints for the next session

- Try the interactive toolbox with `nix develop -c cargo run --release -p instruments-standalone -- --models-dir models/piano` (or set `INSTRUMENTS_MODELS_DIR=models/piano` for the plugin); refresh the living desktop scorecard with `nix develop -c cargo xtask toolbox-bench --update-doc docs/evaluation/modelling-toolbox.md`.
- Build the embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or pass `--web-dir target/web-remote` at runtime).
- Cross-build standalone for Pi 3 inside `nix develop` with `INSTRUMENTS_WEB_DIR=target/web-remote` + `PKG_CONFIG_ALLOW_CROSS=1` + `PKG_CONFIG_LIBDIR`/`PKG_CONFIG_PATH` pointing at a temp `alsa.pc` + Pi's `libasound.so.2`, then `cargo-zigbuild build --release --target aarch64-unknown-linux-gnu.2.38 -p instruments-standalone`.
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator validate target/bundled/Instruments.clap` and `vst3-validator target/bundled/Instruments.vst3`.
- Live hardware/DAW checks pending with the maintainer: T-107 interactive Models/A-B/telemetry check; T-079 listening pack (`data/t079/`); T-110 VST3 DAW check; T-108 bass listening; T-027 phone + Pi web remote acceptance; listening packs T-094, T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
