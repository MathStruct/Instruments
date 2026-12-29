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
| Tonewheel organ, two combo organs | `claude/eager-shannon-lc7fgc` | merged up to e52eb93: engines, parameters, presets, editors; **in the plugin and the app** | 004 |
| Pipe organ | `claude/confident-hawking-ylervj` | merged up to 6929506: engine, editor in three languages, plugin, app with window and web remote, microtuning with tuning files | 005 |
| Electric piano, Clavinet (two instruments) | `claude/electric-piano` | merged up to a981492: Julia models of a bar and of the Clavinet's string; the *Electric Piano* in plugin and app ([[e-013-choose-the-instrument\|E-013]], 2026-12-26) | 006 |

**In `Instruments.clap`, the VST3 and `instruments-standalone --instrument ID`:** `piano`, `electric-piano`, `pipe-organ`, `tonewheel-organ`, `drawbar-combo-organ`, `tab-combo-organ`. In the standalone app every one has a window and a web remote (O-008): one view per instrument in `crates/remote-ui/src/views/`. Host tests: `crates/plugin/tests/pipe_organ.rs` and `electric_organs.rs`; the editors in `gui_x11.rs`.

## Rules the sessions were asked to follow

- Each session owns its instrument crate, its series pages and its backlog folder. The front ends (`crates/plugin`, `standalone`, `gui` shell, `vst3`, `remote-*`), `crates/instrument`, the shared `Event`, [[status|Status]] and [[backlog|Backlog]] are merged here.
- A change to shared code is a small commit of its own or a request, so that two versions do not arise.

## Order

1. **Pipe organ first.** It is the only branch with real wiring for a second instrument.
2. **Tonewheel and combo organs**, merged as engines right after, then wired in the pipe organ's way (done 2026-12-24): `route_key` for the manuals, parameters for everything else ([[adr-0011-keyboards-as-key-codes-controls-as-parameters|ADR-0011]], proposed).
3. The **electric piano** the same way when it is pushed.
4. Duplicated DSP (valve stages, half-band oversampling, rotary and spring effects) moves to `crates/dsp` when a second instrument uses it, not before.

## Review of everything new compared with `main` (2026-12-29)

All branches were merged into `claude/electric-piano`; Codex (OpenAI) and Gemini each read the same five packages: shell, piano, electric piano, pipe organ, electric organs. Static reviews; the author checked every finding in the code and wrote a test for each fix.

**Fixed:**

- *Shell:* the pipe organ did not start on ARM (its room refused the shorter default tail); a saved pipe organ project reported its own model as missing; the standalone app started with the engine's defaults and glided to the parameters; keys on the web remote were transposed again; a cancelled touch left a note sounding; keyboards that begin or end on a black key drew it outside; after a rescan the remote described the folder instead of the model that plays; tuning files are read by bare name, from regular files only; a failed change of the render mode left the wrong mode; a model with a name too long to be saved is refused; licences in the Nix package and sources of the organs in `NOTICE`.
- *Pipe organ:* pipes struck again or retuned kept old coefficients; readers could see a half-written tuning; the room now follows the actual sample rate and plays its last block; the model reader refuses more impossible values; subnormal numbers are switched off while rendering.
- *Electric organs:* the highest drawbar leaked for a moment when percussion went off; the busbar's load could pass zero and turn the sound over (extreme settings only); the speed switch and its pedal could disagree; the springs were cut when their depth went to zero; smoothers now arrive.
- *Electric piano:* a mode that crossed the highest frequency while the tuning moved was lost; the Julia reference overflowed for a mode that dies out within the contact.
- *Recheck of the fixes:* a reader of the tuning could still mix two scales after four collisions; a new strike cut a mode that the tuning had carried past the limit; the combo organ stayed active while its controls moved; a model without jet gave no number; the speed switch in the plugin's editor did not win over the pedal; horn and drum speeds could come from two moments; the limit on a model's name was too high; the Nix package had the licences in another place than `NOTICE` says.
- *Second recheck (Gemini):* the combo organ still stayed awake while the springs' controls moved (its silence timer now follows the length of the tail); a loaded state or preset, and choosing the speed the list already shows, did not win over the rotor pedal in the plugin; a strike for which the tuning leaves no pipe changed the record of the one still dying away; the test of the rotary speaker's travel time could not fail.
- *Third recheck (Codex):* a mode kept past the highest frequency was pushed again by every new strike and could stay for good; the pipe organ's reader accepted a model name of any length; the plugin's editor could show horn and drum speeds of two moments. It found nothing wrong in the fixes for Gemini's other points. Both then read these last fixes and found nothing.
- *Piano:* see [[t-130-strike-to-strike-variation|T-130]].

**Not a fault:** the combo organ's "late" reset (it clears itself in the same sample); very low sample rates in `low_rate` (every engine refuses rates below 1 kHz) and impossible bands in `noise_band` (the piano passes fixed centres).

**Open:**

- **Tonewheel organ, Spec 004 item 6:** at full drive, level 0.5, the highest wheel's strongest alias at the rotary output is at −43 dB at 48 kHz, not below −50 dB (44.1 kHz: −58 dB; line output −74 dB; drive 0.6: below −119 dB). The earlier test stopped at drive 0.6. Oversampling the speaker's amplifier four times instead of twice should cure it and changes sound and cost ([[h-002-engine-stage-1|H-002]]).
- **Clavinet:** both readers accept strings with overdamped modes, which the Julia reference refuses to play ([[e-010-clavinet-reference-model|E-010]]).
- The piano's parallel rendering uses `try_lock` on the audio thread, as on `main`: it never waits, but the rule says no locks.
- The Nix package has no `THIRD-PARTY-LICENSES.txt`, as on `main`; the release archives have it.
- Nothing was measured on a Raspberry Pi 3 or in a DAW.

**Done when:** every instrument plays from `Instruments.clap`, the VST3 and the standalone app; both validators and all gates pass; the piano's output is bit-identical to before the merge; the packages contain each model's licence.
