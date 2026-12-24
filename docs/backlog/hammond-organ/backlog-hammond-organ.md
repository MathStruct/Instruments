---
title: "Hammond organ — open tasks"
---
# Hammond organ — open tasks

Started 2026-12-23 at the maintainer's request, before the piano is finished, on a branch of its own. Tasks here are numbered **H-nnn**, so that they do not collide with the `T-` numbers given out on other branches; the next free number is **H-010**. They replace T-032. Spec: [[spec-004-hammond-organ|Spec 004]]; the physics: [[hammond-organ-00-overview|Hammond organ 00]]–14.

**Reused from the platform:** [[overview|Overview]], [[model-pipeline|Model pipeline]], [[plugin-formats|Plugin formats]].

Done tasks: [[done|Done]]. The rules: [[backlog|Backlog]].

| Task | What | Area | Depends on | Status |
| --- | --- | --- | --- | --- |
| [[h-001-hammond-spec\|H-001]] | The spec | spec | T-072 | done |
| [[h-002-engine-stage-1\|H-002]] | The engine, stage 1: wheels to Leslie | rust, dsp | H-001 | in progress (review pending) |
| [[h-003-review-and-listening\|H-003]] | Independent review and first listening | review | H-002 | open |
| [[h-004-measured-parameters\|H-004]] | Replace estimates by documented or measured values; Julia golden vectors | julia, data | H-002 | in progress |
| [[h-005-plugin-and-app\|H-005]] | The organ in the plugin and the app | rust | T-122, T-123, H-003 | in progress |
| [[h-006-raspberry-pi-3\|H-006]] | Measure on the Raspberry Pi 3 | rust | H-002 | open |
| [[h-007-the-rest-of-the-console\|H-007]] | Preset keys, motor start, dirty contacts and more | rust, dsp | H-002 | built, review pending |
| [[h-008-settings-to-experiment\|H-008]] | Settings to experiment with | rust, dsp | H-002 | in progress (review pending) |
| [[h-009-key-resistances\|H-009]] | The wires of the key contacts, and the high wheels | rust, data | H-002 | in progress (review pending) |

**Next:** H-003.
