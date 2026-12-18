---
title: "T-111 — Output headroom and a safety limiter, so dense playing does not clip"
---
# T-111 — Output headroom and a safety limiter, so dense playing does not clip

**Status:** done (2026-12-18; the maintainer's re-recording pending) · **Scope:** rust, dsp, plugin, standalone · **Depends on:** T-107 (the `AudioEngineSlot` both front ends render through)

**Read for that:** [[plugin-formats|Plugin formats]] (the audio thread's rules), [[t-040-demo-renders|T-040]] (*Gain*: the demos' fixed −6 dB), [[piano-14-computational-cost|Piano 14]].

**What:** The maintainer heard scratching from the CLAP plugin while recording a whole MIDI file played live, once many keys sounded together. The engine sums every key with no headroom, and the plugin's *Gain* defaulted to 0 dB with nothing after it. Offline renders of the demo MIDI files (2026-12-18, `instruments-demos render`, raw engine output before the demos' own gain) peak at **+2.7 dBFS** (Bach WTC) and **+7.1 dBFS** (the full-keyboard fortissimo chords of `test-velocity-register`). Inside a float host that is harmless. Wherever the signal becomes fixed-point (the audio interface while monitoring, a 16/24-bit recording or bounce, the standalone's integer output) it is cut off hard, and that is the scratching. [[t-040-demo-renders|T-040]] had already seen it ("at 0 dB the full-keyboard chord peaked at +4 dBFS") and worked around it in the demos only.

### Design decisions (made 2026-12-18 with the maintainer's go-ahead, no open choice)

| ID | Decision | Choice |
| --- | --- | --- |
| **D1** | Headroom | The *Gain* parameter's default goes from 0 dB to **−6 dB**, the demos' fixed level (`GAIN_DB`). Saved projects and presets store every value, so they keep their gain; only new instances start at −6 dB. |
| **D2** | Safety limiter | `instruments_dsp::limiter::OutputLimiter`: a peak limiter, stereo-linked, **zero latency** (no look-ahead, so no reported latency and no delay while playing live), instant attack, a **40 ms hold** after the last sample that lowered the gain, then exponential release (100 ms), ceiling **−1 dBFS** (the demos' `CEILING_DBFS`). Below the ceiling it passes the signal bit-exact. Non-finite samples become silence. No allocation, no locks: safe on the audio thread. |
| **D2a** | Why the hold | Added during the build and recorded after the Codex review (2026-12-19): without it the gain would recover within one cycle of the lowest notes (A0 is 27.5 Hz, a period of 36 ms) and follow the waveform, which is audible as distortion of the bass. 40 ms covers one period of A0. |
| **D3** | Where it sits | Once, at the end of `AudioEngineSlot::render_with`, after the engine's smoothed output gain and the model-switch fades. Both the plugin and the standalone render through the slot, so both are protected, offline bounces included. It is always on. A switch to turn it off can follow as a parameter if someone wants the raw float output. |

**Done when:**
- Unit tests in `crates/dsp`: passes unchanged below the ceiling; holds a +7 dBFS burst at or below −1 dBFS; returns to unity within a few release times; links the channels (keeps the stereo ratio); turns non-finite input into silence; `reset` forgets the gain reduction.
- A slot test in `crates/instrument`: an engine that renders far above full scale comes out at or below the ceiling.
- A test through the piano at the default gain: a fortissimo chord over all 88 keys with the pedal down peaks at or below −1 dBFS and stays finite.
- Gates green, the plugin bundle passes `clap-validator`, vault updated, a line in `demos/CHANGES.md` is not needed (the demos render through `PianoEngine` directly with their own gain).
- Maintainer: record the same live MIDI performance again and confirm that the scratching is gone.

### Result

- `crates/dsp/src/limiter.rs`: `OutputLimiter` as in D2. It stores the gain reduction separately from the gain: decaying `1 - (1 - g)·a` in `f32` stalled at 0.99986 and never reached unity, which the first test run caught. Eight tests in `crates/dsp/tests/limiter.rs`.
- `AudioEngineSlot::render_with` runs the fades, then the limiter; `reset` resets it. The slot tests' `Tone` engine now renders ±0.5 (below the ceiling, so its fade assertions stay bit-exact), and a new model `loud` (±8) checks the ceiling.
- *Gain* default −6 dB (`GAIN_DEFAULT_DB`). The factory presets *Default*, *Baroque pitch* and *Long sustain* stored 0 dB and now store −6 dB; *Werckmeister III* has no gain record and takes the default.
- What it means in practice, from the raw peaks above: at −6 dB the Bach (the loudest repertoire piece measured) peaks at about −3.3 dBFS, so the limiter does nothing there. Only full-keyboard fortissimo chords reach about +1 dBFS and get pulled down by about 2 dB. Old projects saved at 0 dB keep that gain; there the limiter catches up to about 8 dB on the same chords instead of clipping.
- `crates/plugin/tests/output_headroom.rs`: all 88 keys at velocity 1.0 with the pedal down, through the in-process CLAP host at the default gain, peak at or below −1 dBFS and within 3 dB of it.
- Found on the way: `note_edits::neutral_voicing_parameters_and_no_edits_keep_the_default_sound` failed on this machine already on `main` (CI passed). It waited a fixed 30 ms for the coefficient worker, too short here for the 2026-12-18 tables. It now waits 300 ms.
- Gates: fmt, clippy, nextest green; `clap-validator` 38/38 run passed, `vst3-validator` 47/47.

### Review (2026-12-19)

Codex reviewed the T-111 commit together with T-112 (triage on [[t-112-standalone-as-a-desktop-app|T-112]]'s page). Its one T-111 finding: the limiter holds its gain for 40 ms, which D2 did not say → right; the hold stays and is now D2/D2a, with the test `the_gain_holds_forty_ms_after_an_overload_then_releases` in `crates/dsp/tests/limiter.rs`.
