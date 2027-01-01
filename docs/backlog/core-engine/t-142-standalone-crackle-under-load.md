---
title: "T-142 — Standalone crackles under many keys: real-time priority through RealtimeKit, two threads by default"
---
# T-142 — Standalone crackles under many keys: real-time priority through RealtimeKit, two threads by default

**Status:** in progress · **Area:** rust, docs · **Depends on:** [[t-112-standalone-as-a-desktop-app|T-112]] (done), [[t-024-multithreading-across-keys|T-024]] (done)

**Read for that:** [[standalone-and-remote-control|Standalone and remote control]], [[t-029-quality-levels-and-cost-settings|T-029]], [[piano-notes|Piano notes]].

**What:** the maintainer's desktop PC (i5-7300HQ, 4 cores, Arch, PipeWire) sometimes makes a scratching sound when many keys play in the standalone.

## Diagnosis (2026-12-22, measured on that PC)

Missed block deadlines, from two causes:

1. **The audio thread runs at normal priority.** The user's `ulimit -r` is 0, so `SCHED_FIFO` is refused (`SCHED_FIFO refused; using normal scheduling`), and on the PipeWire and PulseAudio hosts the callback was never raised at all. `ps -L` shows `pw_out` as `TS`. Any desktop load can preempt it.
2. **The physical pianos have almost no headroom on one thread.** 88 keys, pedal down, struck in groups of 8 every 40 ms (8 s, 48 kHz, 128 frames = 2.667 ms, desktop in use, no real-time priority):

| Model | Quality | Threads | Mean load | p99 / deadline | Missed blocks |
| --- | --- | ---: | ---: | ---: | ---: |
| `salamander-c5` (measured) | Ultra | 1 | 0.18 | 0.39 | 0 / 3000 |
| `salamander-c5-literature` | Ultra | 1 | 0.98 | 1.33 | 1046 / 3000 |
| `salamander-c5-literature` | Ultra | 2 | 0.70 | 0.98 | 19 / 3000 |
| `salamander-c5-literature` | Ultra | 3 | 0.60 | 2.39 | 70 / 3000 |
| `salamander-c5-literature` | Medium | 1 | 0.45 | 0.73 | 0 / 3000 |

The other physical models cost about the same as the literature one (`pi_passage`, 40 keys: 0.73–0.89 of one core). Not the cause: clipping (the [[t-111-output-headroom-and-safety-limiter|T-111]] limiter holds the output under −1 dBFS).

## Decisions

