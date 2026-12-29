---
title: "O-004 — The organ engine: wind, swell box, room"
---
# O-004 — The organ engine: wind, swell box, room

**Status:** in progress (built 2026-12-23; reviewed by two other model families 2026-12-29, [[t-133-assemble-the-instruments|T-133]]) · **Scope:** rust, dsp · **Depends on:** O-002, O-003

**Read for that:** [[spec-005-pipe-organ|Spec 005]], [[pipe-organ-13-real-time-implementation|Pipe organ 13]], [[pipe-organ-08-the-wind-system|08]].

**What:** `crates/pipe-organ`: all 874 pipes as fixed states, stops, couplers, wind, tremulant, swell box, room, and an implementation of `Instrument` and `Engine`.

**How:**

- Eight pipes advance together per vector group. Only pipes with an open valve, or still ringing above 8·10⁻⁵ Pa, are computed.
- Everything runs in 16-sample chunks at 44.1 or 48 kHz. Events act on that grid, so the output does not depend on the host's buffer size. Host rates from 88.2 to 192 kHz are upsampled at the end.
- At other rates (32, 64, 384 kHz) the pipe's design is recomputed for the rate (`at_rate` in `model_file.rs`). An earlier version treated another rate as another pitch: pipes were up to 12 dB too loud at 22 kHz and the treble up to 30 cents off. Two tests now cover this. Rates down to 1 kHz are accepted because validators probe them; pipes too high for the rate are silent.
- Each division has a chest whose pressure follows the wind demand of its sounding pipes as a damped second-order system. The tremulant modulates the Swell's chest.
- The room is a synthetic stone church (3 s in the bass, 0.9 s at 8 kHz) by convolution.
- One thread. Sustain, sostenuto and soft pedal do nothing.

**Checked:** pitch and loudness of every stop at nine and six host rates, retuning, block sizes, no allocation, stops and couplers on held keys, wind sag, tremulant, swell box, stability from 1.2 to 768 kHz.

**CPU:** Measured on a 2.1 GHz Xeon cloud machine, 48 kHz, buffer 128, one thread, 8 s per case, two runs, no deadline missed: default registration with 4 + 1 keys (9 pipes) 3 % of real time; all stops and couplers with 6 + 1 keys (101 pipes) 12 %; with 10 + 2 keys (160 pipes) 16 to 18 % on average. Single buffers took up to 96 % in that last case, but those were pauses of the shared machine: with the fastest of seven identical runs taken for each buffer (`--example spikes`, 140 pipes), the full organ needs 13.6 % on average and 17.7 % at worst at 128 samples, 21.8 % at 64 and 15.6 % at 256. The room causes the difference between average and worst; without it the worst is 13.1 %. Not measured on a Pi 3 ([[o-010-timing-on-the-raspberry-pi-3|O-010]]).
