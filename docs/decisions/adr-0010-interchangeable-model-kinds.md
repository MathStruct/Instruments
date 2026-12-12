---
title: "ADR-0010 — Each instrument plays through interchangeable model kinds behind one engine interface; the physical model is live-capable and may teach the others"
---
# ADR-0010 — Each instrument plays through interchangeable model kinds behind one engine interface; the physical model is live-capable and may teach the others

**Status:** accepted (2026-12-12)

**Context:** the maintainer wants the code as modular as possible so that the way an instrument is simulated (physical modelling, spectral/modal modelling, a state-space model, or a variant of one) can be switched later, and the physical model to be usable for fitting cheaper kinds (2026-12-12). What exists: the `Instrument` and `Engine` traits in `crates/instrument` and the instrument-free `crates/plugin` (T-071); the piano's two kinds `measured-modal` and `physical`, chosen by the model file's `model` field and dispatched inside `PianoEngine` (T-067 D2); T-070's plan for model and engine variants; quality levels (T-029); an SSM reverb in planning (T-079).

**Decision:**

1. **Model kind is a property of the model file, not of the instrument.** An instrument crate holds one engine core per kind behind its `Engine`; adding a kind means an engine core, its model format variant, golden vectors from Julia, and nothing in `crates/plugin`, `crates/gui` or `crates/instrument`.
2. **Everything around the sound is kind- and instrument-free:** MIDI mapping (T-082), transpose (T-083), texts and languages (T-080, T-081), state envelope and presets, the room (T-078), the standalone app.
3. **One parameter list per instrument, shared by its kinds.** A parameter a kind does not support stays in the list (CLAP ids never change meaning) and is shown disabled with a hover text saying why. Switching kind is loading another model; a player-facing *Model* choice comes when T-070 D6 decides which kinds are offered.
4. **The physical model has two tiers:** *live* (the default; must meet the real-time budget on the desktop at the default quality and on the Pi 3 at *Low*) and *reference* (no real-time requirement; offline renders, bounces, and fitting).
5. **Cheaper kinds may be fitted on the physical reference's renders** as well as on recordings; the manifest records it and the licence follows the teacher's data (ADR-0007). Every kind is scored against held-out recordings, never only against the teacher.

**Rejected alternative:** one instrument crate or one plugin per kind (`piano-physical`, `piano-modal`): it duplicates parameters, presets, editor and state, and a project would lose its sound when the player changes kind. A cargo feature per kind: one binary could not compare or switch kinds (T-070 D3 (c)).

**Consequences:** parameter ids must be planned for all kinds of an instrument from the start; each kind costs golden vectors and maintenance, so T-070 D6's rule (remove what wins nowhere) applies to kinds too. The live tier's CPU budget becomes a checked limit (T-087 D3). Enables T-085's gap filling, T-086's extended keys and T-087's teaching from one physical model.
