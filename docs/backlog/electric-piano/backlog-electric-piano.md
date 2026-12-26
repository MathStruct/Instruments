---
title: "Electric piano — open tasks"
---
# Electric piano — open tasks

Starts only when the piano is completely finished ([[roadmap|Roadmap]]). Own spec, explanatory series, analysis and fitting, reference model, engine, plugin. The explanatory series is written ahead ([[t-073-electric-piano-series|T-073]], done): [[electric-piano-00-overview|Electric piano 00]]–[[electric-piano-14-computational-cost|14]], with the questions for the spec on page 00. Checked against sources in [[e-001-check-the-series-figures|E-001]] (done): [[electric-piano-15-parameters-and-sources|Electric piano 15]].

**Reused from the platform:** [[overview|Overview]], [[model-pipeline|Model pipeline]], [[plugin-formats|Plugin formats]].

Done tasks: [[done|Done]]. The rules: [[backlog|Backlog]].

The tasks are numbered **E-nnn** (next free: **E-029**) and cover the Rhodes, the Wurlitzer and the Clavinet. In the product they are called **Tine Piano**, **Reed Piano** and **Electric Clavichord** ([[spec-006-electric-pianos|Spec 006]], *Names*); the tasks keep the real names for the real instruments. **T-031** is the whole of them; it is done when the last one is. [[spec-006-electric-pianos|Spec 006]] is accepted; each task still starts only when the maintainer says so. An engine needs [[t-122-engine-structure-before-new-kinds|T-122]] first.

**Playable since E-013:** the *Electric Piano* with Tine Piano and Reed Piano, from published values, without amplifier. E-010 and E-012 add the Clavinet.

## Handover (2026-12-26)

**Start here; the papers and manuals need not be read again.** Everything taken from them is in the vault: every figure with its verdict on [[electric-piano-15-parameters-and-sources|page 15]], every component value on [[electric-piano-20-circuits-and-component-values|page 20]], and on [[electric-piano-21-what-the-sources-contain|page 21]] what each source holds, the tine lengths, the Clavinet's figures and what is still unread.

- **Last done** on branch `claude/electric-piano`: new versions of the two built-in pianos, whose very soft notes in the top octaves were wrong ([[e-009-bar-pickup-reference-model|E-009]]). Before it [[e-016-fit-the-rhodes|E-016]], a Tine Piano fitted to jRhodes3d, as a model file that is not built in yet, and [[e-013-choose-the-instrument|E-013]], the *Electric Piano* in plugin, app and web remote.
- **Next, one of:** [[e-010-clavinet-reference-model|E-010]], a whole keyboard of the Clavinet from page 21 and estimates, then [[e-012-clavinet-engine|E-012]]; or [[e-019-circuit-stages-and-wurlitzer-amplifier|E-019]], the first amplifier and tremolo. [[e-014-parameters-editor-and-presets|E-014]] is better after these, since they decide which controls there are.
- **Tip mass:** the recordings show the same ratio of the second mode, about 7.3, from A2 to E5. That speaks against the tip mass per key read from the manual's lengths (page 21) as an improvement of [[e-009-bar-pickup-reference-model|E-009]].
- **Data on disk** is not in the repository: `julia --project=training training/scripts/download.jl` fetches the free sets (`jrhodes3d`, `sullivan_ep200`, `sullivan_cp80`).
- **Waiting for the maintainer:** listening to the first Tine Piano and Reed Piano (clips: `e009_clips.jl`) and to the fitted one (`e016_clips.jl`), and whether that replaces the first; a DAW check; a run of `cargo run --release -p pickup-map --bin cost` `cargo run --release -p clavinet-string` and `cargo run --release -p instruments-electric-piano --example cost` on the Raspberry Pi 3. The maintainer cannot record instruments, so everything comes from freely available sources (E-005).
- **Review gap:** the work of E-006 to E-011, E-013, E-015 and E-016 was reviewed by at most one other model family (Codex); the project asks for two before `main`. The merged piano branch has reviews of its own open. The plugin gates (bundle, `clap-validator`, `vst3-validator`, GUI smoke test) passed with E-013.
- **Hints:** a pickup width is only ever known relative to the swing; quote both in widths. The Clavinet as one set of modes of the whole string follows the reference best in most cases (E-010); in the spikes it costs 9 to 14 times E-007's released modes. The contact is needed only while the key moves or the string lifts off under a weak finger; how hard a key presses is unknown (E-005).

## Groundwork

| Task | What | Area | Depends on | Status |
| --- | --- | --- | --- | --- |
| [[e-005-values-from-published-sources\|E-005]] | Missing values from published sources, instead of own measurements | data, docs, epiano | E-001, E-003 | open (proposed) |

## Reference models

