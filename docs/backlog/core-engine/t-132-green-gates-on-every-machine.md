---
title: "T-132 — A green gate on every machine: exact floats in Julia, a 50 ms deadline in Rust"
---
# T-132 — A green gate on every machine: exact floats in Julia, a 50 ms deadline in Rust

**Status:** open (proposed) · **Scope:** julia, rust, ci (bug) · **Depends on:** —

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Bugs* 6), [[testing-and-evaluation|Testing and evaluation]].

**What:** CI on `main` is red at `06c6330` without a fault in the product.

1. **Julia gates** (also the weekly *Nix* job, and the audit's machine): `training/test/literaturepiano_spec.jl` (*Export matches generator*) compares the rebuilt manifest with the committed one exactly, except for `bridge.direct_gain`, which already has a tolerance because its last bits differ between CPUs. `attack.below_first_db_per_velocity` of `parlour-grand-piano-1` differs in the same way: 0.26605775962203326 against 0.2660577596220332. One of 175,735 checks fails.
2. **Rust gates:** `worker_applies_note_edits_and_coalesces_a_drag` (`crates/piano/src/dsp/engine/tests.rs`) gives the coefficient worker 50 ms of wall-clock time and then asserts the result. On the loaded runner it was not ready. The audit's run passed all 1163 tests.

Compare every Float64 of the manifest with a relative tolerance of 1e-12 and everything else exactly, instead of naming fields. Wait for the worker with a generous limit (10 s) and assert the number of builds, not the time. Look through the other test files that sleep (16 of them) for the same pattern; [[status|Status]] already warns of `crates/plugin/tests/note_edits.rs`.

**Done when:** both suites pass in CI on three pushes in a row and with all cores kept busy by another process; a changed manifest value (relative 1e-9) still fails the test.
