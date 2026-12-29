---
title: "T-122 — Engine structure before the next model kind or instrument"
---
# T-122 — Engine structure before the next model kind or instrument

**Status:** in progress (since 2026-12-24) · **Scope:** rust, architecture · **Depends on:** —

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Refactoring*), [[adr-0010-interchangeable-model-kinds|ADR-0010]], [[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]], [[overview|Overview]].

**What:** The outer structure is ready for more instruments: `Instrument`, `Engine`, the model manager, parameters, editor shell. The inside of the piano is not. Do these as separate commits that leave the output bit-identical, in this order:

1. **One core per kind.** `PianoEngine` (2086 lines) holds the measured engine's fields and an `Option<Box<PhysicalEngine>>`, and 28 methods branch on it. Introduce a `PianoCore` trait (events, block render, activity, coefficient swap, telemetry) with the measured and the physical core as implementations. Pedals, noises, fades, rate conversion and adaptive quality stay in the shell, once.
2. **Move what is not a piano** out of `crates/piano`: the coefficient exchange and worker, adaptive quality, the third-octave noise filterbank (`attack.rs`, 2877 lines), the scalar bridge. Organs and electric pianos need the first three.
3. **Room out of the engine**, to the slot after the instrument (with [[t-121-reverb-crate|T-121]]); `ROOM`, `ROOM_ENGINE` and `set_room_tail` leave the `Instrument` trait.
4. **Model files.** Split `model_file.rs` (2230 lines) into the generic part (manifest, tensors, hashes, golden vectors → `crates/model-format`) and one reader per kind.
5. **Workspace.** Take `spikes/*` out of the default members, so that every gate no longer builds them.

Not worth doing now: a node-graph framework, splitting the plugin per instrument (ADR-0009 rejects it), or generic code for instruments that have no spec yet.

**Done when:** Every committed model's golden vectors and the demo renders are bit-identical before and after each step; `toolbox-bench` within its run-to-run spread; adding a kind touches one core, one reader and one table entry (shown with a small test kind); all gates green.

## Done so far

- **Step 2, the coefficient worker and exchange** (2026-12-24, reviewed 2026-12-29): `instruments_instrument::exchange` has `Signal` (what changed and how far the workers are), `AudioExchange` (the audio thread's side) and `Worker`, which asks a `Builder` for the next set. The piano keeps its requests, tuning targets and note edits in `dsp/exchange.rs` and implements `Builder`. Behaviour, polling and hand-over are as before; the tests of the generic part moved with it. A new instrument implements `Builder` and holds a `Signal`.
- **Step 2, small parts** (2026-12-24, reviewed 2026-12-29): the load controller (`instruments_dsp::adaptive`), and the noise generator and band filter (`instruments_dsp::noise_band`). The bank of attack, release and pedal voices stays in the piano: it is built around 88 keys and the piano's tables.
- **Review 1 of 2 of these parts** (2026-12-24, another model family, static): no change found in the sound or the normal hand-over. Fixed after it, each with a test: a worker that panicked counted as having delivered, now the barrier returns `false` at once and `stop` says so; a poisoned lock could end the process; an engine still being prepared was not waited for when a bounce begins, now it registers before it reads its settings; `Builder` returns the set itself, so that it cannot keep a share of it; an idle worker stops at once, not at its next poll.
- **The same family's second look** confirmed these fixes and found two more gaps, both closed with a test. The result of the barrier was dropped: now a bounce whose worker has died is refused to the host and the mode stays real time (`Instrument::worker_failed`), and a bounce waits up to 2 s instead of 250 ms for its coefficients (after that its first blocks still use the live set; reporting that as an error would tell the host the wrong mode). And a delivered set could wait while the ring of retired sets was full: that ring now holds the most that can be retired between two rounds of the worker, so it is never full.
- **Step 1, one core per kind** (2026-12-24, reviewed 2026-12-29): `dsp/core.rs` has the trait `PianoCore` and `Core`, which holds the measured or the physical kind; the measured engine is in `dsp/measured.rs`. `engine.rs` went from 2193 to about 1230 lines and no longer branches on the kind. Bit-identical in four renders (Salamander C5 measured, physical and with convolution, one literature upright). The tests changed only in how they reach the core.
- **Step 4, model files** (2026-12-24, reviewed 2026-12-29): `crates/model-format` now has what every instrument's manifest shares: the size-limited manifest reader, `Source`, `Fit`, `GoldenSpec`, the licence and source check (ADR-0007), the comparison of the tensor list, and `GoldenVectors` (events and output for any key range). The piano's reader keeps what both kinds share; `model_file/measured.rs` and `model_file/physical.rs` hold one kind each: fields, tensors and checks. All 133 refusals have the same text and order as before. The pipe organ uses the shared source check and now also refuses a file whose tensors differ from its manifest's list. A new instrument (E-008) writes its own manifest struct and calls these. The pipe organ's `[fit]` and `[golden]` tables have other fields and are still not read.
- Left of step 2: the scalar bridge. Steps 3 and 5 are open.
