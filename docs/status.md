---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-027-egui-web-remote|T-027]] **step 2 (egui web remote & standalone server) done & [[adr-0008-standalone-instrument-with-web-remote|ADR-0008]] accepted** (2026-12-15). Decoupled `crates/gui` and `PianoEditor` behind `ParamAccess` + `PianoBackend`, added `WidthClass::Phone` (`< 480 pt`) stacked controls, made the 1.9 MB CJK font opt-in (`embedded-cjk-font` default feature + runtime `i18n::install_cjk_font`), added `crates/remote-protocol` (`PROTOCOL_VERSION = 1`, `MAX_MESSAGE_BYTES = 262_144`), `crates/remote-ui`, `scripts/build-web-remote.sh` (**5.50 MB raw / 1.75 MB gzip** total — 41% smaller than step 1), and `instruments-standalone`'s lock-free `RemoteTelemetry`/`HOST_CHANGED` audio bridge + `axum` HTTP & `/ws` server (local-network peer IP check, CSWSH `Origin` check, 6-digit `0600`-persisted CSPRNG pairing code, per-IP rate limiting, immutable gzipped assets, lazy CJK font endpoint, MIDI CC broadcast, and per-client note cleanup). Triaged and fixed all 6 GLM-5.3 independent review findings + 5 audit items with regression tests; all Rust, WASM, `cargo deny`, `clap-validator`, X11 GUI smoke, and Julia gates green.

## Next task

[[t-079-ssm-reverb|T-079]] — Plan: a state-space-model reverb as an opt-in alternative to convolution (design + cost estimate + small Julia feasibility fit against one T-076 response).

**Read for that** — [[t-079-ssm-reverb|T-079]], [[t-076-room-response|T-076]] (*Design*, *Result*), [[t-078-room-in-the-products|T-078]].

## Hints for the next session

- Build the embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or pass `--web-dir target/web-remote` at runtime).
- Cross-build standalone for Pi 3 inside `nix develop` with `INSTRUMENTS_WEB_DIR=target/web-remote` + `PKG_CONFIG_ALLOW_CROSS=1` + `PKG_CONFIG_LIBDIR`/`PKG_CONFIG_PATH` pointing at a temp `alsa.pc` + Pi's `libasound.so.2`, then `cargo-zigbuild build --release --target aarch64-unknown-linux-gnu.2.38 -p instruments-standalone`.
- Live hardware checks pending with the maintainer: T-027 phone + Pi web remote acceptance; listening packs T-094 (`data/t022/t094-2026-12-14/`), T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
