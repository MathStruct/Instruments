---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-028-raspberry-pi-3|T-028]] **steps 5–6 done** (2026-12-15; T-028 moved to [[done|Done]], live Pi 3 `sudo` hotspot & phone BLE MIDI demo pending with maintainer). Added NetworkManager Wi-Fi hotspot fallback (`scripts/pi-hotspot.sh` + 56 stub tests), pure-Rust BLE-MIDI 1.0 packet decoder (`crates/standalone/src/ble_midi.rs`), Linux BlueZ BLE MIDI peripheral (`crates/standalone/src/ble_bluez.rs`, reusing `zbus 5.19.0`, per-device `Input` retirement on BlueZ disconnect, `--ble-midi`/`--ble-name` and `[midi] ble`/`ble_name`, default on for `aarch64`), and Pi BlueZ setup/Central pairing helper (`scripts/pi-ble-midi.sh` + 46 stub tests). Triaged and fixed all 8 Codex review findings with regression tests, cross-built `aarch64-unknown-linux-gnu.2.38`, verified 53/53 native `aarch64` standalone tests + 56 + 46 shell tests and a live UR22 + BlueZ D-Bus check on the Pi 3, and passed all local gates (`fmt`, `clippy`, `deny`, `nextest`).

## Next task

Start [[t-027-egui-web-remote|T-027]] (egui web remote over WebSocket served by `instruments-standalone`), or pending piano proposals (`T-085`/`T-086`/`T-079`).

**Read for that** — [[t-027-egui-web-remote|T-027]], [[standalone-and-remote-control|Standalone and remote control]], [[adr-0008-standalone-instrument-with-web-remote|ADR-0008]] (note: ADR-0008 is `proposed`; confirm with maintainer before building on it if needed).

## Hints for the next session

- Pi 3 SSH alias `pi` (`192.168.178.143`) runs stock `kernel8.img` (`6.18.65+rpt-rpi-v8`, `performance` governor, cores `0-3`, NetworkManager 1.52.1 + `dnsmasq-base`, BlueZ 5.82). `sudo` requires a password; maintainer demo commands for T-028 steps 5–6 are in [[done|Done]] / [[backlog|Backlog]].
- Cross-build standalone for Pi 3 inside `nix develop` with `PKG_CONFIG_ALLOW_CROSS=1` + `PKG_CONFIG_LIBDIR`/`PKG_CONFIG_PATH` pointing at a temp `alsa.pc` + Pi's `libasound.so.2`, then `cargo-zigbuild build --release --target aarch64-unknown-linux-gnu.2.38 -p instruments-standalone`.
- Listening packs pending with the maintainer: T-094 (`data/t022/t094-2026-12-14/`), T-091, T-092, T-070; hardware/DAW checks pending: T-028 (hotspot/BLE demo), T-090, T-082, T-080/081, T-046/047, T-030, T-029.
