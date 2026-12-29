---
title: "O-012 — Even out the room's work"
---
# O-012 — Even out the room's work

**Status:** open, waits for [[o-010-timing-on-the-raspberry-pi-3|O-010]] · **Scope:** rust, dsp · **Depends on:** O-004

**What:** the reverberation is a convolution whose largest transform spans 16 384 samples and falls into one buffer. With the full organ this makes the worst buffer heavier than the average one ([[o-004-organ-engine|O-004]]). `Partitioning::max_block` in `crates/pipe-organ/src/dsp/room.rs` can spread the work: smaller blocks mean smaller transforms and more multiplications, with the same sound.

**Tried (2026-12-24):** the room alone, `--example spikes` at 48 kHz on the cloud machine, share of the buffer's time, two runs per setting. The machine's speed changed by up to 1.5 times between runs, so only large differences count.

| Largest block | Average | Worst at 64 samples | Worst at 128 | Worst at 256 |
| --- | --- | --- | --- | --- |
| 8192 (built) | 0.5 to 0.7 % | 4.3 to 6.4 % | 2.4 to 3.2 % | 1.3 to 1.9 % |
| 2048 | 0.9 to 1.3 % | 2.7 to 3.3 % | 2.4 to 3.1 % | 1.9 to 2.6 % |

With the full organ the worst buffer at 64 samples fell from 23 to 32 % to 17 to 20 %. At 128 and 256 samples no gain was visible.

**Decision so far:** left at 8192. It helps only at 64 samples, costs average load, and the Pi 3 runs at 192 samples. The Pi's small cache may change the result, so measure both there first.

**Done when:** both settings are measured on the Pi 3 and the better one is built in.
