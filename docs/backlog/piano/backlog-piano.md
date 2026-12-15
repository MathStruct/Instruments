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
| [[t-095-physical-units-in-editor-and-model\|T-095]] | Relate editor and piano parameters as closely as possible to physical quantities and units | rust, piano, plugin, gui, docs | T-068, T-080, T-089 | open (D1–D5 proposed) |
| [[t-096-piano-from-published-physical-measurements\|T-096]] | First-principles physical piano built from published acoustics-literature measurements (MIT-licensed model) | julia, data, piano, docs | T-058, T-060, T-067 | open (D1–D5 proposed) |
| [[t-097-spectral-modelling-piano\|T-097]] | Plan: a spectral-modelling piano kind, trained on physical-model renders (feasibility spike first) | julia, rust, piano | T-093, T-094, ADR-0010 | open (planning, D1–D5 proposed) |
