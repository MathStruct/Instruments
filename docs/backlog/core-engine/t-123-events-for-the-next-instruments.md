---
title: "T-123 — Performance events the next instruments need"
---
# T-123 — Performance events the next instruments need

**Status:** open (proposed) · **Scope:** rust, architecture · **Depends on:** T-122

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Refactoring*), [[hammond-organ-00-overview|Hammond organ 00]], [[pipe-organ-00-overview|Pipe organ 00]], [[electric-piano-00-overview|Electric piano 00]].

**Already there** ([[o-005-keyboards-by-midi-channel|O-005]]): the MIDI channel chooses the keyboard through `Instrument::route_key`, which returns key codes up to 254, and controller 11 moves the parameter named by `Instrument::EXPRESSION`. Both are the smallest change the organ needed; this task may replace them.

**What:** `instruments_dsp::Event` is the piano's: note on and off by key, three pedals, all off, gain. Missing for what comes next:

- release velocity on `NoteOff` (also useful for the piano's dampers, [[t-127-damper-motion-and-release-velocity|T-127]]);
- pitch bend, channel and key pressure, expression or swell, modulation;
- several manuals and pedals: the MIDI channel is dropped before the engine;
- per-note tuning and expression (CLAP note expressions, MPE);
- instrument-specific continuous controls (drawbars, stops, Leslie speed) as automatable parameters with sample-accurate changes.

Write an ADR first (`proposed`): one event enum for all with ignored variants, or an associated event type per `Engine`. Recommendation: one enum, because the plugin, the standalone app and the swap slot stay generic.

**Done when:** ADR accepted by the maintainer; the piano ignores the new variants bit-identically; both front ends translate the same MIDI through one shared function (today `plugin/src/audio.rs` and `standalone/src/midi.rs` each have their own); tests per event.

**Note (2026-12-24):** [[adr-0011-keyboards-as-key-codes-controls-as-parameters|ADR-0011]] answers most of this list: keyboards are key codes, continuous controls are parameters. What is left is the release velocity, `NoteOff { key, velocity: Option<f32> }`, `None` when the source sends none. It changes every `match` on the event in all instruments, so it is best done in one commit right after the instrument branches are merged. No instrument uses it yet: the piano's recordings carry no usable release velocities ([[t-127-damper-motion-and-release-velocity|T-127]]).
