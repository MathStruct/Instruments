---
title: "T-083 — Transpose and octave buttons: shift incoming notes by semitones and octaves"
---
# T-083 — Transpose and octave buttons: shift incoming notes by semitones and octaves

**Status:** done 2026-12-13 (D1–D4 decided by the maintainer 2026-12-12, as proposed; the DAW checks are pending) · **Area:** rust, plugin, gui, standalone · **Depends on:** —

**Read for that:** `crates/plugin/src/audio.rs` (note and CC events), `crates/instrument/src/lib.rs` (`accepts_key`), [[t-046-keys-from-the-editor|T-046]] (the editor's keyboard), [[t-049-mts-esp-and-scala|T-049]] (tunings map keys to pitches), [[t-086-keys-outside-the-instruments-range|T-086]].

**Why:** the maintainer wants a transpose / octave control (2026-12-12): a small keyboard (49 or 61 keys) reaches the piano's ends, and a piece can be played in another key with the same fingering.

## What

A plugin-level **Transpose** in semitones and two **Octave −/+** buttons beside it in the editor's top bar (an octave button moves Transpose by 12). Incoming notes (host, MIDI, the standalone's keyboard) are shifted before they reach the instrument; the editor's keyboard lights the key that sounds.

## Decisions (decided by the maintainer 2026-12-12: the proposals)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | What Transpose is | (a) **a remap of keys (key 60 played → key 62 sounds), so the real string of that key sounds and a Scala tuning moves with it**; (b) a pitch shift of the same key | **(a)**: what a keyboard's transpose does, and the only one that keeps the physical model honest |
| **D2** | Range and parameter | (a) **−48…+48 semitones, a stepped parameter, not automatable (changing it is a performance choice, not a mix one), saved with the project**; (b) automatable | **(a)**: hosts that automate a remap mid-note leave stuck notes in some plugins; here held notes stay safe anyway (D3) but automation adds nothing |
| **D3** | Held notes when Transpose changes | (a) **a note-off goes to the key its note-on started (a 128-entry table per channel), so held notes ring on and release correctly; new notes use the new shift** | (a) |
| **D4** | Notes shifted past the instrument's keys | (a) **dropped unless the instrument plays out-of-range keys ([[t-086-keys-outside-the-instruments-range|T-086]])**; (b) folded back by octaves | **(a)**: folding plays notes the player did not ask for |

Instrument-free: it lives in `crates/plugin` and the standalone app's event path, so every instrument gets it ([[adr-0010-interchangeable-model-kinds|ADR-0010]]).

## Done when

- Tests: note-on/off pairs across a Transpose change release the right keys; shifted keys outside the range are dropped; sustain and sostenuto act on the sounding keys.
- In a DAW: octave buttons, a held chord while transposing, a Scala tuning transposed.

## Implementation design (2026-12-13)

