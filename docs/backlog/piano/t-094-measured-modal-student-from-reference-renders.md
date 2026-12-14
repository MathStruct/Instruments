---
title: "T-094 — First student: refit measured-modal on physical Reference-tier renders and Salamander"
---
# T-094 — First student: refit measured-modal on physical Reference-tier renders and Salamander

**Status:** open · **Scope:** julia, piano · **Depends on:** [[t-093-physical-reference-tier-and-live-budget|T-093]], [[t-087-physical-model-as-teacher|T-087]] (D2, D4 accepted)

**Read for that:** [[t-087-physical-model-as-teacher|T-087]], [[t-093-physical-reference-tier-and-live-budget|T-093]], [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[adr-0007-data-licences-and-provenance|ADR-0007]], [[t-022-evaluation-protocol|T-022]], [[t-066-performance-error-measure|T-066]], [[t-061-fit-and-validate|T-061]], [[piano-notes|Piano notes]].

## What

Implement T-087 D2 and D4: use the Rust engine's offline `Reference` tier (T-093) of the physical piano (`salamander-c5-physical`) as a teacher to fill the unrecorded keys, velocities, and contexts that Salamander recordings do not cover, and refit `measured-modal` on the combined set.

1. **Julia teaching driver (`training/scripts/t094_teach_modal.jl`):**
   - Renders a dense training grid (all 88 keys × velocity layers, strictly holding out T-022's frozen held-out keys `{30, 51, 60, 69, 78}` and velocity layers `{v3, v6, v10, v14}` during fitting — zero test leakage) through `instruments-demos eval-notes --quality reference` on the `salamander-c5-physical` teacher.
   - Fits a `measured-modal` student using Salamander recordings wherever they exist and teacher renders only where recordings are missing (T-087 D4), choosing blend/selection strictly by held-out validation scores (never by teacher error alone).
   - Records teacher model provenance, commit, and inherited licence in the student's `manifest.toml` (ADR-0007, ADR-0010).
2. **Honest evaluation against today's `measured-modal`:**
   - Score the refitted student and today's `salamander-c5` on the frozen T-022 protocol (116 held-out Salamander notes, 5 held-out keys, 10 frozen MAESTRO performances, T-066 contexts) and build a blinded listening pack in `data/t022/` for the maintainer.
   - Measure Pi 3 and desktop CPU (`pi_passage`) to confirm the student preserves `measured-modal`'s low live cost.

## Done when

Tests first.

- Julia spec tests verify split isolation (held-out keys/layers excluded from recording + teacher fitting sets), manifest provenance/licence recording, and deterministic grid generation.
- Held-out T-022 scorecard comparing today's `measured-modal` vs the teacher-assisted student committed in `docs/evaluation/` (CC BY 4.0 and CC BY-NC-SA 4.0 tables separated), plus blinded listening pack for the maintainer to decide whether to ship.
- All gates green (`julia --project=training -e 'using Pkg; Pkg.test()'` and Rust gates if any model/golden changes).
