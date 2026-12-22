---
title: "T-120 — Standalone MIDI at its time within the block"
---
# T-120 — Standalone MIDI at its time within the block

**Status:** open (proposed) · **Scope:** rust, standalone · **Depends on:** —

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Bugs* 5), [[t-026-standalone-app|T-026]].

**What:** `Player::render_into` drains all waiting MIDI at the start of a callback, so every event lands on a block boundary: up to 2.7 ms of jitter at 128 frames and 48 kHz, 4 ms at the Pi's 192. A chord's or a repetition's timing is quantised to the buffer. Stamp each message when it arrives, map that clock to the audio callback's, play it one buffer later at its place in the block, and split the block there as the plugin does. This trades the jitter for a constant delay of at most one buffer.

**To decide:** default on, or an option. The added constant delay matters most on the Pi.

**Done when:** A test with events at known times finds them within one sample (synthetic clock); added delay and remaining jitter measured on the desktop and the Pi 3 and written here; no allocation in the callback.
