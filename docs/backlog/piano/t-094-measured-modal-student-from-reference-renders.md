---
title: "T-094 — First student: refit measured-modal on physical Reference-tier renders and Salamander"
---
# T-094 — First student: refit measured-modal on physical Reference-tier renders and Salamander

**Status:** done (2026-12-14; listening check pending in `data/t022/t094-2026-12-14/`) · **Scope:** julia, piano · **Depends on:** [[t-093-physical-reference-tier-and-live-budget|T-093]], [[t-087-physical-model-as-teacher|T-087]] (D2, D4 accepted)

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

## Outcome

Implemented T-087 D2 & D4 in `InstrumentsTraining.Piano.ModalTeacher` (`training/src/piano/ModalTeacher.jl`, spec tests `training/test/modalteacher_spec.jl`) and CLI driver `training/scripts/t094_teach_modal.jl` (`render | fit | select | export | check`):

- **Teacher rendering & extraction:** Rendered 83 keys × 12 training velocity layers (`996` notes, strictly excluding T-022 held-out keys `{30, 51, 60, 69, 78}` and layers `{3, 6, 10, 14}`) through `instruments-demos eval-notes --quality reference` on `models/piano/salamander-c5-physical/2026-12-10`, with verified `render_meta.toml` provenance carried into `extracted/manifest.toml` and cross-checked on `export` and `check --teacher`.
- **Leak-free nested CV selection (`training/results/salamander/t094_cv.csv`, `t094_selection.toml`):** Rebuilt modal basis, attack envelopes, fast/damper knots, and teacher extractions per fold and selected strictly by Salamander recording distance (`0.5 * (raw + aligned)` MRSTFT, `tie_tol = 0.02 dB`, never by teacher error). Velocity CV improved monotonically with `delta` (`5.143 → 4.969 dB`, −0.174 dB at $\lambda_\text{vel} = 1.00$); Key CV selected **`mode = "delta"`, $\lambda_\text{vel} = 1.00$, $\lambda_\text{key} = 0.25$** (`6.601 → 6.554 dB`, −0.047 dB).
- **Exported student (`models/piano/salamander-c5-student/2026-12-14/`):** Format v8 `measured-modal`, 12 velocity layers, `CC-BY-4.0`, 24 training-only attack/release keys, teacher SHA-256 and commit in `[[sources]]`, `141 / 144` recorded training cells preserved verbatim (3 legacy-excluded cells `A0 v4`, `C7 v8`, `A7 v8` filled via teacher velocity delta). Verified against golden vectors in both Julia and Rust (`student_model_matches_the_golden_vectors_at_every_block_size` in `crates/piano/tests/piano.rs` at block sizes `1, 64, 513` under `assert_no_alloc`).
- **Evaluation, CPU & listening pack:** Full separated CC BY 4.0 (Salamander) and CC BY-NC-SA 4.0 (10-piece MAESTRO) tables plus desktop `pi_passage` CPU comparison (`0.046` vs `0.045` RTF at 1T, `0.030` at 4T; Pi 3 hardware not SSH-configured here) are recorded in [[t094-student|T-094 student]]. Blinded listening pack (`shipped`, `baseline24`, `student`, `teacher_only`; 16 ABX + 12 MUSHRA) built in `data/t022/t094-2026-12-14/`. Shipped plugin default stays on `models/piano/salamander-c5/2026-12-09/` pending maintainer listening.
- **Gates:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo nextest run` (`902/902 passed`, 7 skipped), `cargo test -p instruments-piano` (`440/440 passed`, 5 ignored), and `julia --project=training -e 'using Pkg; Pkg.test()'` (`30,217/30,217 assertions`, including `7,060/7,060` in `modalteacher_spec.jl`).

## Review triage

Independent high-reasoning review by Codex (`gpt-6.2-sol`) against the full diff: **9 findings reported, 9 confirmed, 0 false**.

| ID | Finding | Verdict & action |
| --- | --- | --- |
| H1 | `t062_fast.toml` / `t039_damper.toml` knots included held-out keys (`30, 51, 60, 69, 78`) and `108` | **Confirmed & fixed:** Filtered held-out keys and `108` in `t094_fast_law`, `t094_damper_law`, and `t094_damper_curves`; documented inherited fixed legacy curves (`curves.toml`, `t038_curves.toml`, teacher) in [[t094-student\|T-094 student]]. |
| H2 | Key CV extracted `E_teach` once on full 24-key basis instead of per-fold basis `Tf` | **Confirmed & fixed:** Re-extracted `E_teach_f` per Key CV fold against `Tf` (unlocked $\lambda_\text{key} = 0.25$ improving Key CV `6.601 → 6.554 dB`). |
| H3 | Velocity CV reused full 6-layer `T_base`/attack/extraction, and Key CV used outer $\lambda_\text{vel}$ | **Confirmed & fixed:** Rebuilt `Tv`, attack, and 12-layer `Et_v` per Velocity CV fold, and selected inner $\lambda_\text{vel}$ inside each Key CV fold. |
| M1 | Teacher provenance metadata trusted CLI flags without verifying cached WAV renders | **Confirmed & fixed:** `render` writes `render_meta.toml`, `fit` checks it and records provenance in `extracted/manifest.toml`, `export` refuses mismatches, and `check --teacher` cross-verifies against the teacher manifest. |
| M2 | Three training cells (`A0 v4`, `C7 v8`, `A7 v8`) missing from legacy fits filled via teacher | **Confirmed & documented:** Explicitly disclosed (`141/144` recorded cells preserved verbatim) in [[t094-student\|T-094 student]]. |
| M3 | Held-out keys' `pedal_breath_excite_db` still carried legacy fitted rows | **Confirmed & fixed:** Interpolated held-out keys' breath excitations from nearest training keys in `t094_noises_table`; documented shared T-057 pedal-thump tables. |
| L1 | `extract_teacher_excitation` did not check Nyquist (`f_n >= fs/2`), could misplace negative-bin / aliased peaks, and could clamp outside valid band | **Confirmed & fixed:** Reproduced with failing tests first in `modalteacher_spec.jl`; added `0 < f_n < fs/2` check and post-expansion midpoint clamping in `ModalTeacher.jl`. |
| L2 | `combine_excitations` could evaluate `0.0 * NaN` at zero blend weights and built `rec_ks` before checking active-partial mask | **Confirmed & fixed:** Reproduced with failing tests first in `modalteacher_spec.jl`; short-circuited zero weights without reading `E_teach` and filtered `rec_ks` by active mask. |
| L3 | No Rust test verifying golden parity and `[[sources]]` provenance on exported `salamander-c5-student` | **Confirmed & fixed:** Added `student_model_matches_the_golden_vectors_at_every_block_size` in `crates/piano/tests/piano.rs` (block sizes `1, 64, 513`, `assert_no_alloc`). |
