---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-028-raspberry-pi-3|T-028]] **D3 decided & step 4 done** (2026-12-15, on the maintainer's Pi 3 + Steinberg UR22 + Novation Impulse 61). Switched the Pi 3 back from `PREEMPT_RT` to stock `kernel8.img` (`6.18.65+rpt-rpi-v8`, `SMP PREEMPT`, `performance` governor) and removed `isolcpus=3` (`Cpus_allowed_list: 0-3`). Set standalone `aarch64` defaults in `crates/standalone/src/settings.rs` and `main.rs` to **`quality = Low`** (`default_quality()`, mirroring `room` preset precedence), **`threads = 3`**, **`buffer = 192`** (4.0 ms, aligned to both 1 ms USB URBs and `MAX_BLOCK = 64`), keeping `room = off` and `rt_priority = 70`. Verified all 15 cross-built `aarch64` standalone tests on the Pi 3, ran a zero-flag live UR22 playback check (`0 xruns`, worst `43.37 %` across 5,675 callbacks, no `taskset`), triaged Codex review, and passed all local gates.

## Next task

Finish [[t-028-raspberry-pi-3|T-028]] **steps 5–6** (Pi 3 Wi-Fi hotspot fallback + Bluetooth LE MIDI via BlueZ), or start **T-027** (egui web remote) or pending piano proposals (`T-085`/`T-086`/`T-079`).

**Read for that** — [[t-028-raspberry-pi-3|T-028]], [[standalone-and-remote-control|Standalone and remote control]].

## Hints for the next session

- Pi 3 SSH alias `pi` is configured in `~/.ssh/config` (`192.168.178.143`); running stock `kernel8.img` (`6.18.65+rpt-rpi-v8`, `performance` governor, all 4 cores `0-3` active without `isolcpus=3`; backups at `/boot/firmware/{config,cmdline}.txt.rt-bak`).
- If ever booting `PREEMPT_RT` again on Pi 3, pass `--rt-priority 40` so `3T` workers do not starve threaded `FF 50` `dwc_otg` USB IRQs.
- Cross-build standalone for Pi 3 with `cargo-zigbuild --release --target aarch64-unknown-linux-gnu.2.38` pointing `PKG_CONFIG_LIBDIR`/`PKG_CONFIG_PATH` at a temp `alsa.pc` + Pi's `libasound.so.2`.
- Listening packs pending with the maintainer: T-094 (`data/t022/t094-2026-12-14/`), T-091, T-092, T-070; DAW checks pending: T-090, T-082, T-080/081, T-046/047, T-030, T-029.
