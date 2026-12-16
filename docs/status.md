---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-108-bass-strings-noise|T-108]] **the hiss over the bass strings** (2026-12-16): T-063's attack table held the strings' misfit as noise wherever its frames could not see between the partials. Refitted from between the partials only; new model `salamander-c5/2026-12-16` (only `attack.power_db` and the golden vectors changed, format v8 and engine as before). At A0–D#1, 1.3–2 kHz, the level between the partials goes from +24 to −8 dB against the recordings. Before that: the standalone's `--port` and the web remote starting by itself only on a headless system. Both are in release `20261216.2` (a draft on GitHub until the maintainer publishes it), which replaces `20261216.1`.

## Next task

[[t-079-ssm-reverb|T-079]] — Plan: a state-space-model reverb as an opt-in alternative to convolution (design + cost estimate + small Julia feasibility fit against one T-076 response).

**Read for that** — [[t-079-ssm-reverb|T-079]], [[t-076-room-response|T-076]] (*Design*, *Result*), [[t-078-room-in-the-products|T-078]].

## Hints for the next session

- Build the embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or pass `--web-dir target/web-remote` at runtime).
- Cross-build standalone for Pi 3 inside `nix develop` with `INSTRUMENTS_WEB_DIR=target/web-remote` + `PKG_CONFIG_ALLOW_CROSS=1` + `PKG_CONFIG_LIBDIR`/`PKG_CONFIG_PATH` pointing at a temp `alsa.pc` + Pi's `libasound.so.2`, then `cargo-zigbuild build --release --target aarch64-unknown-linux-gnu.2.38 -p instruments-standalone`.
- T-108 uncovered string energy the measured model lacks (low bass above 2 kHz, top keys' attack): [[t-109-missing-string-energy|T-109]], proposed.
- Live hardware checks pending with the maintainer: T-108 bass listening; T-027 phone + Pi web remote acceptance; listening packs T-094 (`data/t022/t094-2026-12-14/`), T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
