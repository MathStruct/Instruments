---
title: "T-143 — MIDI assignment in the standalone, and pedals that can be inverted"
---
# T-143 — MIDI assignment in the standalone, and pedals that can be inverted

**Status:** step A implemented 2026-12-23, reviewed at integration on 2027-01-01; B and C open (proposed) · **Scope:** rust, gui, plugin, standalone · **Depends on:** [[t-082-midi-mapping-per-control|T-082]] (done), [[t-112-standalone-as-a-desktop-app|T-112]] (done)

**Read for that:** [[t-082-midi-mapping-per-control|T-082]] (D1, D2, I4–I9), [[t-010-pedals|T-010]] (pedal travel), [[standalone-and-remote-control|Standalone and remote control]] (protocol), `crates/standalone/src/midi.rs`, `crates/plugin/src/audio.rs`, `crates/gui/src/midi.rs`.

**Why (maintainer, 2026-12-23):** every slider, switch and button should be assignable to MIDI where that is reasonable. Most of all the damper pedal must be invertible: a sustain pedal with the wrong polarity is a common fault.

**What:** T-082 built *Learn*, *Invert*, *Range* and *Channel* for every parameter, but leaves three gaps:

1. **The pedals cannot be inverted.** CC 64, 66 and 67 go straight to `Event::Sustain`, `Sostenuto` and `Soft` in the plugin and the standalone, past the map (T-082 D2). *Invert* on a control learnt from CC 64 inverts that control, not the damper.
2. **The standalone has no *Learn*.** Its window and web remote do not implement `MidiMapping`; the player only reads the shared map file at start. Today an assignment has to be made in the plugin, and the standalone restarted.
3. **Only parameters can be learnt, and only from CCs, pitch bend and channel pressure.** Actions that are not parameters cannot be assigned, and pads or keys that send notes cannot be a source.

**Proposed steps:**

- **A. Pedal polarity.** A right click on a pedal in the dock offers *Invert* for sustain, sostenuto and soft, in the plugin and the standalone. Stored per user in the MIDI map file. Applied to the controller value before the travel is computed (`127 − value`), so half-pedalling still works.
- **B. *Learn* in the standalone**, window and web remote, with the menu of the plugin: new protocol messages for the map and the learn state, the audio thread's table swap and learn ring as in the plugin (T-082 I3, I6).
- **C. More targets and sources**, after A and B.

**To decide:**

| | Question | Proposal |
| --- | --- | --- |
| **D1** | Inverted pedal before its first message | Up. An inverted pedal sends nothing until it is moved, so the dampers must not start lifted. CC 121, CC 120 and a disconnected port also mean *up*, not a controller value of 0 |
| **D2** | Polarity per instrument or per controller | Per user and pedal first; per MIDI port only if someone plays two keyboards with different pedals |
| **D3** | Pedals learnt from another CC (T-082 D2 fixed them) | Yes, with CC 64/66/67 as defaults and *Reset* in the menu |
| **D4** | Notes as switch sources (T-082 D1 c) | For pads, only after a confirmation, since the learnt key no longer plays |
| **D5** | Actions beyond parameters | Transpose up/down, next/previous model, all sound off. Not: file dialogs, *Setup*, theme |

**Done when:**

- Tests, plugin and standalone: with *Invert*, CC 64 = 0 is fully down, 127 up, and values between give the mirrored travel; D1's cases leave the dampers down on the strings; the default stays bit-identical.
- A mapping learnt in the standalone's window works at once, survives a restart, and is read by the plugin.
- The audio callback does not allocate during learn and across a table swap.
- Maintainer: a real pedal of the wrong polarity plays correctly after one click.

## Step A as built (2026-12-23)

