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
| [[t-010-pedals\|T-010]] | Pedals (continuous sustain, sostenuto, soft); proposed split of the rest of M4/M5 into tasks (D0). Originally: Piano M4/M5: coupled hammer, pedals, sympathetic resonance, noises (Salamander: key-release noises `rel1–88`, pedal noises), phantom partials; differentiable refinement and MAESTRO validation | julia, rust, piano | T-009 | open (page written, decisions pending) |
| T-012 | Spike (P-005): soundboard radiation responses from Salamander's two mics (residual method) vs a designed modal response | julia, piano | T-006 | open |
| T-022 | Evaluation protocol: held-out set, objective metrics, ABX and MUSHRA-style listening tests ([[testing-and-evaluation\|Testing and evaluation]]) | piano | T-007 | open |
| T-024 | Multithreading across keys: CLAP's thread-pool extension in the plugin, own real-time worker threads in the standalone app. Not needed on the desktop; **needed on the Raspberry Pi 3 for Ultra** (T-011 §4: peak 1.4 cores, 0.40 on four threads) ([[piano-13-real-time-implementation\|Piano 13]], *Threads*) | rust | T-011, T-008 | open |
| T-029 | Quality levels and cost settings in the engine (culling, separate low partials, $f_\text{max}$, sympathetic multirate, engine rate cap, adaptive quality, offline Ultra via CLAP `render`) ([[piano-14-computational-cost\|Piano 14]]) | rust, piano | T-008, T-025 | open |
| T-030 | Piano settings export/import: write all user settings to a file and load them back (versioned, validated on load, file I/O off the audio thread), from the GUI | rust, piano | T-019, T-020 | open |
| [[t-051-soft-layers-refit-experiment\|T-051]] | Experiment: Salamander's v1 and v2 as excitation layers of their own (refit, T-050 D1 c / T-035 D1 c), compared with T-035's tilt law | julia, piano | T-035 | open |
