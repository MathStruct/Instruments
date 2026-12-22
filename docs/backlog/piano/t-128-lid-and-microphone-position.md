---
title: "T-128 — Lid and microphone position (Spec 001's missing controls)"
---
# T-128 — Lid and microphone position (Spec 001's missing controls)

**Status:** open (proposed) · **Scope:** julia, rust, gui, piano · **Depends on:** T-126, T-077

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Soundboard*), [[spec-001-physical-piano|Spec 001]] (requirement 6), [[t-077-microphone-model|T-077]], [[piano-11-radiation-and-room|Piano 11]].

**What:** Spec 001 lists *soundboard/lid character* and *mic position (virtual mics)* among the first controls. Neither exists. The measured model has the two Salamander microphones baked in. T-077's microphone model (geometry, delay, directivity, reflections) is implemented in Rust with golden parity but not connected to any instrument.

- Physical models: radiate from the bridge shapes of T-126 to two or more virtual microphones; player and audience view; lid open, half and closed as early reflections and shading.
- Measured model: width and balance only, honestly labelled; no invented positions.
- Optionally several stereo outputs (close, room) for mixing in the host.

**To decide:** which of these belong to the first version; whether the spec's list is changed instead.

**Done when:** Each control changes level, delay and spectrum as T-077 predicts (test on a point source); moving a microphone while playing makes no click; the capability system disables what a kind cannot do; Spec 001's list matches the plugin.
