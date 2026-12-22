---
title: "T-119 — MIDI and CLAP conformance: tail, All Notes Off, high-resolution velocity"
---
# T-119 — MIDI and CLAP conformance: tail, All Notes Off, high-resolution velocity

**Status:** open (proposed) · **Scope:** rust, plugin, standalone · **Depends on:** —

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Bugs* 3 and 4), [[plugin-formats|Plugin formats]], [[t-010-pedals|T-010]].

**What:** - **Tail.** The plugin does not declare CLAP's `tail` extension (clack has it), and the VST3 wrapper then reports *no tail*. A host may cut the ringing strings and the room at the end of a bounce. Report the tail (infinite while something sounds is allowed) and check what hosts do with it.
- **CC 123 (All Notes Off)** is handled like CC 120 (All Sound Off): it cuts everything, the room included, and lifts the pedals. MIDI defines it as releasing the keys while the sustain pedal keeps holding. CC 124–127 imply it too and are ignored.
- **CC 88 (high-resolution velocity)** is ignored; CLAP notes already carry a full-resolution velocity.
- **Note choke** on the physical engine leaves the key's phantom resonators ringing: for C1 (MIDI 24) at full velocity they lie 11 dB below the board's own ring after 50–200 ms, and are gone after half a second. Clear them in `PhysicalEngine::choke`.
- **Metadata.** The descriptor's URL and the README name `DanielBoigk/Instruments`, the repository is `MathStruct/Instruments`: confirm which one is meant.

**To decide:** whether CC 123 keeps today's behaviour for hosts that use it as a panic button. The standalone's `pedal_travel_and_controllers` test pins the current behaviour.

**Done when:** Tests cover each controller in the plugin and the standalone app; a host test reads the tail while a note rings and after it has ended; a bounce in a CLAP and a VST3 host keeps the ringing (hardware/DAW check by the maintainer); validators pass.
