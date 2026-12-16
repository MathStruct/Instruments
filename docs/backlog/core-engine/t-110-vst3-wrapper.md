---
title: "T-110 — Wrap the CLAP plugin as VST3 via clap-wrapper"
---
# T-110 — Wrap the CLAP plugin as VST3 via clap-wrapper

**Status:** done (2026-12-16; live DAW check pending) · **Scope:** rust, plugin, ci, nix · **Depends on:** T-003, T-021, T-023, T-071

**Read for that:** [[adr-0001-clap-first-with-clack|ADR-0001]], [[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]], [[plugin-formats|Plugin formats]], [[releases|Releases]].

**What:** Wrap the `Instruments.clap` plugin as a self-contained `Instruments.vst3` bundle using `clap-wrapper` (`blepfx/clap-wrapper-rs`, MIT/Apache-2.0, embedding `free-audio/clap-wrapper` and Steinberg's MIT-licensed VST3 SDK 3.8+) so VST3 hosts (Ableton Live, Cubase, Reaper, Bitwig, etc.) can load Instruments without requiring a separate CLAP installation.

### Design decisions (agreed 2026-12-16)

| ID | Decision | Choice |
| --- | --- | --- |
| **D1** | Wrapper integration | Separate thin `cdylib` crate (`crates/vst3`) depending on `instruments-plugin` and `clap-wrapper` (feature `vst3`, `default-features = false`). Keeps `Instruments.clap` pure Rust (`#![deny(unsafe_code)]`, no C++ runtime dependency) while `Instruments.vst3` is self-contained. |
| **D2** | Packaging scope | Full pipeline: `cargo xtask bundle [--release]` produces both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3` (standard VST3 bundle hierarchy for Linux `x86_64-linux`/`aarch64-linux`, Windows `x86_64-win`, macOS universal `Contents/MacOS` + `Info.plist`); `cargo xtask package`, `.github/workflows/release.yml`, `release/INSTALL.txt`, and `nix build .#instruments` (`$out/lib/vst3/Instruments.vst3`) all include VST3. |
| **D3** | CI validation gate | Build Steinberg's MIT-licensed VST3 `validator` from `steinbergmedia/vst3sdk` (3.8+) in `flake.nix`, `.github/workflows/ci.yml`, and `.github/workflows/release.yml`, and validate `Instruments.vst3` alongside `clap-validator` on `Instruments.clap`. |

**Done when:**
- `crates/vst3` builds cleanly across debug/release and exports VST3 entry points wrapping `instruments-plugin`'s `clap_entry`.
- `cargo xtask bundle [--release]` creates both `target/bundled/Instruments.clap` and a spec-compliant `target/bundled/Instruments.vst3` bundle, with unit tests covering all 4 release platform layouts and macOS `Info.plist`.
- `cargo xtask package` stages and archives both `Instruments.clap` and `Instruments.vst3` (universal + ad-hoc signed on macOS), and `release/INSTALL.txt` documents VST3 install paths for Linux, macOS, and Windows.
- `flake.nix` exposes Steinberg's `vst3-validator` in the dev shells, `nix build .#instruments` outputs `$out/lib/clap/Instruments.clap` and `$out/lib/vst3/Instruments.vst3` (with runtime `rpath` patched on both), and `ci.yml` + `release.yml` validate `Instruments.vst3`.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo nextest run`, `cargo deny check bans licenses sources`, `clap-validator validate target/bundled/Instruments.clap`, `vst3-validator target/bundled/Instruments.vst3`, `scripts/gui-smoke-test.sh` (in `.#gui-test`), `nix build .#instruments`, and `julia --project=training -e 'using Pkg; Pkg.test()'` are all green.
- `NOTICE` / licence notices cover `clap-wrapper` and the VST3 SDK where required; vault pages and `README.md` are updated.
- Live DAW check (Ableton Live / Reaper / Cubase) recorded under *Left over from done tasks* for maintainer verification.

### Result

- Added thin `cdylib` crate `crates/vst3` (`instruments-vst3`) with `#![deny(unsafe_code)]`, linking `instruments-plugin` and `clap-wrapper 0.18.0` (`default-features = false, features = ["vst3", "parallel"]`, MIT OR Apache-2.0, embedding `free-audio/clap-wrapper` and Steinberg's MIT-licensed VST3 SDK 3.8.0). `Instruments.clap` stays pure Rust without `libstdc++`; `Instruments.vst3` is self-contained and exports `GetPluginFactory`, `ModuleEntry`/`ModuleExit` (Linux), `bundleEntry`/`bundleExit` (macOS), `InitDll`/`ExitDll` (Windows), and `clap_entry`.
- Extended `crates/xtask` (`bundle` and `package`) to build, bundle, lipo/ad-hoc sign (macOS), and archive `Instruments.vst3` alongside `Instruments.clap`, with unit tests covering all four release layouts (`linux-x86_64`, `linux-aarch64`, `windows-x86_64`, `macos-universal`), `Info.plist`, `PkgInfo`, icon, and stale-bundle cleanup.
- Added `vst3sdk` (`v3.8.1_build_84`, MIT) and `packages.<system>.vst3-validator` to `flake.nix`, added `vst3-validator` to the dev shells, installed `$out/lib/vst3/Instruments.vst3` with runtime + `stdenv.cc.cc.lib` RPATH in `packages.<system>.instruments`, and wired Steinberg's `validator` into `.github/workflows/ci.yml` and `.github/workflows/release.yml`.
- Updated `release/INSTALL.txt` with VST3 install locations and `NOTICE` with MIT component attributions.

### Review triage

- **Independent review (GLM-5.3, vibe):** verified `clap-wrapper 0.18.0` upstream source, `clap_entry` export, `deny.toml` licences, `vst3sdk` 3.8.1 CMake flags and output paths across Linux/macOS/Windows, `xtask` bundle layouts/tests, `flake.nix` derivation/RPATH, `cargo fmt`, `cargo clippy`, and `xtask` unit tests. Zero blocking defects reported.
- **Orchestrator verification:** polished `crates/xtask/src/main.rs` (`bundle` checks the VST3 library before copying, prints `.clap` then `.vst3`, uses `BUNDLE_NAME` consistently). Verified `vst3-validator` (47 passed, 0 failed) on both `target/bundled/Instruments.vst3` and the Nix-built `$out/lib/vst3/Instruments.vst3`, full out-of-process `clap-validator` (38 passed, 0 failed), `nm -D`/`ldd -r`, `scripts/gui-smoke-test.sh`, `cargo deny`, `cargo nextest run`, and Julia `Pkg.test()`. (Steinberg's validator logs informational text-parse notes for `×`-unit parameters and wrapper-owned MIDI CC parameters, with 0 failed tests.)
