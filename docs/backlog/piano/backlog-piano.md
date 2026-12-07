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
| [[t-051-soft-layers-refit-experiment\|T-051]] | Experiment: Salamander's v1 and v2 as excitation layers of their own (refit, T-050 D1 c / T-035 D1 c), compared with T-035's tilt law | julia, piano | T-035 | open |
| T-056 | Sympathetic resonance (from T-010 D0): with the sustain pedal down the engine's bridge sum drives the low partials of all undamped keys ([[piano-09-dampers-pedals-sympathetic\|Piano 09]], [[piano-13-real-time-implementation\|Piano 13]]); on the measured model, with a coupling derived from the fitted prompt decay rates and an *amount* parameter; cost on the Pi (T-024, T-029) | rust, julia, piano | T-010 | open |
| [[t-062-fast-fourth-component\|T-062]] | A fast fourth component for partials 1–2 (P-007, from T-012): fitted per sample with the model's prompt and slow rates held, its rate smoothed over the keys; S = 4, no format change; a new model | julia, piano | T-012 | open |
| [[t-063-parametric-attack\|T-063]] | Parametric attack (P-005, from T-012): the residual's third-octave envelopes over 0.5 s per sampled key, layer and mic, resynthesised as filtered noise; re-measured against T-012's targets before the engine part; format v5 | julia, rust, piano | T-012, T-062 | open |
| T-057 | Mechanical noises (from T-010 D0): Salamander's `rel1–88` release noises and `pedalD/U` pedal noises, key bottom, hammer knock ([[piano-10-mechanical-noises\|Piano 10]]; the knock and ring after the strike are T-063's); first decide how noise reaches the plugin, since ADR-0007 keeps recordings out of the repository (a parametric noise model fitted to them, or a download) | julia, rust, piano | T-010 | open |
| T-058 | Physical strings (from T-010 D0): `model = "physical"` (format v6; T-063 takes v5) with a string count per key, polarisations, unison detune, strike position and hammer $m_H$, $K$, $p$, fitted in Julia to the velocity layers (T-035's p ≈ 3, β ≈ 0.12 as a start); the soundboard from T-012's modal design (`t012_modal.csv`, What 4) tuned against its targets (a)/(b), which also gives C3's fast fundamental (P-007); replaces the measured excitation; brings a real una corda (replacing T-010 D4's velocity shift) and the inspector's String scope. May split again when its page is written | julia, rust, piano | T-035 | open |
| T-059 | Coupled nonlinear hammer (from T-010 D0): hammer and string solved together during contact (Newton per sample) on T-058's model ([[piano-05-the-hammer\|Piano 05]]); replaces T-042's contact rise | rust, julia, piano | T-058 | open |
| T-060 | Phantom partials (from T-010 D0): longitudinal resonators driven by the squared transverse slope, bass only ([[piano-08-nonlinear-string\|Piano 08]]) | julia, rust, piano | T-059 | open |
| T-061 | Fit and validate, M5 (from T-010 D0): differentiable refinement of the physical model, MAESTRO validation with pedalling ([[piano-12-fitting-to-recordings\|Piano 12]]), with T-022's listening tests | julia, piano | T-058, T-022 | open |
