---
title: "T-087 — Plan: the physical model as a teacher — a reference tier for offline use, and cheaper model kinds fitted on its renders"
---
# T-087 — Plan: the physical model as a teacher — a reference tier for offline use, and cheaper model kinds fitted on its renders

**Status:** done (2026-12-14; D1–D4 accepted; split into [[t-093-physical-reference-tier-and-live-budget|T-093]] and [[t-094-measured-modal-student-from-reference-renders|T-094]]) · **Area:** julia, rust, piano · **Depends on:** [[t-070-model-variants-and-selector|T-070]]; [[adr-0010-interchangeable-model-kinds|ADR-0010]] (accepted)

**Read for that:** [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[t-070-model-variants-and-selector|T-070]], [[t-029-quality-levels-and-cost-settings|T-029]] (Ultra, offline render), [[t-067-rust-physical-engine|T-067]], [[t-061-fit-and-validate|T-061]], [[t-022-evaluation-protocol|T-022]], [[t-066-performance-error-measure|T-066]], [[piano-14-computational-cost|Piano 14]].

**Why:** the maintainer's direction (2026-12-12): the physical model must be a good live instrument and run in real time; a fully realistic physical setting that is too slow to play live is welcome if it is used for fitting. Its renders can then teach cheaper model kinds (measured-modal, a spectral model, an SSM, T-079's idea for the room) on every key, velocity and pedal state, which recordings never cover.

## What

1. **Reference tier:** a quality level above *Ultra* with no real-time requirement — everything the live engine leaves out or simplifies (more modes, finer soundboard, oversampled hammer contact, all strings coupled, longer tails). Offline renders and bounces only; never offered for live play.
2. **Live tier stays the default:** the physical model's live budgets from T-029 and T-055 are a requirement, checked on every change (D3).
3. **Teaching:** a Julia driver renders a dense grid (88+ keys × many velocities × pedal states, chords, restrikes) with the reference tier and fits a cheaper kind on those renders together with the recordings; the provenance and licence go in the manifest (ADR-0007: renders of a model inherit its data's licence).
4. **Honest scoring:** the student is always scored against held-out recordings (T-022, T-066), never only against the teacher's renders.

## Decisions (accepted, 2026-12-14)

| | Question | Options | Decision |
| --- | --- | --- | --- |
| **D1** | Where the reference tier runs | (a) **the Rust engine with a `Reference` quality level (offline only)**; (b) Julia's physical model | **(a)**: one implementation, bounces in a DAW can use it; Julia keeps its fitting model |
| **D2** | First student | (a) **`measured-modal` refitted on teacher renders plus Salamander, compared with today's**; (b) a new spectral or SSM kind | **(a)**: the comparison is direct, the fitting code exists |
| **D3** | Live budget as a gate | (a) **the T-024 dense-passage CPU measure at the default quality becomes a checked limit in the cost tests (desktop), with the Pi measured in T-055** | **(a)** |
| **D4** | Weight of recordings vs renders | (a) **recordings where they exist, renders only where they are missing, chosen by held-out scores**; (b) renders only | **(a)** |

## Outcome (done, 2026-12-14)

D1–D4 accepted by the maintainer. Follow-up tasks written:

- [[t-093-physical-reference-tier-and-live-budget|T-093]] — offline-only `Reference` quality level in the Rust engine (D1) and checked desktop live CPU budget gate (D3).
- [[t-094-measured-modal-student-from-reference-renders|T-094]] — Julia teaching driver rendering a dense grid with `Reference` and refitting `measured-modal` on teacher renders + Salamander, scored against held-out recordings (D2, D4).
