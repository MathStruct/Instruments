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
| [[t-087-physical-model-as-teacher\|T-087]] | Plan: reference tier of the physical model (offline); cheaper kinds fitted on its renders; live budget as a gate | julia, rust, piano | T-070 | open (planning) |
| [[t-091-precomputed-hammer-pulses\|T-091]] | Physical piano variant: precomputed hammer contact pulses instead of the Newton hammer (T-058 D3 b), scored with T-070's table | julia, rust, piano | T-070; T-055 (needed only if the Pi is short) | open |
| [[t-092-uncoupled-strings\|T-092]] | Physical piano variant: uncoupled strings with fitted two-stage decay (T-058 D2 b), the largest CPU cut left; scored with T-070's table | julia, rust, piano | T-070; T-055 (needed only if the Pi is short) | open |
