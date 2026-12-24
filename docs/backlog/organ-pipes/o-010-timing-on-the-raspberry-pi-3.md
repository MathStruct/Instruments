---
title: "O-010 — Timing on the Raspberry Pi 3"
---
# O-010 — Timing on the Raspberry Pi 3

**Status:** open · **Scope:** rust, ops · **Depends on:** O-004

**Read for that:** [[pipe-organ-14-computational-cost|Pipe organ 14]], [[t-055-profiling-on-the-raspberry-pi-3|T-055]].

**What:** run `cargo run --release -p instruments-pipe-organ --example load` and a live session on the Pi 3. Report buffer size, rate, registration, mean and worst load, and missed deadlines. If the full organ does not fit, choose savings: several threads, half rate for dark bass pipes, a cheaper room.

**Done when:** the numbers are on Pipe organ 14 and the registrations that play without dropouts are known.
