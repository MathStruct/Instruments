---
title: "T-052 — Profiling on the Raspberry Pi 3: the whole engine, an A53 kernel, real-time behaviour and clock"
---
# T-052 — Profiling on the Raspberry Pi 3: the whole engine, an A53 kernel, real-time behaviour and clock

**Status:** open · **Area:** rust, piano · **Depends on:** T-028 (steps 1–2), T-008; part B also T-026

**Read for that:** [[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]] §4 (the Pi run, its tables) and *Decision*, [[t-028-raspberry-pi-3|T-028]] (build route D1, *Outcome*), [[piano-13-real-time-implementation|Piano 13]] (*SIMD on stable Rust*, *Threads*), [[piano-14-computational-cost|Piano 14]] (quality levels), [[problem-log|P-004]].

**What:** T-011 §4 measured only the string banks of the `modal-bench` spike on the Pi 3, without logging the CPU clock. Before T-028 step 4 fixes the Pi's default quality level, measure what the instrument really costs there and whether the A53 can be made faster.

*Part A — now (the engine `crates/dsp` exists; no standalone app needed):*

1. **Clock and throttling:** every Pi run logs `vcgencmd measure_clock arm`, `vcgencmd measure_temp` and `vcgencmd get_throttled` before, during (every 30 s) and after; governor `performance`. Repeat T-011's `scenario` levels section with this log; if the clock dropped below 1.2 GHz or `get_throttled` is non-zero, the T-011 §4 numbers are corrected (heatsink/fan noted).
2. **The whole engine offline:** a release binary in `crates/dsp` (an example next to `chord_attack.rs`) that renders the committed model through `PianoEngine` at 48 kHz, block 64, for T-011's dense pedalled passage and a 10-note chord attack (hammer contact, dampers, pedal, per-key overhead included): RTF on one core, ns per resonator-sample, **and the slowest block** (not only the mean). Compare with `modal-bench` on the same Pi: what the engine adds over the bare banks.
3. **An A53 kernel:** the in-order A53 ran plain loops as fast as pulp K=4 (2.25 ns both), i.e. latency-bound. In `modal-bench`, add pulp variants with more independent vectors in flight (K = 6, 8) and an interleaved update order, measure on the Pi and on the desktop. If one is clearly faster on the A53 without costing the desktop, propose it for `crates/dsp` (`resonator.rs`, `K`) — a real decision, so stop for the maintainer there.
4. **Where the time goes:** `perf record` / `perf stat` (cycles, instructions, IPC, cache misses) on the engine binary on the Pi, if `perf` is available on Raspberry Pi OS; otherwise skip and say so.

*Part B — after T-026 (standalone app) and T-028 step 3 (USB audio):*

5. **Real-time callback:** in the standalone app on the Pi, with a USB interface at 64 and 128 frames, 48 kHz: histogram of callback time against the deadline, xruns over a 30-minute dense passage, stock kernel vs `PREEMPT_RT`; with and without T-024's threads if it exists by then.

Results go into a table here and, where they change a number, into T-011 §4, Piano 14's Pi column, `NS_PER_RES_SAMPLE` in `tools/piano_cost_model.py` and P-004.

**Done when:** part A: the clock log shows the Pi ran at 1.2 GHz unthrottled (or T-011 §4 is corrected), the whole engine's RTF and worst block on the Pi are entered here, the K = 6/8 kernels are measured on both machines with a recommendation; part B: callback-time histogram and xrun count at 64 and 128 frames are entered, and T-028 step 4 has the numbers it needs for the default level.

## Outcome

—