| | Question | Decision |
| --- | --- | --- |
| **D1** | How to get real-time priority without an `rtprio` limit | Ask RealtimeKit over the system D-Bus with `zbus` (already a dependency; no C D-Bus library, so not cpal's `realtime-dbus`), for the audio callback thread and the DSP workers, when `rt_priority > 0`. Priority capped by RealtimeKit's maximum. `RLIMIT_RTTIME` as RealtimeKit requires; on `SIGXCPU` those threads fall back to normal scheduling until the audio restarts, instead of the process being killed. All of them get real time or none. A user whose `rtprio` limit allows the wanted priority gets `SCHED_FIFO` directly, without RealtimeKit. |
| **D2** | Default `threads` on desktop | 2 where at least 4 logical CPUs are available, else 1 (`aarch64` stays 3). Three threads were worse in the tail on this 4-core PC. |
| **D3** | Default quality | Unchanged (`Ultra`, T-029 D1). Lowering it is the user's choice (`--quality medium`). |

## Tests

- Settings: the thread default for 1, 2, 4 and more CPUs.
- RealtimeKit request: priority cap, `RLIMIT_RTTIME` values, which threads of `/proc/self/task` are chosen, scheduling-policy check.
- Live on this PC: `ps -L` shows the callback and worker in a real-time class.

## Implementation (2026-12-22)

`crates/standalone/src/rtkit.rs` (new), the callback reports its thread id (`output.rs`), a thread of its own looks for new threads every 100 ms (`Keeper`, started in `main.rs`), `threads_for` in `settings.rs`.

Checked on the PC: with `salamander-c5-literature`, `pw_out` and `dsp-worker-1` run as `RR 20`, `rtkit-daemon` logs both grants, no xruns while silent.

**Not verified:** playing many keys live with the new scheduling (the load table above is offline, at normal priority); a model switch or *Setup* change while running.

**Maintainer, 2026-12-23, with this build:** no crackle at *Medium*, still crackles at *Ultra* (piano model not noted). Before that, both threads were seen as `RR 20` while silent, and the Rust gates passed on the merged tree (1194 tests).

**Remaining gap:** `Ultra` physical pianos still have little headroom here (0.70 mean on two threads); `--quality medium` if it still crackles.

**Review, first round (2026-12-23/24):** Claude Opus and Claude Sonnet, read-only, one family. Both: fix first.

| Finding | Fix (2026-12-24) | Test |
| --- | --- | --- |
| The `SIGXCPU` fallback did nothing: RealtimeKit sets `SCHED_RESET_ON_FORK`, which a process without privileges may not clear (`EPERM`), so 200 ms without a pause killed the process | The handler keeps the flag, and `errno` | `the_overrun_handler_demotes_threads_marked_reset_on_fork` |
| With each `SIGXCPU` the kernel raises the soft limit by 1 s, past the hard one: the next overrun killed without a signal | The handler sets the limit again | `overruns_survive_with_realtimekit` |
| The callback could be real-time while a worker was not (refused worker, up to 1 s after a model switch) | Workers first, all or none, three attempts 5 s apart, a look every 100 ms | `a_refused_worker_keeps_the_callback_normal_and_is_tried_again` |
| Workers that are real-time through an `rtprio` limit were not covered by the fallback, and the callback ended below them | All DSP threads are listed; the callback is raised directly where the limit allows it | `an_rtprio_limit_raises_directly_and_known_real_time_threads_are_listed` |

**Review, second round (2026-12-24):** Codex (`gpt-6.2-sol`), read-only, on the fixes above: fix first. Its findings were checked against the code and led to a simpler structure:

| Finding | Fix (2026-12-24) | Test |
| --- | --- | --- |
| Limit set only before a request, not for a stream raised directly after an overrun | The handler sets it, and also demotes the thread that got the signal, listed or not; an inherited limit gets the handler too | `overruns_survive_with_realtimekit` (every other round unlisted) |
| An overrun between two grants could leave the later one active | Announced before the threads are gone through, checked after every grant, demoted again when reported | `an_overrun_between_two_grants_stops_and_demotes` |
| D-Bus calls could block Ctrl-C, closing the window and *Setup* | `Keeper`: a thread of its own; no property cache, 2 s per call | `a_hanging_daemon_blocks_nobody` |
| A grant after its timeout undid the fallback | A normal group is checked at every look | `a_late_grant_is_taken_back` |
| An overrun was blamed on the stream seen next | The handler records whose it was | `after_an_overrun_only_a_new_stream_is_promoted` |
| Old thread ids could reach another process | Forgotten when unused; the handler checks that a thread is ours (`tgkill`, signal 0) | `workers_come_before_the_callback_and_ended_ones_are_forgotten` |
| Workers that could not be listed counted as none; one failed connection was final | No promotion without the list; the same three attempts, new for every group | the same, and `a_refused_worker_…` |
| 32-bit `rlim_t` did not compile | Converted at the call | none (not built for a 32-bit target) |

**Review, third round (2026-12-24):** Codex again, on the rework: fix first, nothing severe on the RealtimeKit path. Fixed: after an overrun, a new model's workers stayed real-time where an `rtprio` limit lets the loader raise them (`after_an_overrun_only_a_new_stream_is_promoted`); an inherited `RLIMIT_RTTIME` was guarded only after the first callback, now before any thread is raised (`an_inherited_limit_is_guarded`); a late grant stayed while the threads could not be listed (`a_late_grant_is_taken_back`).

`overruns_survive_with_realtimekit` (ignored by default, needs a desktop) provokes four real overruns after grants of RealtimeKit. It passes on the PC. Before the rework, taking out either of the first two fixes made the kernel kill it (`SIGKILL`).

**Known limits:** a callback that the sound server itself made real-time stays so, also when a worker is refused or after a model switch following an overrun. For about 100 ms after a model switch (longer when D-Bus is slow) the new workers run at normal priority under a real-time callback. With PulseAudio the callback's thread also does the client's socket I/O, now at real-time priority. A thread id reused by another process between the handler's check and its call would be reached. JACK, PulseAudio and ALSA were not tried live. The two-thread default is not measured on Windows and macOS.

**Integration review (2027-01-01).** Codex found that the keeper could bypass a failed inherited CPU limit guard and promote a thread ID reused by another process. The keeper now checks the guard before either promotion path. Direct promotion checks process membership immediately before the scheduler call. A thread can still exit between those calls. Reject a zero soft limit or less than 20 ms between limits as a conservative recovery margin. See `an_inherited_limit_is_guarded` and `only_live_threads_of_this_process_are_eligible`.

Qwen reviewed the follow-up fixes without findings. Ministral reviewed the integrated scheduling code. Its proposed changes to reset saved limits and retry indefinitely would lose protection on later signals and defeat the bounded retry policy. The handler restores the limits and repeated demotion is intentional when a grant races the signal. Both the player and keeper guard promotion. The local review output was length-limited.

The merged build passed formatting, Clippy, 1,527 Rust tests, 177,308 Julia checks, CLAP and VST3 validation and five GUI tests. Twelve Rust tests were skipped by default. The real overrun experiment and hardware listening were not repeated. The Ultra crackle remains open.
