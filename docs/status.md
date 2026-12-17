---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-109-missing-string-energy|T-109]]'s top keys measured (2026-12-18, `t109_treble.jl`, no model change): from F#6 to C8 the first 100 ms lack partial 1's prompt decay. The recordings' partial 1 falls 130–360 dB/s over 20–100 ms and carries 79–97 % of that energy; the model's falls 26–65 dB/s, so it is 3–12 dB too soft at 10–100 ms and right after 100 ms. T-062's fast component would cover it but was rejected above F#4 by its −10 dB residual gate. Proposal D4–D6 on the page.

## Next task

The maintainer decides T-109's D4–D6 (a fast component for partial 1 at the top keys, fitted on the band level), then build it as a new model version. Otherwise another proposed piano task, e.g. [[t-096-piano-from-published-physical-measurements|T-096]].

**Read for that** — T-109's page (*Measurement, the top keys*), [[t-062-fast-fourth-component|T-062]], [[piano-notes|Piano notes]].

## Hints for the next session

- Try the interactive toolbox with `nix develop -c cargo run --release -p instruments-standalone -- --models-dir models/piano` (or set `INSTRUMENTS_MODELS_DIR=models/piano` for the plugin); refresh the living desktop scorecard with `nix develop -c cargo xtask toolbox-bench --update-doc docs/evaluation/modelling-toolbox.md`.
- Build the embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or pass `--web-dir target/web-remote` at runtime).
- Cross-build standalone for Pi 3 inside `nix develop` with `INSTRUMENTS_WEB_DIR=target/web-remote` + `PKG_CONFIG_ALLOW_CROSS=1` + `PKG_CONFIG_LIBDIR`/`PKG_CONFIG_PATH` pointing at a temp `alsa.pc` + Pi's `libasound.so.2`, then `cargo-zigbuild build --release --target aarch64-unknown-linux-gnu.2.38 -p instruments-standalone`.
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator validate target/bundled/Instruments.clap` and `vst3-validator target/bundled/Instruments.vst3`.
- Live hardware/DAW checks pending with the maintainer: T-079 *Room engine* in a DAW; T-107 interactive Models/A-B/telemetry check; T-110 VST3 DAW check; T-109 and T-108 bass listening; T-027 phone + Pi web remote acceptance; listening packs T-094, T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
