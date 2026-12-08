---
title: "Piano — open tasks"
---
# Piano — open tasks

The physical-model piano.

**Pages:** [[spec-001-physical-piano|Spec 001]] · [[spec-003-piano-editor|Spec 003 (editor)]] · [[piano-00-overview|Piano series]] · [[piano-model-file|Piano model file]]

**Working notes** (drivers, engine, editor, data): [[piano-notes|Piano notes]].

Done tasks: [[done|Done]]. The rules: [[backlog|Backlog]].

| Task | What | Area | Depends on | Status |
| --- | --- | --- | --- | --- |
| T-022 | Evaluation protocol: held-out set, objective metrics, ABX and MUSHRA-style listening tests ([[testing-and-evaluation\|Testing and evaluation]]) | piano | T-007 | open |
| T-024 | Multithreading across keys: CLAP's thread-pool extension in the plugin, own real-time worker threads in the standalone app. Not needed on the desktop; **needed on the Raspberry Pi 3 for Ultra** (T-011 §4: peak 1.4 cores, 0.40 on four threads) ([[piano-13-real-time-implementation\|Piano 13]], *Threads*) | rust | T-011, T-008 | open |
| T-029 | Quality levels and cost settings in the engine (culling, separate low partials, $f_\text{max}$, sympathetic multirate, engine rate cap, adaptive quality, offline Ultra via CLAP `render`) ([[piano-14-computational-cost\|Piano 14]]) | rust, piano | T-008, T-025 | open |
| T-030 | Piano settings export/import: write all user settings to a file and load them back (versioned, validated on load, file I/O off the audio thread), from the GUI | rust, piano | T-019, T-020 | open |
| T-067 | Format v7, Rust physical engine & real una corda (from T-058 D0/D3/D4): `model = "physical"` alongside `measured-modal`, coupled nonlinear hammer (Newton in Rust, T-059), modal soundboard + passive bridge, real una corda (replacing T-010 D4), refitted parametric knock (D5), golden parity, T-066 MAESTRO A/B | rust, julia, piano | T-058 | open |
| T-068 | Editor inspector *String* scope (from T-058 D0, [[spec-003-piano-editor\|Spec 003]]): `Instrument → Note → String`, per-string overrides (`STRG` state / preset `[strings]`), variable string counts 1–3 across keys, GUI frame & smoke tests | rust, piano | T-067, T-047 | open |
| T-060 | Phantom partials (from T-010 D0): longitudinal resonators driven by the squared transverse slope, bass only ([[piano-08-nonlinear-string\|Piano 08]]) | julia, rust, piano | T-067 | open |
| T-061 | Fit and validate, M5 (from T-010 D0): differentiable refinement of the physical model, MAESTRO validation with pedalling ([[piano-12-fitting-to-recordings\|Piano 12]]), with T-022's listening tests | julia, piano | T-067, T-022 | open |
