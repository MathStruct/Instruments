---
title: "T-119 — MIDI and CLAP conformance: tail, All Notes Off, high-resolution velocity"
---
# T-119 — MIDI and CLAP conformance: tail, All Notes Off, high-resolution velocity

**Status:** done (2026-12-22; CLAP/VST3 DAW bounce check pending) · **Scope:** rust, plugin, standalone · **Depends on:** —

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Bugs* 3 and 4), [[plugin-formats|Plugin formats]], [[t-010-pedals|T-010]].

**What:** - **Tail.** The plugin does not declare CLAP's `tail` extension (clack has it), and the VST3 wrapper then reports *no tail*. A host may cut the ringing strings and the room at the end of a bounce. Report the tail (infinite while something sounds is allowed) and check what hosts do with it.
- **CC 123 (All Notes Off)** is handled like CC 120 (All Sound Off): it cuts everything, the room included, and lifts the pedals. MIDI defines it as releasing the keys while the sustain pedal keeps holding. CC 124–127 imply it too and are ignored.
- **CC 88 (high-resolution velocity)** is ignored; CLAP notes already carry a full-resolution velocity.
- **Note choke** on the physical engine leaves the key's phantom resonators ringing: for C1 (MIDI 24) at full velocity they lie 11 dB below the board's own ring after 50–200 ms, and are gone after half a second. Clear them in `PhysicalEngine::choke`.
- **Metadata.** The descriptor's URL and the README name `DanielBoigk/Instruments`, the repository is `MathStruct/Instruments`: confirm which one is meant.

**Decided (maintainer, 2026-12-22):** CC 123 follows the MIDI definition. CC 120 stays the panic button.

**Done when:** Tests cover each controller in the plugin and the standalone app; a host test reads the tail while a note rings and after it has ended; a bounce in a CLAP and a VST3 host keeps the ringing (hardware/DAW check by the maintainer); validators pass.

## Result (2026-12-22)

- **CC 123 to 127** lift every held key like a note-off, the editor's keys included ([[t-046-keys-from-the-editor|T-046]] D2); the pedals, the ringing and the room stay. As before the message acts on the whole instrument, not on its channel only ([[t-026-standalone-app|T-026]], *Limits*). CC 120 is unchanged. The demo renderer reads MIDI files the same way.
- **CC 88** refines the velocity of the next note on its channel (and port): (velocity + CC 88 / 128) / 127, at most 1. Without the prefix every velocity is exactly as before. One type for both front ends, `instruments_instrument::VelocityPrefix`.
- **Tail:** infinite while the plugin is active, and `ProcessStatus::Sleep` still tells the host that the sound has ended. It does not follow the sound, because clap-wrapper 0.18 answers a CLAP `tail.changed` with VST3's `kLatencyChanged` restart, which can interrupt the sound at the first note, and a host that asks only once before the first note would remember "no tail". The cost: a VST3 host has no sleep status, so it may keep processing a silent instance.
- **Choke** clears the key's phantom resonators. C1 at full velocity, over the 0.2 s after the choke: they were 22 dB below the board's ring (RMS), now below the test's limit of −60 dB.
- **Metadata:** the repository is `MathStruct/Instruments` (maintainer, 2026-12-22). The descriptor's URL, the README, the site's base URL and links, and the preview address in `deploy.yml` name it.
- Tests: `host.rs` (CC 123–127 equal a note-off sample for sample, with and without the pedal; CC 88 equals CLAP's velocity; the tail before, during and after a note), `standalone/src/midi.rs`, `notes.rs`, `demos.rs`, `piano_physical_spec.rs` (failing before the fix).

- Gates on the cloud machine: Rust 1177 of 1177, Julia 175,737 of 175,737, clippy and the GUI smoke test clean; `clap-validator` 38 passed, 0 failed, 6 skipped; `vst3-validator` 47 of 47.

## Review triage (2026-12-22)

Dual-family review of Claude Opus 5.6's implementation by **Gemini Neon** and **Codex (`gpt-6.3-astra`)**; fixes implemented by Gemini Neon and independently rechecked by **Codex (`gpt-6.3-astra`/`gpt-6.2-sol`)** and **Claude (`opus`/`sonnet`)**:

- **H1 (Codex, verified by Gemini, fixed):** `clack-extensions 0.2.0`'s `PluginTail` trampoline called `plugin.audio_processor()?.as_ref()` on `[main-thread,audio-thread]` while `process` holds `&mut AudioProcessor` (Rust aliasing UB on concurrent host/VST3 queries). Replaced with a local constant `ConstantInfiniteTail` (`crates/plugin/src/tail.rs`) returning `i32::MAX as u32` without dereferencing `plugin` or borrowing `AudioProcessor`, backed by a barrier-synchronized concurrent test.
- **L1 (Both, fixed):** CC 120 (All Sound Off) and CC 121 (Reset All Controllers) now clear pending CC 88 `velocity_prefix` in both plugin and standalone (including cross-channel and cross-port tests).
- **L2 (Both, fixed):** Added CC 121 handling to `crates/demos/src/midi.rs` with regression test so the demo renderer matches [[plugin-formats|Plugin formats]].
- **L3 (Both, documented & tested):** Explicit MSB 127 saturation (`1.0`) in `VelocityPrefix::take` documented and covered by unit tests.
- **M4 (Codex, pre-existing gap, deferred):** CLAP `NOTE_END` voice-lifecycle emission remains unimplemented and is tracked separately from T-119's scope.

**Left:** a bounce in a CLAP and a VST3 host (maintainer). While the editor waits to learn a controller, a keyboard that sends CC 88 with every note is learnt as CC 88 if a note is played.