| Task | What | Area | Depends on | Status |
| --- | --- | --- | --- | --- |
| [[e-009-bar-pickup-reference-model\|E-009]] | Julia reference model of the Rhodes and the Wurlitzer, with models from published values | julia, epiano | E-001, E-008 | in progress: both models play and are written; listening open |
| [[e-010-clavinet-reference-model\|E-010]] | Julia reference model of the Clavinet, with a model from published values | julia, epiano | E-002, E-007, E-008 | in progress: one key, without a model file |

## Engine and product

| Task | What | Area | Depends on | Status |
| --- | --- | --- | --- | --- |
| [[e-011-bar-pickup-engine\|E-011]] | Rust engine stage 1: a playable Tine Piano and Reed Piano through a DI | rust, dsp, epiano | E-006, E-009, T-122 | in progress: built; Raspberry Pi 3 and second review open |
| [[e-012-clavinet-engine\|E-012]] | Rust engine stage 1: a playable Electric Clavichord | rust, dsp, epiano | E-010, E-011, T-122 | open (proposed) |
| [[e-013-choose-the-instrument\|E-013]] | The Electric Piano in the plugin, the standalone app and the web remote | rust, plugin, standalone, gui, epiano | E-011, T-122 | in progress: built; DAW check, listening and second review open |
| [[e-014-parameters-editor-and-presets\|E-014]] | Parameters, editor and presets for the electric pianos | rust, gui, epiano | E-004, E-012, E-013 | open (proposed) |

## Fitting

| Task | What | Area | Depends on | Status |
| --- | --- | --- | --- | --- |
| [[e-015-note-analysis-bars-and-pickups\|E-015]] | Note analysis that tells bar modes from pickup harmonics | julia, epiano | E-003; to finish E-009, E-010 | in progress: Rhodes part built |
| [[e-016-fit-the-rhodes\|E-016]] | Fit the Rhodes | julia, data, epiano | E-009, E-015; jRhodes3d | in progress: fitted, model written; listening and second review open |
| [[e-017-fit-the-wurlitzer\|E-017]] | Fit the Wurlitzer | julia, data, epiano | E-005, E-009, E-015; Sullivan's EP200 | open (proposed) |
| [[e-018-fit-the-clavinet\|E-018]] | Fit the Clavinet | julia, data, epiano | E-010, E-015; data that does not exist yet | on hold |

## Amplifiers and effects

| Task | What | Area | Depends on | Status |
| --- | --- | --- | --- | --- |
| [[e-019-circuit-stages-and-wurlitzer-amplifier\|E-019]] | Shared circuit stages, and the Wurlitzer's preamp, tremolo, amplifier and speakers | julia, rust, dsp, epiano | E-001, E-011 | open (proposed) |
| [[e-020-rhodes-suitcase-chain\|E-020]] | The Rhodes Suitcase: preamp, stereo vibrato, amplifier and cabinet | julia, rust, dsp, epiano | E-019 | open (proposed) |
| [[e-021-external-valve-amplifier\|E-021]] | An external valve amplifier for the Rhodes and the Clavinet: decide, then build | julia, rust, dsp, epiano | E-019 | open (proposed) |
| [[e-022-clavinet-preamp\|E-022]] | The Clavinet's preamp and tone switches | julia, rust, dsp, epiano | E-012, E-019 | open (proposed) |

## Details

| Task | What | Area | Depends on | Status |
| --- | --- | --- | --- | --- |
| [[e-023-releases-and-mechanical-noises\|E-023]] | Releases and mechanical noises | julia, rust, epiano | E-011, E-012, E-015, T-122 (step 2), T-123 (release velocity) | open (proposed) |
| [[e-024-voicing-setup-and-age\|E-024]] | Voicing, setup and age as controls | rust, gui, julia, epiano | E-014, E-016, E-017, E-018 | open (proposed) |
| [[e-025-coupled-hammer\|E-025]] | A coupled hammer for repeated notes | julia, rust, dsp, epiano | E-011, E-016, E-017 | open (proposed) |
| [[e-026-quality-levels-and-cost\|E-026]] | Quality levels and measured cost | rust, epiano | E-012, E-019, E-020 | open (proposed) |

## Validate and ship

| Task | What | Area | Depends on | Status |
| --- | --- | --- | --- | --- |
| [[e-027-evaluation-and-listening\|E-027]] | Evaluation against recordings, and listening tests | julia, docs, epiano | E-016, E-017, E-018, E-019, E-020, E-022, E-023 | open (proposed) |
| [[e-028-ship-the-electric-pianos\|E-028]] | Ship: default models, demos, documentation, release | rust, data, docs, epiano | E-013, E-014, E-024, E-026, E-027 | open (proposed) |
