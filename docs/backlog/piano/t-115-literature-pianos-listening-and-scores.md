---
title: "T-115 — Literature pianos: listening acceptance and the hybrid's T-022/T-066 scores"
---
# T-115 — Literature pianos: listening acceptance and the hybrid's T-022/T-066 scores

**Status:** waiting for the maintainer's listening (items 1 and 3 done 2026-12-19) · **Area:** julia, piano, docs · **Depends on:** [[t-096-piano-from-published-physical-measurements|T-096]] (done), [[t-022-evaluation-protocol|T-022]], [[t-066-performance-error-measure|T-066]]

**Read for that:** [[t096-literature-pianos|Literature pianos — evaluation]], [[t-096-piano-from-published-physical-measurements|T-096]] (Design, Done when), [[t-022-evaluation-protocol|T-022]], [[t-066-performance-error-measure|T-066]].

**What:** the part of T-096 left open when its five models were merged (split off 2026-12-19).

1. **Listening clips in the repository's evaluation, not only in a scratch report:** per design (the four MIT models and `salamander-c5-literature`) single notes A0–C8, a chord and a pedalled phrase, rendered from the committed models; list the dead-spot keys from the evaluation's table to listen to first.
2. **Listening acceptance by the maintainer:** per design accepted, or the findings recorded as new tasks.
3. **The hybrid's objective scores:** `salamander-c5-literature` against Salamander with the [[t-022-evaluation-protocol|T-022]] protocol and the [[t-066-performance-error-measure|T-066]] measure, next to `salamander-c5-physical`, in a machine that has the reference recordings.

**Done when:** `docs/evaluation/t096-literature-pianos.md` names the clips and their render command, records the maintainer's verdict per design, and has the hybrid's T-022/T-066 table.

## Progress

- **Clips (item 1):** `t096_literature_piano.jl listen` renders them from the committed models into `data/t115/` (command, files and dead-spot list on [[t096-literature-pianos|the evaluation page]]). Helpers with tests: `LiteraturePiano.dead_spots`, `listening_notes`, `listening_chord`, `listening_phrase`; `VelocityFit.write_smf` (round trip through `read_smf`).
- The T-096 test *Export matches generator* compared the manifest's Float64 `bridge.direct_gain` exactly; it differs in the last bits between CPUs (failed on the desktop), now compared with `rtol = 1e-12`, the tensors still bit-identical.
- **Scores (item 3):** run on the desktop after `download.jl salamander` and `download.jl maestro` (MAESTRO MIDIs via T-048's `pieces48()`); committed as `training/results/{salamander,maestro}/t022_literature_t115*`, table and reading on the evaluation page. The hybrid is worse than `salamander-c5-physical` on every summary metric, most in the bass (A0–B1 partials 195 cents off, centroid falling with velocity).
- **Left:** item 2, the maintainer's verdict per design in the evaluation page's *Listening acceptance* table; findings become new tasks. Then the task is done.
