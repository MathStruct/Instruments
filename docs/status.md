---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-110-vst3-wrapper|T-110]] **wrap the CLAP plugin as VST3 via `clap-wrapper`** (2026-12-16): added thin `cdylib` crate `crates/vst3` (`instruments-vst3`, `#![deny(unsafe_code)]`) using `clap-wrapper 0.18.0` (MIT/Apache-2.0, embedding `free-audio/clap-wrapper` + MIT VST3 SDK 3.8.0), keeping `Instruments.clap` pure Rust without `libstdc++`. Updated `crates/xtask` (`bundle` and `package` for Linux x86_64/aarch64, Windows x86_64, macOS universal), `release/INSTALL.txt`, `NOTICE`, `flake.nix` (`vst3-validator` from Steinberg VST3 SDK `v3.8.1_build_84` + `$out/lib/vst3/Instruments.vst3`), and `.github/workflows/{ci,release}.yml`. Steinberg `vst3-validator` passed 47/47 on both local and Nix-built bundles; `clap-validator`, GUI smoke test, `cargo deny`, `cargo nextest`, and Julia tests green. Before that: [[t-108-bass-strings-noise|T-108]] bass hiss fix (in draft release `20261216.2`).

## Next task

[[t-079-ssm-reverb|T-079]] — Plan: a state-space-model reverb as an opt-in alternative to convolution (design + cost estimate + small Julia feasibility fit against one T-076 response).

**Read for that** — [[t-079-ssm-reverb|T-079]], [[t-076-room-response|T-076]] (*Design*, *Result*), [[t-078-room-in-the-products|T-078]].

## Hints for the next session

- Build the embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or pass `--web-dir target/web-remote` at runtime).
- Cross-build standalone for Pi 3 inside `nix develop` with `INSTRUMENTS_WEB_DIR=target/web-remote` + `PKG_CONFIG_ALLOW_CROSS=1` + `PKG_CONFIG_LIBDIR`/`PKG_CONFIG_PATH` pointing at a temp `alsa.pc` + Pi's `libasound.so.2`, then `cargo-zigbuild build --release --target aarch64-unknown-linux-gnu.2.38 -p instruments-standalone`.
- `cargo xtask bundle --release` now builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator validate target/bundled/Instruments.clap` and `vst3-validator target/bundled/Instruments.vst3`.
- T-108 uncovered string energy the measured model lacks (low bass above 2 kHz, top keys' attack): [[t-109-missing-string-energy|T-109]], proposed.
- Live hardware/DAW checks pending with the maintainer: T-110 VST3 DAW check; T-108 bass listening; T-027 phone + Pi web remote acceptance; listening packs T-094 (`data/t022/t094-2026-12-14/`), T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
