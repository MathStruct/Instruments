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
| [[t-085-models-from-maps-and-maestro\|T-085]] | Physical models fitted from MAPS (both setups) and MAESTRO (one year first); unrecorded keys and velocities from the fit's curves; separate CC BY-NC-SA downloads | julia, data, piano | T-061, T-014 | open (D1–D5 proposed) |
| [[t-086-keys-outside-the-instruments-range\|T-086]] | *Key range* option: keys beyond A0–C8 extrapolated by Julia into the model file (physical only) | julia, rust, piano | T-061 | open (D1–D5 proposed) |
| [[t-093-physical-reference-tier-and-live-budget\|T-093]] | Offline-only `Reference` quality level in the Rust engine (2× oversampling, full coupled Newton hammer, all modes/sympathetic/phantoms, no culling, deeper tails) and checked desktop live CPU budget gate | rust, piano | T-087, T-029, T-024 | in progress |
| [[t-094-measured-modal-student-from-reference-renders\|T-094]] | First student: Julia teaching driver rendering a dense grid with `Reference` and refitting `measured-modal` on recordings + teacher renders, scored on held-out T-022 / T-066 | julia, piano | T-093, T-087 | open |
