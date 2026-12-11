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
| [[t-075-treble-diagnosis\|T-075]] | Diagnose and correct the upper register | piano, julia, rust | T-074 | in progress |
