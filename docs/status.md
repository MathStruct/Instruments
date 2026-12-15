---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-055-profiling-on-the-raspberry-pi-3|T-055]] **done** and [[t-028-raspberry-pi-3|T-028]] **step 3 done** (2026-12-14/15, on the maintainer's Pi 3 + Steinberg UR22 + Novation Impulse 61). Fixed `Output::select` to fall through unopenable `hw:` ALSA entries to `plughw:`, measured UR22 electrical loopback latency (~5.0–5.5 ms MIDI-to-analog at 64 frames, ~6.0–7.0 ms at 128 frames), and implemented four cross-family-reviewed (Claude Opus + GLM-5.3) Pi 3 DSP optimisations (`pedal_breath` active-prefix packing, `AttackBank` NEON/AVX `pulp` SIMD + lazy 3-slot knot caches, `Executor::execute_with` parallel `AttackBank` overlap, bit-exact `contact::shares` 51× deduplication). Ran the full clock-logged (`1.2 GHz`, `throttled=0x0`) T-055 part B matrix (Chopin Etude Op. 10 No. 4, 64/128/192/256 frames, `1T` vs `3T`, plus 30-min endurance) on both `PREEMPT_RT` and stock `kernel8.img`: **stock `kernel8.img`** beat `PREEMPT_RT` on multi-threaded USB audio (**0 xruns over 30 min** at `3T 192 low`, worst 92.69 % at `prio=40` / 62.61 % in 20 s at `prio=70`, vs 2 xruns on RT) because RT threads Pi 3's 8 kHz `dwc_otg_sim-fiq` IRQ.

## Next task

Finish [[t-028-raspberry-pi-3|T-028]] **step 4 & D3** (maintainer decision: switch Pi 3 D3 back to stock `kernel8.img` and set standalone `aarch64` defaults in `crates/standalone/src/settings.rs` — e.g. `quality = Low`, `threads = 3`, `buffer = 192`, `room = off`), then T-028 steps 5–6 (Wi-Fi hotspot, BLE MIDI) or **T-027** (egui web remote) or pending piano proposals (`T-085`/`T-086`/`T-079`).

**Read for that** — [[t-028-raspberry-pi-3|T-028]], [[t-055-profiling-on-the-raspberry-pi-3|T-055]] (Part B), `crates/standalone/src/settings.rs`.

## Hints for the next session

- Pi 3 SSH alias `pi` is configured in `~/.ssh/config` (`192.168.178.143`); currently restored to `PREEMPT_RT` (`6.18.65-rt`, `performance` governor, `isolcpus=3`). Multi-thread runs must pass `taskset -c 0-3` unless `isolcpus=3` is removed from `/boot/firmware/cmdline.txt`.
- On `PREEMPT_RT`, `--rt-priority 70` (> `FF 50`) starves Pi 3's threaded `dwc_otg` USB IRQs and silently slows audio by −24 %; use `--rt-priority 40` on RT, or run stock `kernel8.img` where `dwc_otg` stays in hard-IRQ context.
- 192 frames (4.0 ms) is the smallest buffer aligned to both 48-frame (1 ms) USB URBs and `MAX_BLOCK = 64` chunks under `cpal`'s 2-period ALSA buffering.
- Cross-build standalone for Pi 3 with `cargo-zigbuild --release --target aarch64-unknown-linux-gnu.2.38` pointing `PKG_CONFIG_LIBDIR`/`PKG_CONFIG_PATH` at a temp `alsa.pc` + Pi's `libasound.so.2`.
- Listening packs pending with the maintainer: T-094 (`data/t022/t094-2026-12-14/`), T-091, T-092, T-070; DAW checks pending: T-090, T-082, T-080/081, T-046/047, T-030, T-029.
