---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-079-ssm-reverb|T-079]] **Plan: state-space-model reverb as an opt-in alternative** (2026-12-16): wrote the design, cost estimate, and D1–D6 proposals on [[t-079-ssm-reverb|T-079]], backed by a reproducible Julia feasibility study (`training/scripts/t079_ssm_feasibility.jl`) and desktop Rust benchmark (Ryzen 7 7800X3D). Ruled out complex diagonal SSMs (low modal overlap 0.01–0.13, 23–31 dB ripple, 318–2,380 ns/sample at 256–2,048 modes). Selected a passive 16-line Hadamard FDN with 6 cascaded 1st-order bilinear shelves/line, 3 serial allpasses, and 7-section mono tonal EQ (`F16-S6`): passes **16/16 $T_{60} \le 10\%$** (worst 9.71%), **16/16 Schroeder curve RMS $\le 1.5\text{ dB}$** (worst 1.39 dB), $|\rho_{LR}| = 0.028$, Enzyme AD $1.60\times 10^{-8}$, all 24 passivity sweeps (44.1–192 kHz), at **100.1 ns/sample** (`0.019 ms` peak vs T-017's `0.060 ms`, estimated ~8–15× lower peak on Pi 3). Open caveats (C50 6/16, early-reflection pairing, bass listening) captured in D1–D6. Reviewed by GLM-5.3 and Claude Opus (4 script defects fixed and re-verified). Before that: [[t-110-vst3-wrapper|T-110]] VST3 wrapper.

## Next task

Maintainer decision on [[t-079-ssm-reverb|T-079]] (D1–D6: listen + Pi 3 FDN benchmark before Rust implementation, or shelve) or [[t-107-model-selector-and-comparison-toolbox|T-107]] (D1–D5), or pick the next proposed piano task (e.g. [[t-109-missing-string-energy|T-109]] missing string energy, [[t-096-piano-from-published-physical-measurements|T-096]] MIT physical piano).

**Read for that** — [[t-079-ssm-reverb|T-079]] (if proceeding with T-079), [[t-107-model-selector-and-comparison-toolbox|T-107]] (if proceeding with the toolbox), or [[backlog|Backlog]] to select the next task.

## Hints for the next session

- Build the embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or pass `--web-dir target/web-remote` at runtime).
- Cross-build standalone for Pi 3 inside `nix develop` with `INSTRUMENTS_WEB_DIR=target/web-remote` + `PKG_CONFIG_ALLOW_CROSS=1` + `PKG_CONFIG_LIBDIR`/`PKG_CONFIG_PATH` pointing at a temp `alsa.pc` + Pi's `libasound.so.2`, then `cargo-zigbuild build --release --target aarch64-unknown-linux-gnu.2.38 -p instruments-standalone`.
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator validate target/bundled/Instruments.clap` and `vst3-validator target/bundled/Instruments.vst3`.
- T-079 feasibility script reproduces deterministically with `julia -t 8 --project=training training/scripts/t079_ssm_feasibility.jl` (~2.5 min).
- Live hardware/DAW checks pending with the maintainer: T-110 VST3 DAW check; T-108 bass listening; T-027 phone + Pi web remote acceptance; listening packs T-094 (`data/t022/t094-2026-12-14/`), T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
