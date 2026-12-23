---
title: "T-132 — A green gate on every machine: exact floats in Julia, a 50 ms deadline in Rust"
---
# T-132 — A green gate on every machine: exact floats in Julia, a 50 ms deadline in Rust

**Status:** done (2026-12-23) · **Scope:** julia, rust, ci (bug) · **Depends on:** —

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Bugs* 6), [[testing-and-evaluation|Testing and evaluation]].

**What:** CI on `main` is red at `06c6330` without a fault in the product.

1. **Julia gates** (also the weekly *Nix* job, and the audit's machine): `training/test/literaturepiano_spec.jl` (*Export matches generator*) compares the rebuilt manifest with the committed one exactly, except for `bridge.direct_gain`, which already has a tolerance because its last bits differ between CPUs. `attack.below_first_db_per_velocity` of `parlour-grand-piano-1` differs in the same way: 0.26605775962203326 against 0.2660577596220332. One of 175,735 checks fails.
2. **Rust gates:** `worker_applies_note_edits_and_coalesces_a_drag` (`crates/piano/src/dsp/engine/tests.rs`) gives the coefficient worker 50 ms of wall-clock time and then asserts the result. On the loaded runner it was not ready. The audit's run passed all 1163 tests.

Compare every Float64 of the manifest with a relative tolerance of 1e-12 and everything else exactly, instead of naming fields. Wait for the worker with a generous limit (10 s) and assert the number of builds, not the time. Look through the other test files that sleep (16 of them) for the same pattern; [[status|Status]] already warns of `crates/plugin/tests/note_edits.rs`.

**Done when:** both suites pass in CI on three pushes in a row and with all cores kept busy by another process; a changed manifest value (relative 1e-9) still fails the test.

## Result (2026-12-22)

- **Julia:** `manifest_differences` compares every floating-point value of the manifest with a relative tolerance of 1e-12 and everything else exactly, and names the paths that differ. Its own tests include a relative change of 1e-9, which is found.
- **Rust:** `SettingsRequests::refresh_sync` makes the coefficient worker look again and waits until its build is handed over (the wait `set_offline_sync` already had). The plugin tests use it (`testing::settle_last_instance`) instead of sleeping 30 to 300 ms. Polling tests wait up to 10 s, those of the model switch 30 s.
- **Found under load:** `worker_applies_the_last_request_and_coalesces_a_burst` failed the same way with every core busy (best latency over 50 ms, always 1 or 2 builds). It still asserts the last settings, the number of builds and that every set is freed. The latency bound of 20/50 ms is now a printed warning, so **no gate checks the worker's latency any more**; that belongs in [[t-125-sound-and-speed-regression-check|T-125]].
- **Found later the same day:** `measured_every_quality_level_matches_one_thread` failed about once in twelve runs. The adaptive quality culls by measured wall-clock load, so the one-thread and four-thread engines could cull differently. It and its physical counterpart now report a fixed load to both engines (`observe_block_load`), once idle and once overloaded, with the same tolerance; 40 runs of the measured test and 20 of the physical one passed.
- **Found by CI on pull request 31:** `local_client_is_paired_and_changes_the_engine_without_http` checked the wake callback as soon as the message had arrived, but the server calls it just after. The test now waits for it, up to 5 s; with a forced gap of 100 ms the old test fails and the new one passes. The product is unchanged.
- **Same cause, second test (2026-12-22):** `measured_sympathetic_on_and_off_match_one_thread` failed in a full run (error 4.4e-4, bound 1e-5) and in 2 of 12 repeats: it also renders at Medium, where the adaptive quality culls by wall-clock load. The fixed load of the first fix covered only `compare_threads_at_levels`; now `engine_at` in `parallel_spec.rs` reports it for every engine it builds. Bounds unchanged. 30/30 in the file, 25 repeats of each of the four tests below Ultra without a failure. This change came after the review below and was not independently reviewed (test code only).
- **Checked on the cloud machine:** Julia 175,737 of 175,737; Rust 1168 of 1168. The timing-dependent tests (56) ran three times with four busy loops on four cores; only the burst test above failed, once. After its change the two worker tests passed 19 of 19 runs with eight busy loops.

## Review triage (2026-12-22)

Dual-family review of Claude Opus 5.6's implementation by **Gemini Neon** and **Codex (`gpt-6.3-astra`)**; fixes implemented by Gemini Neon and independently rechecked by **Codex (`gpt-6.3-astra`/`gpt-6.2-sol`)** and **Claude (`opus`/`sonnet`)**:

- **M1 (Both, fixed):** `Worker::start` (`crates/piano/src/dsp/exchange.rs`) now tags `unsent` with its generation and publishes worker progress only once the build actually enters `incoming` (and derives `latest` and `offline` from one `is_offline()` snapshot, tracking `applied_offline`). Verified with a failing-first full-ring regression test (`refresh_sync_waits_until_full_incoming_ring_delivers_the_latest_build`).
- **N1 (Codex, fixed):** Replaced `<`/`>=` generation checks in `publish_sync` with wrap-aware modular comparison `generation_reached`, tested across `usize::MAX -> 0`.
- **L4 (Both, fixed):** Tightened Julia `manifest_differences` to apply approximate equality only when both values are `AbstractFloat`, rejecting `Int`/`Float64` and `Bool`/`Int` mismatches and using `isequal` in the fallback (`missing`-safe).
- **M3 (Codex, accepted/deferred):** Removal of the wall-clock worker latency assertion is accepted for deterministic CI; deterministic worker performance coverage belongs in [[t-125-sound-and-speed-regression-check|T-125]].

**Closed:** CI was green on three pushes to `main` in a row after the review fixes (`6176fa5`, `c669cb5`, `dc62db9`). The second of them brought the fix for the random failure found after the review ([pull request 32](https://github.com/MathStruct/Instruments/pull/32)).
