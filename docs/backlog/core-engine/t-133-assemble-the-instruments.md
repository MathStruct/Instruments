---
title: "T-133 — Assemble the instruments built on separate branches into one plugin and app"
---
# T-133 — Assemble the instruments built on separate branches into one plugin and app

**Status:** in progress (since 2026-12-23) · **Scope:** rust, architecture, docs · **Depends on:** the instrument branches

**Read for that:** [[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]], [[overview|Overview]], [[t-122-engine-structure-before-new-kinds|T-122]], [[t-123-events-for-the-next-instruments|T-123]].

**What:** The maintainer has four instruments built in parallel sessions (2026-12-23) and asked the piano session to pass information between them and to put the plugin and app together.

| Instrument | Branch | State on 2026-12-24 | Spec |
| --- | --- | --- | --- |
| Piano | `claude/pensive-pascal-1ow2lu` | shipped; T-130 in review; the others are merged here | 001, 003 |
| Tonewheel organ, two combo organs | `claude/eager-shannon-lc7fgc` | merged up to 0a3640b: engines, parameters, presets, editors; **in the plugin and the app** | 004 |
| Pipe organ | `claude/confident-hawking-ylervj` | merged up to 732efc9: engine, editor in three languages, plugin, app with window and web remote, microtuning | 005 |
| Electric piano, Clavinet (two instruments) | `claude/electric-piano` | merged up to d7ee8b5: survey, spikes, Julia models of a bar and of the Clavinet's string, Spec 006 accepted. Since then on that branch: the *Electric Piano* in plugin and app ([[e-013-choose-the-instrument\|E-013]], 2026-12-26) | 006 |

**In `Instruments.clap`, the VST3 and `instruments-standalone --instrument ID`:** `piano`, `pipe-organ`, `tonewheel-organ`, `drawbar-combo-organ`, `tab-combo-organ`. In the standalone app every one has a window and a web remote (O-008): one view per instrument in `crates/remote-ui/src/views/`. The remote shows no rotor speeds for the tonewheel organ, since the telemetry has none. The two electric organs' texts are not in Chinese yet. Host tests: `crates/plugin/tests/pipe_organ.rs` and `electric_organs.rs`; the editors in `gui_x11.rs`.

## Rules the sessions were asked to follow

- Each session owns its instrument crate, its series pages and its backlog folder. The front ends (`crates/plugin`, `standalone`, `gui` shell, `vst3`, `remote-*`), `crates/instrument`, the shared `Event`, [[status|Status]] and [[backlog|Backlog]] are merged here.
- A change to shared code is a small commit of its own or a request, so that two versions do not arise.

## Order

1. **Pipe organ first.** It is the only branch with real wiring for a second instrument.
2. **Tonewheel and combo organs**, merged as engines right after, then wired in the pipe organ's way (done 2026-12-24): `route_key` for the manuals, parameters for everything else ([[adr-0011-keyboards-as-key-codes-controls-as-parameters|ADR-0011]], proposed).
3. The **electric piano** the same way when it is pushed.
4. Duplicated DSP (valve stages, half-band oversampling, rotary and spring effects) moves to `crates/dsp` when a second instrument uses it, not before.

**Done when:** every instrument plays from `Instruments.clap`, the VST3 and the standalone app; both validators and all gates pass; the piano's output is bit-identical to before the merge; the packages contain each model's licence.
