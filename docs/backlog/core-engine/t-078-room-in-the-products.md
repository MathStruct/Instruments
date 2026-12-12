---
title: "T-078 — The room reverb in the demos, the plugin and the standalone app"
---
# T-078 — The room reverb in the demos, the plugin and the standalone app

**Status:** open · **Scope:** rust, dsp, plugin, standalone · **Depends on:** [[t-076-room-response|T-076]]; parts B and C on T-017

**Read for that:** [[t-076-room-response|T-076]] (*Design*, *Result*), [[t-029-quality-levels-and-cost-settings|T-029]] (quality levels), [[t-040-demo-renders|T-040]], [[t-026-standalone-app|T-026]], [[plugin-formats|Plugin formats]].

**What:** Put the T-076 room (`instruments_dsp::room`) behind the instruments, with the maintainer's defaults (2026-12-12):

- **A. Listening renders, best quality.** The demo renders ([[t-040-demo-renders|T-040]]) also get a version through the room in its best configuration (T-076's selected one: third-order images, octave walls, full late tail), rendered offline, so cost does not matter. The dry renders stay the reference for model changes; the room versions sit beside them on the `listening` branch. Can be done now (direct form offline is slow but bounded; an offline FFT path may come with T-017).
- **B. Plugin: reverb off by default.** A room on/off parameter plus wet level, default **off**; with it off the plugin's output, latency and cost are unchanged (no 24-sample latency). Turned on, it runs through T-017's convolver at the plugin's quality level (Ultra in offline bounce).
- **C. Standalone: on by default, a compromise between latency and quality.** Default room quality chosen from measurements on T-017's convolver: no added latency beyond the microphone stage's 24 samples, and a callback cost that leaves the piano its budget at 128 frames (the T-029 Medium target), e.g. second-order broadband early part plus a late tail truncated at −60 dB. The exact preset is decided from the numbers, recorded here.
- The shipped models already contain the Salamander room ([[t-077-microphone-model|T-077]], *Embedded microphone colour*); the room adds a second one. Say so in the parameter's tooltip and the demo listing.

**Done when:** A: room versions of all demo pieces published with a line in `demos/CHANGES.md`, level-matched to the dry ones. B: parameter default off; with it off, renders bit-identical to before and `clap-validator` passes; with it on, Julia/Rust parity and no audio-thread allocation. C: the default preset's latency and peak callback time measured on the reference machine and the Pi 3 (T-055), recorded with the choice.
