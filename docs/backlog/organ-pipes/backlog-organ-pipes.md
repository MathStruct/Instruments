---
title: "Organ pipes (pipe organ) — open tasks"
aliases: ["backlog/pipe-organ/backlog-pipe-organ"]
---
# Organ pipes (pipe organ) — open tasks

What is built: [[spec-005-pipe-organ|Spec 005]], a small two-manual organ with pedal whose pipes are computed from published physics. Started before the piano was finished by the maintainer's decision (2026-12-23). The physics is explained in [[pipe-organ-00-overview|Pipe organ 00]]–14.

**Numbering:** organ tasks are **O-nnn**. The next free number is **O-013**. The former T-033 is now O-001 to O-011.

## Handover

- **Done:** first version, O-001 to O-006 (2026-12-23), on branch `claude/confident-hawking-ylervj`. The crate, plugin ID, presets and `--instrument` value are called `pipe-organ`, because other organs exist (the maintainer's decision).
- **Also done:** O-011, tuning by Scala scales and MTS-ESP; O-008, the window and the web remote for every instrument; O-009, Chinese texts (all 2026-12-24).
- **Next:** independent review by two model families, the maintainer's listening ([[o-007-compare-with-real-pipes|O-007]]) and the timing on the Pi 3 ([[o-010-timing-on-the-raspberry-pi-3|O-010]]). Nothing else here can go on without them.
- **Hint:** after a change to `training/src/organ/PipeOrgan.jl`, `o002_pipe_organ.jl report` shows tuning, speech and spectrum and `export VERSION` writes the model file. Commit the Julia code first: the manifest records the commit.
- **Shared code:** the Piano Remote session merges the instrument branches. The phone layout and the shared file list for tunings were done here (2026-12-24). Other changes to shared crates, [[status|Status]] and [[backlog|Backlog]] go to it as requests.

## Tasks

**Reused from the platform:** [[overview|Overview]], [[model-pipeline|Model pipeline]], [[plugin-formats|Plugin formats]].

Done tasks: [[done|Done]]. The rules: [[backlog|Backlog]].

| Task | What | Area | Depends on | Status |
| --- | --- | --- | --- | --- |
| [[o-002-flue-pipes\|O-002]] | Flue pipes that sound by themselves | julia, rust, dsp | O-001 | built, review pending |
| [[o-003-reed-pipes\|O-003]] | Reed pipes with a beating tongue | julia, rust, dsp | O-001 | built, review pending |
| [[o-004-organ-engine\|O-004]] | The organ engine: wind, swell box, room | rust, dsp | O-002, O-003 | built, review pending |
| [[o-005-keyboards-by-midi-channel\|O-005]] | Three keyboards on three MIDI channels | rust, plugin, standalone | O-004 | built, review pending |
| [[o-006-organ-in-plugin-and-standalone\|O-006]] | The organ in the plugin and the standalone app | rust, plugin, standalone, gui | O-004, O-005 | built, review pending |
| [[o-007-compare-with-real-pipes\|O-007]] | Compare the pipes with recordings of real ones | julia, evaluation | O-002, O-003 | in progress |
| [[o-008-organ-in-the-window-and-web-remote\|O-008]] | The organ in the standalone's window and the web remote | rust, standalone, remote | O-006 | built, review pending |
| [[o-009-chinese-texts\|O-009]] | Chinese texts for the organ | gui, docs | O-006 | built, review pending |
| [[o-010-timing-on-the-raspberry-pi-3\|O-010]] | Timing on the Raspberry Pi 3 | rust, ops | O-004 | open |
| [[o-011-microtuning\|O-011]] | Scala and MTS-ESP tuning for the organ | rust | O-006 | built, review pending |
| [[o-012-even-out-the-room\|O-012]] | Even out the room's work | rust, dsp | O-004 | open, waits for O-010 |
