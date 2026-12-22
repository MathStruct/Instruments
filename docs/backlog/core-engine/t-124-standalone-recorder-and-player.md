---
title: "T-124 — Record and play back in the standalone app"
---
# T-124 — Record and play back in the standalone app

**Status:** open (proposed) · **Scope:** rust, gui, standalone · **Depends on:** —

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Features*), [[t-026-standalone-app|T-026]], [[t-112-standalone-as-a-desktop-app|T-112]].

**What:** The standalone app cannot keep what was played. Add:

- record MIDI to a standard MIDI file, always running into a ring of the last minutes, so that a good take can still be saved afterwards;
- play a MIDI file through the current instrument (the reader exists in `crates/demos/src/midi.rs`);
- render that file offline at *Reference* quality to WAV, from the window and as a command;
- optionally a metronome.

Writing happens on its own thread; the audio thread only fills a ring.

**Done when:** A recorded performance played back gives the same events at the same samples; the offline render equals `instruments-demos` for the same file and settings; no allocation or I/O in the callback; works from the window and the web remote.