- **Use:** right click (long touch on a phone) on *Sustain*, *Sostenuto* or *Soft* in the dock → *Invert*. Works in the plugin, the standalone's window and a paired web remote. The hover text names the controller and says when it is inverted.
- **Decisions taken with it:** D1 and D2 as proposed (up until the first message, also after CC 120, CC 121 and when a port goes; per user and pedal). D3–D5 belong to B and C.
- **Turning a pedal round takes effect at once:** the audio side keeps each pedal's last raw value per port (`PedalInputs` in `instruments_params::midi_map`), so a pedal resting at 127 is up from the next block, without a pedal press.
- **Saved** in the user's `MIDI map.toml` as `[pedals]` / `invert = ["sustain"]`, under the same lock as the mappings (`midi_map_file::{load_pedals, merge_pedals, UserPedals}`). A file that is malformed, also only in `[pedals]`, is not overwritten. Mappings this build does not understand (another version's parameter or field, a mistake) are kept as they are. A build older than this one drops the section when it saves a mapping.
- **Not per project:** *This project's own map* does not contain the polarity. Other running instances see a change only after a restart or their own next pedal edit.
- **Remote protocol 6** (5 before the merge with the instrument branches, which had used that number too)**:** `SetPedalInverted` (paired clients), `InvertedPedalsChanged`, `Hello.inverted_pedals`.
- **Known limit:** inversion applies to every CC 64/66/67 the instrument receives. A DAW that sends CC 64 = 0 on stop, or a MIDI file recorded with a normal pedal, then presses the inverted pedal. Not checked in a DAW.
- **Tests:** `inverted_pedals_mirror_the_travel_and_are_up_until_they_move`, `inverted_pedals_and_mappings_survive_each_others_edits`, `inverted_pedals` (standalone, with the allocation check), `inverted_sustain_pedal` and `reset_lifts_an_inverted_pedal` (plugin; the level of the default and mirrored tails is equal, not compared sample by sample), `pedal_context_menu_inverts_the_polarity`, `pedal_polarity_is_shared_and_saved` (web remote).
- **Review, first round (2026-12-23/24):** Claude Opus and Claude Sonnet (the author's family): no lost, stuck or doubled pedal, no audio-thread or authorization defect. Fixed after it: two clients turning a pedal at once could save another polarity than the one heard (`simultaneous_pedal_edits_save_what_is_heard`); a mistyped `[pedals]` entry was dropped by the next save; the standalone did not take over another instance's saved polarity with its own edit.
- **Review, second round (2026-12-24):** Codex (`gpt-6.2-sol`), read-only: fix first. All five findings held and are fixed: a pedal or mapping edit dropped mappings this build does not understand (`mappings_of_other_versions_and_mistakes_survive_edits`; older than this task); a new audio setup lost held pedals (`held_pedals_survive_a_new_setup`; older too); turning round the pedal of an input that had just gone pressed it for a moment (`a_disconnected_pedal_does_not_move_when_turned_round`); a page of protocol 5 hung on a protocol 4 server (`older_servers_greeting_is_understood_as_incompatible`); a sleeping plugin showed another instance's change late (`pedal_polarity_is_saved_beside_the_map`).
- **Review, third round (2026-12-24):** Codex: the fixes work; a pedal edit still dropped unknown fields of a known mapping, now kept (same test).
- **With the five instruments (2026-12-24):** the polarity is saved per instrument, and only the piano's dock offers *Invert*. The tonewheel organ also answers to CC 64, so an inverted pedal stays the wrong way round there. Proposal: one polarity per user for all instruments.
- **Maintainer, 2026-12-24:** the pedal works in the standalone (release build with all fixes).
- **Integration (2027-01-01).** Codex and Ministral reviewed the changes. Only the acoustic piano offers inversion in its dock. The electric piano also receives sustain. The suggested missing inversion and binary threshold are already handled by `position` (127 minus the raw value before combining ports) and `pedal_event` (sostenuto at 64 or above). The local review ended mid-heading without a concrete race report. `UserPedals::set` serializes edits off the audio thread. The concurrent edit, reset, remote persistence and inverted pedal tests passed. Steps B and C remain proposed.
