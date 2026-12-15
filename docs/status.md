---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-027-egui-web-remote|T-027]] **step 1 (egui WASM touch spike) done & verified on Pi 3 + real phone — GO** (2026-12-15). Added `wasm32-unknown-unknown` to `rust-toolchain.toml`, `wasm-bindgen-cli 0.2.130` + `binaryen` (`wasm-opt`) to `flake.nix`, minimal `wasm32` compatibility (`web-time` in `crates/gui` and `crates/piano`, zero-unsafe `wasm32` stub in `crates/tuning/src/mts.rs`, model-free `EditorState::new_local` / `PianoEditor::new_local` excluding the 3.3 MB `model.safetensors`, latched `TouchPhase::Cancel` key-release guard in `keyboard.rs`), spike crate `spikes/web-remote` (7 unit tests), and `scripts/build-web-spike.sh`. Served from Pi 3 over Wi-Fi (`6.11 MB` raw / `2.95 MB` gzip, `0.97 s` transfer); maintainer tested on a real phone and confirmed **go** (sliders, keyboard, scroll, pinch-zoom, text input, high-DPI all work; initial load feels slow — address in step 2 via immutable caching, `opt-level = "z"` / `wasm-opt -Oz`, and lazy CJK font loading).

## Next task

Continue [[t-027-egui-web-remote|T-027]] **step 2**: decouple the editor's parameter access from engine atomics, serve the WASM web remote and `/ws` (with pairing code and immutable asset caching + smaller/faster startup) from `instruments-standalone`, and add a phone layout built from the same widgets.

**Read for that** — [[t-027-egui-web-remote|T-027]], [[standalone-and-remote-control|Standalone and remote control]], [[adr-0008-standalone-instrument-with-web-remote|ADR-0008]], `crates/gui/src/lib.rs`, `crates/piano/src/editor.rs`, `crates/standalone/src/main.rs`.

## Hints for the next session

- Build the WASM spike in `nix develop` with `scripts/build-web-spike.sh`. Pi 3 SSH alias `pi` (`192.168.178.143`) runs stock `kernel8.img` (`6.18.65+rpt-rpi-v8`, `performance` governor, NetworkManager `instruments-hotspot` profile, BlueZ 5.82).
- Step 2 load-time wins: `[profile.wasm-release]` with `opt-level = "z"` + `wasm-opt -Oz`, pre-compressed gzip/brotli + immutable content-hashed cache headers, and lazy-loading the 1.9 MB `InstrumentsKaiSC-Subset.ttf` only when Chinese is selected.
- Cross-build standalone for Pi 3 inside `nix develop` with `PKG_CONFIG_ALLOW_CROSS=1` + `PKG_CONFIG_LIBDIR`/`PKG_CONFIG_PATH` pointing at a temp `alsa.pc` + Pi's `libasound.so.2`, then `cargo-zigbuild build --release --target aarch64-unknown-linux-gnu.2.38 -p instruments-standalone`.
- Listening packs pending with the maintainer: T-094 (`data/t022/t094-2026-12-14/`), T-091, T-092, T-070; DAW checks pending: T-090, T-082, T-080/081, T-046/047, T-030, T-029.
