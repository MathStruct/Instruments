---
title: "T-024 — Multithreading across keys"
---
# T-024 — Multithreading across keys

**Status:** done (2026-12-11) · **Area:** rust, piano · **Depends on:** T-011, T-008 (and builds on T-016, T-056, T-067, T-029)

**Read for that:** [[piano-13-real-time-implementation|Piano 13]] (*Threads*), [[piano-14-computational-cost|Piano 14]], [[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]] (§4), [[t-055-profiling-on-the-raspberry-pi-3|T-055]], [[backlog-piano|Piano backlog]], [[piano-notes|Piano notes]].

**Why:** [[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]] §4 and [[t-055-profiling-on-the-raspberry-pi-3|T-055]] showed that while a desktop core runs `measured-modal` at Ultra with room to spare (6–8 % of one core), the **Raspberry Pi 3** cannot run Ultra (or even a 40-key attack block on the committed model: warm block 0 = 177–199 % of the 1.333 ms budget) on a single core. On four threads Ultra's bare-bank peak drops from 1.43 to 0.40 cores. In addition, the coupled `physical` core takes ~25 % of one desktop core at Ultra and benefits from multi-core execution in standalone / CLI / Pi use.

## What

1. **Framework-free parallel execution module (`crates/dsp/src/piano/parallel.rs`, zero CLAP dependency — ADR-0002, `#![deny(unsafe_code)]`):**
   - `MAX_THREADS: usize = 8` and `DEFAULT_MIN_WORK_PER_TASK: usize = 384`.
   - `ExternalPoolHandle`: safe, zero-allocation, lock-free-dispatch bridge for external host thread pools (such as CLAP's `thread-pool` extension). Exposes `ExternalPoolHandle::new(max_tasks: usize) -> Arc<Self>`, `exec(&self, task_index: usize)`, and `max_tasks(&self) -> usize`.
   - `RealTimePool`: dedicated real-time worker pool for standalone / CLI / Raspberry Pi use (when there is no CLAP host). `RealTimePool::new(threads: usize) -> std::io::Result<Self>` spawns `threads - 1` named worker threads (`piano-worker-1` …); the calling audio thread runs task `0` (`threads <= 1` spawns 0 threads). Uses hybrid spin-then-park (~2 ms spin window so active audio blocks wake in < 1 µs with zero futex syscalls, then parks to 0 % CPU when idle so the Pi does not heat up or throttle) and joins cleanly on `Drop`. Every worker thread guards execution with `DenormalGuard::new()` (FTZ/DAZ).
   - `PianoEngine` API:
     - `set_threads(&mut self, threads: usize) -> std::io::Result<()>` (default `1`, single-threaded; off the audio thread) and `threads(&self) -> usize`.
     - `set_parallel_min_work(&mut self, min_work: usize)` (for tuning/testing).
     - `render_segment_with_external(&mut self, left: &mut [f32], right: &mut [f32], handle: &ExternalPoolHandle, dispatch: impl FnMut(usize) -> bool)`: renders through an external task executor (falling back cleanly to inline execution if `dispatch` returns `false` or leaves any task unfinished).
2. **`measured-modal` per-chunk key & bridge partitioning (`crates/dsp/src/piano/engine.rs`, `resonator.rs`):**
   - Split per-key `rest` resonator state (`KeyRestState`: `zr, zi, ur, ui, br, bi`) and the compact sympathetic prefix state (`SympState`, `0..symp_total`) into an `Arc<MeasuredState>` accessed via strictly uncontended `try_lock()` (never blocking `lock()`, zero `unsafe`). Hold the active `CoeffSet` in `Arc<CoeffSet>` so active `TaskSlot`s borrow it via `Arc::clone` and release it while `PianoEngine` still holds refcount ≥ 1 (zero audio-thread allocation or deallocation; retired sets still drop on the background worker via `rtrb`).
   - In `render_mode_group`, form independent work units for each active key's `rest` span (attack weighted 2×, sustain 1×), uncoupled `prefix` spans when `!bridge_on`, and — when `bridge_on` — the sympathetic `Bridge` over `0..symp_total` as one unit (weighted 2×).
   - Partition units across `task_count = (total_work / min_work_per_task).clamp(1, max_tasks).min(num_units)` using zero-alloc stack greedy Largest-Processing-Time-first (LPT) bin packing. When `task_count <= 1`, execute the direct single-threaded path (bit-identical to pre-T-024).
   - Each task accumulates into its own preallocated `[f32; MAX_BLOCK]` stereo scratch buffers (cache-line padded against false sharing); after all tasks finish, the audio thread sums `0..task_count` in fixed task order for **100 % deterministic output** across thread schedules.
   - All tasks are mutually independent (zero inter-task barriers), so any CLAP host (sequential, 2 threads, 4 threads, or partial/denied `request_exec`) is guaranteed deadlock-free.
3. **`physical` core parallelization on `RealTimePool` (`crates/dsp/src/piano/physical/engine.rs`):**
   - Under CLAP `HostThreadPool`, `PhysicalEngine` runs on the calling thread (inter-task barriers are forbidden in CLAP `thread-pool` and delaying the bridge would break unconditional passivity).
   - Under `RealTimePool` (dedicated guaranteed-live threads), when `threads >= 2` and active string modes ≥ `min_work_physical` (default `max(min_work * 4, 2048)`, or `min_work * 4` when tuned; scaled up for segments under 64 samples), `PhysicalEngine` runs a **fused 1-barrier-per-sample** loop across LPT-balanced key partitions:
     - Per-key string arrays (`u, p, delta, g, gdisp, c_g, a_blend, b_blend, c_gamma_blend`) live in per-key slots accessed via uncontended `try_lock()` (zero `unsafe`).
     - Before sample 0: all `W` threads compute `free_force_simd` for sample 0 in parallel.
     - Per sample `t in 0..n`: the audio thread sums the `W` partial `ffree` values in fixed order `0..W`, computes `vfree`, runs the hammer Gauss-Seidel sweeps over keys in contact, computes `big_f` and `vbridge`, updates hammer kinematics and `live` flags, then releases all `W` threads to execute `advance_strings(t)` fused with `free_force_simd(t + 1)` (when `t + 1 < n`) while `(u, p)` stay hot in L1/L2 cache. After the barrier, the audio thread steps `phantom` (on freshly advanced `u`, untouched by `free_force(t + 1)`) and `coupled_board`. After sample `n - 1`, `ff_board_block_simd` runs once per chunk.
     - Adaptive spin-then-yield barrier (spins briefly for < 1 µs latency on dedicated cores, then yields under OS oversubscription so 2-core CI never livelocks).
     - Exact unconditional passivity preserved (zero artificial bridge delay).
4. **CLAP `thread-pool` extension (`Cargo.toml`, `crates/piano/src/{lib,audio}.rs`):**
   - Enable `"thread-pool"` in `clack-extensions` workspace features.
   - Register `PluginThreadPool` in `PianoPlugin::declare_extensions` and implement `PluginThreadPoolImpl for PianoShared` (`exec(&self, task_index: u32)`).
   - In `PianoAudioProcessor::activate`, query `host.get_extension::<HostThreadPool>()` and size `ExternalPoolHandle` to `available_parallelism().clamp(1, MAX_THREADS)` (overridable in tests via thread-local `testing::set_thread_pool_max_tasks`).
   - In `PianoAudioProcessor::process`, render stereo and mono blocks through `render_segment_with_external` whenever the host provides `HostThreadPool`; fall back silently to single-threaded if absent or denied.
   - Defensive handling of buggy hosts: ignore out-of-range, inactive, or duplicate `exec(task_index)` calls; after `request_exec` returns, finish any un-executed task inline so every task runs **exact once**.
   - No new CLAP parameters, state sections, presets, or GUI changes.
5. **Benchmark update (`crates/dsp/examples/pi_passage.rs`):**
   - Add optional CLI flags (`--threads N`, `--physical`, `--sweep`) to compare 1, 2, and 4 threads on the dense 40-key pedalled passage (mean RTF and slowest attack block 0) and 10-note chord attack, while keeping default invocation backward-compatible.

## Decisions

| | Question | Decision | Rationale |
| --- | --- | --- | --- |
| **D1** | Safe Rust (`#![deny(unsafe_code)]`) without audio-thread locks | **Per-key state in `Arc` slots + strictly uncontended `try_lock()` + `Arc<CoeffSet>` retained at refcount ≥ 1** | Zero `unsafe`, zero new dependencies, zero blocking syscalls (uncontended `try_lock` is one atomic op), zero audio-thread heap alloc/free. |
| **D2** | Key partitioning strategy | **Dynamic per-chunk LPT over active keys (plus bridge unit) with fixed-order reduction** | Balances arbitrary chords (including bass-heavy clusters) cleanly; 100 % deterministic output regardless of OS scheduling; single-threaded path untouched below threshold. |
| **D3** | Plugin vs standalone concurrency | **CLAP `thread-pool` extension in `crates/piano` (no plugin audio workers); `RealTimePool` in `crates/dsp` for standalone/CLI** | Follows CLAP threading rules (never fight the DAW's worker pool) while giving T-026 standalone and Raspberry Pi 3 dedicated hybrid spin-then-park RT threads. |
| **D4** | `PhysicalEngine` parallelization | **Fused 1-barrier-per-sample on `RealTimePool` only; single-threaded under CLAP `thread-pool`** | CLAP forbids inter-task barriers (hosts may run tasks sequentially); delaying the bridge would violate unconditional passivity. Fusing `advance(t)` + `free_force(t+1)` halves barriers and memory traffic on `RealTimePool` while preserving exact passivity. |
| **D5** | Worker idle policy & CI safety | **Hybrid spin-then-park (~2 ms spin window) + spin-then-yield intra-block barrier** | < 1 µs wake-up during playback, 0 % idle CPU (no Pi thermal throttling), and zero livelock on oversubscribed CI runners. |
| **D6** | Host misbehaviour & FTZ/DAZ | **Atomic claim + `done` fallback inline execution; `DenormalGuard` inside every `exec` and worker task** | Every task runs exact once even if a host denies, duplicates, or skips `exec`; denormals are flushed on every host worker thread. |
| **D7** | Parameters / GUI | **None** | In CLAP the host controls threading; standalone configures `PianoEngine::set_threads(n)`. |

## Done when

Tests first.

- **Spec-driven DSP tests** (`crates/dsp/tests/parallel_spec.rs` + `crates/dsp/tests/parallel_no_alloc.rs`):
  - **Equivalence (`measured-modal`)**: 1 vs 2 vs 4 vs 8 threads (both `RealTimePool` and `ExternalPoolHandle` with parallel & sequential & reverse-order & partial-skip & denied executors) match single-threaded output within `1e-5` across: 40-key dense pedalled passage (including hammer-contact attack blocks!), 10-note chord, half-pedalling, sostenuto, una corda, sympathetic resonance (both full-rate and ¼-rate), mechanical noises, arbitrary block sizes (1, 7, 13, 64, 513), and Quality levels (`Ultra`, `High`, `Medium`, `Low`).
  - **Determinism**: repeated runs with 4 threads produce bit-identical output for both `measured-modal` and `physical`.
  - **Equivalence & passivity (`physical`)**: 1 vs 2 vs 4 threads on `RealTimePool` match single-threaded output within `1e-5` across dense chords, hammer contact, half-pedal, sympathetic resonance, and bass phantom partials; energy after strike release stays monotonically non-increasing (exact passivity preserved) and finite.
  - **Live coefficient swaps & layout fades under multithreading**: tuning/quality/rate-cap swaps (including T-016 D6 fade-out) with 4 threads produce finite, click-free output.
  - **Load balancing**: LPT partitioner balances a bass-heavy 10-key chord and a 40-key passage across `N` slots without empty slots when `units >= N`.
  - **Host edge cases**: `ExternalPoolHandle::exec` ignores out-of-range indices, calls when idle, and duplicate calls for the same index; partial execution and denied `dispatch` still produce exact output via inline fallback.
  - **Lifecycle**: `set_threads(4) -> render -> set_threads(1) -> render -> set_threads(4) -> drop` cleans up all worker threads with no leaks, panics, or hangs; `Clone` produces an independent working engine.
  - **Zero audio-thread & worker-thread allocation**: dedicated `parallel_no_alloc` test binary with `assert_no_alloc` proves zero heap allocations/frees on both audio thread and worker threads across `measured-modal` (RealTimePool + ExternalPoolHandle) and `physical` (RealTimePool), including live swaps and quality changes.
- **Spec-driven plugin tests** (`crates/piano/tests/thread_pool_spec.rs` + `no_alloc.rs`):
  - `PluginThreadPool` extension is advertised by the plugin.
  - Host providing `HostThreadPool` (multi-threaded pool, sequential pool, reverse-order pool, partial-skip pool, and denying pool returning `Err`) renders identical audio (within `1e-5` of a host without `HostThreadPool`) across chords, pedalled passages, mono & stereo outputs, and `activate -> process -> deactivate -> activate -> process` cycles.
  - Calling `PluginThreadPool::exec` while inactive or with out-of-range indices is a safe no-op.
  - `no_alloc` runs with a `HostThreadPool`-enabled test host, asserting zero allocations on both the audio thread and worker threads.
- **Release CPU benchmark**: `pi_passage --sweep` on desktop comparing 1 vs 2 vs 4 threads on `measured-modal` and `physical` (dense 40-key passage RTF, slowest block 0, 10-note chord attack), with Pi 3 run command recorded.
- **Gates**: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo nextest run`, `cargo test -p instruments-piano`, `julia --project=training -e 'using Pkg; Pkg.test()'`, and `cargo xtask bundle piano --release` + `clap-validator validate` all pass.

## Result (2026-12-11)

Built as specified by Codex from D1–D7 (not yet confirmed by the maintainer); Claude wrote the specification tests and finished the task after the first orchestrating session ran out of quota. Code: `parallel.rs` (pools, LPT partition), `measured_tasks.rs`, `physical/tasks.rs`. One change against the design: the workers also compute the phantoms' string slope, because reading every bass key's `u` back from the workers' caches each sample made two threads slower than one.

**Benchmark** (Ryzen 7 7800X3D, 8 cores, governor `powersave`, release, 64-sample blocks, `pi_passage --sweep`; 40 keys, pedal down):

| Core | Threads | RTF | ns per resonator-sample | Warm block 0 (µs) | 10-note chord attack (µs) |
| --- | --- | --- | --- | --- | --- |
| `measured-modal` | 1 | 0.045 | 0.267 | 374.7 | 300.2 |
| | 2 | 0.041 | 0.241 | 333.4 | 301.1 |
| | 4 | 0.030 | 0.177 | 297.9 | 294.5 |
| `physical` | 1 | 0.292 | 0.606 | 1632.0 | 900.3 |
| | 2 | 0.234 | 0.486 | 1266.7 | 750.8 |
| | 4 | 0.163 | 0.340 | 1156.0 | 669.0 |

- Four threads: 1.5× (measured), 1.8× (physical). **The attack block gains only 1.26× / 1.4×**: part of the chunk stays on the audio thread (the noise bank, the phantoms, the soundboard). Which part dominates was not profiled.
- **The Pi is not measured.** Whether this is enough for Ultra there is open: `cargo build --release -p instruments-dsp --example pi_passage`, then `scripts/pi-clock-log.sh LOG target/release/examples/pi_passage --sweep` (no `taskset`: the workers inherit the mask).
- **For T-026:** worker threads run at the priority of the thread that calls `set_threads`. If the audio thread is later raised to `SCHED_FIFO` and the workers are not, they can be preempted while it waits for them (review 1, 6; not reproduced).

**Gates:** 677 nextest, `cargo test -p instruments-piano`, 14,368 Julia, clippy, fmt, bundle and clap-validator (38 passed, 6 skipped). No GUI code changed.

## Review triage

### Review 1 — Claude Opus (read-only)

| # | Point | Right? | Done |
| --- | --- | --- | --- |
| 1 | A key without active modes keeps a stale task index: lost buffers, panic | yes (test failed) | `partition` clears the indices; regression test |
| 2 | Physical core dispatched to the CLAP host, against D4 | yes (test failed) | Dedicated pool only; the three tests that encoded the dispatch corrected |
| 3 | A panicking task hangs the engine | dedicated pool: yes (test hung); external pool: no hang | Worker catches and reports on the audio thread. After a task panic the external handle runs everything inline, recorded |
| 4 | Threshold ignores segment length | yes (measured up to 2× slower at 1-sample segments) | `chunk_min_work` |
| 5 | Every event discards the workers' state | yes by reading; no measurable cost | Collected only where `ModeState` is touched |
| 6 | Priority inversion under `SCHED_FIFO` | not reproduced | Hint for T-026 above |
| 7 | Physical threshold 1536, not 2048 | yes | Fixed |
| 8 | `pi_passage` changed its default metric | yes | Restored, comparable with T-055 |
| 9 | Coverage gaps | yes | Tests for 1 and 3; the passivity test still measures level, not energy |

### Review 2 — GLM-5.3 (stopped at its turn limit)

| # | Point | Right? | Done |
| --- | --- | --- | --- |
| F0 | `thread_pool_no_alloc` aborts under `cargo test`: clack-host logs the refusal, libtest's capture allocates | yes | The `Deny` host left that test; refusals stay covered by `thread_pool_spec` and `parallel_spec` |
| F1, F2 | As review 1, 3 and 7 | yes | As above |
| F3, F4 | Generation wrap after 2⁶⁴ batches; buffers lost after a panic | negligible | Recorded |

### Found while finishing, missed by both

**The physical core on one thread was 2.6× slower than `main`** (RTF 0.94 against 0.36): the free-force loop had moved into a closure, which is compiled without the dispatched SIMD target (the rule at the top of `kernel.rs`). Fixed. No test guards it; compare `pi_passage --physical` with `main` after touching `StepChunk`.

### Review of the fixes — Codex

Five points, no change to the shipped behaviour: the external pool's inline fallback after a panic (recorded above), a panic payload whose own `Drop` panics, pedal breath collecting state it may not need, the restored `pi_passage` metric (kept for T-055), and the `Deny` host missing from the allocation test (accepted).
