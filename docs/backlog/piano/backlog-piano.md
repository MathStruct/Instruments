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
| [[t-070-model-variants-and-selector\|T-070]] | Spike: inventory of the alternatives the piano tasks turned down; build them as model variants (own fit) or engine variants (same data) chosen in `PianoEngine` and the render tools, invalid combinations refused; score each with T-022, T-066, attack error and CPU; first the ablations and the convolution soundboard; keep, offer to players, or remove (D1–D6 proposed) | docs, julia, rust, piano | T-067, T-061; T-017 for the convolution | open |
| [[t-085-models-from-maps-and-maestro\|T-085]] | Physical models fitted from MAPS (both setups) and MAESTRO (one year first); unrecorded keys and velocities from the fit's curves; separate CC BY-NC-SA downloads | julia, data, piano | T-061, T-014 | open (D1–D5 proposed) |
| [[t-086-keys-outside-the-instruments-range\|T-086]] | *Key range* option: keys beyond A0–C8 extrapolated by Julia into the model file (physical only) | julia, rust, piano | T-061 | open (D1–D5 proposed) |
| [[t-087-physical-model-as-teacher\|T-087]] | Plan: reference tier of the physical model (offline); cheaper kinds fitted on its renders; live budget as a gate | julia, rust, piano | T-070 | open (planning) |
| [[t-090-note-settings-from-a-right-click-on-a-key\|T-090]] | A right click on a key of the editor's keyboard opens that note's settings (popup with the inspector's fields), without striking it | rust, gui, piano | T-082 | open (D1–D3 proposed) |