**I1 — What it is.** Transpose is a plugin-level setting, not a CLAP parameter (D2: not automatable, so the host never sees it; the instruments' `ParamTable`s stay untouched). It is an `AtomicI8` in `InstrumentShared`, −48…+48, read by the audio thread at the start of every `process` and `flush`; a change applies to the next note-on, never to a held one (D3).

**I2 — Shift and filter** (D1, D4). A host or MIDI note-on for played key `k` sounds key `s = k + transpose`. If `s` is outside 0…127 or `!instrument.accepts_key(s)` the note is dropped (when [[t-086-keys-outside-the-instruments-range|T-086]] lands it changes only `accepts_key`). Everything after that — `NoteTable`, `strike_engine`, the engine's sustain and sostenuto — works on `s`, so the pedals act on the sounding keys with no change of their own. The editor's own keys (T-046) are **not** shifted: the editor shows and plays sounding keys, and the keys it lights come from the engine, so they light the key that sounds.

**I3 — Note-offs go to the key the note-on started** (D3). The plugin's `NoteTable` keeps each host address (which carries the played key) in the row of its sounding key, as today. `end_host` with a specific key `k` visits the rows `k−48…k+48` (clamped to 0…127; no note played on `k` can sound elsewhere) and matches the stored address as now; `Match::All` visits every row as now. A note-on whose address is already held in another row (the same played key and address struck again after a Transpose change) first releases that entry, as a note-off would, so nothing sticks. The standalone app keeps, per port and channel, the sounding key of each played key (`[[[u8; 128]; 16]; MAX_PORTS]`, a sentinel for none): a note-off looks it up and clears it; a repeated note-on releases the old sounding key first. Its `held` bitmask stays indexed by sounding key.

**I4 — Storage.** `Snapshot` gets `transpose: i8`, saved in the v4 state as a section `TRNS` (`[version 1, value i8]`), absent when 0; a malformed section, a later version or a value outside −48…48 is ignored (0), and older builds skip it. Presets neither save nor change Transpose (it is a performance setting, like the MIDI map). The plugin restores it in `load` and marks the project dirty when the editor changes it.

**I5 — The editor.** In the top bar, after the Play/Edit pills: a button *Oct −*, a drag value showing the transpose (*0*, *+2*, *−12*; drag or type, steps of 1, −48…48, double-click resets to 0), a button *Oct +*. An octave button moves Transpose by 12, clamped. Both buttons are disabled at their end; texts and hover descriptions through `ui_texts!` with German and Chinese (*Transpose: shifts incoming notes by semitones. The key that sounds lights on the keyboard.*). Narrow windows keep the three controls (they are short). The header reaches the atomic through an `Arc<AtomicI8>` from the shared state; it calls `host.mark_dirty()` on a change.

**I6 — The standalone app.** `[midi] transpose = 0` in its settings file (−48…48; outside that the app refuses to start with a message, like other bad settings); applied in `Midi::event` as I2/I3.

**I7 — Tests** (Done when). `NoteTable`: a note-on at Transpose 0, a change to +2, then its note-off releases the key that sounded (60), and a new note-on on 60 sounds 62; the same with note ids and with MIDI 1.0 addresses; a re-strike of a held address after a change releases the old key; a wildcard note-off and a choke still end everything. The plugin (test host): a note shifted past 127 or below 0 or onto a filtered key is dropped; with sustain down, shifted notes ring on their sounding keys and the pedal's release ends them; the `TRNS` section round-trips and out-of-range or malformed values are ignored; `process` across a Transpose change allocates nothing (`tests/no_alloc.rs`). The standalone app: the same pairing across a change, per port and channel (`tests/player.rs` or `midi.rs` tests).

## Outcome (2026-12-13)

Built as designed. Codex implemented; Opus fixed the GUI test and the header; GLM reviewed (no verified defects, three suspicions: the standalone re-strike, below, was right; a race on `Player::set_transpose` is impossible, since it takes `&mut self`; the wider note-off scan, at most 97 × 32 slots, is accepted).

- `Instrument::sounding_key(played, transpose)` (default method) shifts and filters; the plugin's `NoteTable::release_moved` releases an address that moved rows on a re-strike; `end_host` visits the rows ±48 of the played key.
- The standalone app re-strikes a key that sounds the same key without a release, as before T-083 (`output_matches_engine` caught the first version, which released first); only a moved note releases its old key.
- **The header:** with the transpose controls in it, the model's name stays only in *Wide* windows (≥ 1000 points; Details always has it), and the wordmark is hidden below 620 points of header width. `the_header_fits_at_every_size_and_shows_the_model_name_only_when_wide` now also checks that no two header texts overlap, at 480, 600, 699, 720, 999, 1100 and 2560 points, in every language.
- Labels are *Oct -* / *Oct +* (catalogue texts must be Latin-1); the value shows a typographic minus (*−12*) and accepts both minus signs when typed.
- Pending, by the maintainer: in a DAW, the octave buttons, a held chord while transposing, a Scala tuning transposed.
