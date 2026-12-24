---
title: "H-005 — The organ in the plugin and the app"
---
# H-005 — The organ in the plugin and the app

**Status:** in progress (the crate side is built, review pending) · **Scope:** rust, plugin, standalone · **Depends on:** [[t-122-engine-structure-before-new-kinds|T-122]], [[t-123-events-for-the-next-instruments|T-123]], H-003

**What:** Implement `Instrument` and `Engine` for the organ, with parameters, state, presets and an editor. What it needs from T-123: the manual (or MIDI channel) of a note; expression (CC 11); drawbars, tablets and Leslie speed as automatable parameters; a note's velocity as contact speed only. `Engine`'s sustain methods have no meaning here; the sustain pedal could switch the Leslie.

The [[h-008-settings-to-experiment|settings]] become parameters too, most of them on a page for experts.

**Names and notices, before anything is released:** "Hammond" and "Leslie" are trademarks. Product, plugin, presets, logo and web address use neutral words (*tonewheel organ*, *rotary speaker*); the real names appear at most in descriptions, with a note that the project is not affiliated with their owner. The organ is called **Tonewheel Organ** (maintainer, 2026-12-23): crate `instruments-tonewheel-organ`, type `TonewheelOrgan`. Its speaker is the **Rotary Speaker** (`RotarySpeed`, `RotaryOn`, `RotaryBalance`). These pages keep the real names, because they describe the real instrument. Whether "B-3" is registered was not found out. `NOTICE` names the papers and collections whose measurements the model uses.

**Built (2026-12-24), in `crates/tonewheel-organ`:** `Tonewheel` implements `Instrument`, `TonewheelEngine` implements `Engine`; both are a thin layer over `TonewheelOrgan`, which does not know them. They use `route_key` and `EXPRESSION` from O-005. That interface rests on ADR-0011, which is *proposed*: if it changes, only `instrument.rs` and `keys.rs` change.

- **Keyboards:** MIDI channel 1 plays the upper manual, 2 the lower, 3 the pedals, all others the upper. The upper manual uses MIDI key numbers as codes, the lower manual 128–188, the pedals 192–216.
- **Pedals:** controller 11 moves the expression. The sustain pedal is the foot switch of the rotary speaker: each press through the middle changes between slow and fast, and moving the switch itself wins. The modulation wheel will move the rotary speed as soon as the interface has `MODULATION`.
- **Parameters:** 67, with permanent ids: 1–2 output, 10–31 drawbars, 40–43 percussion, 50–52 vibrato, 60–64 expression and wear, 65 motor, 66–67 preset keys, 70–75 rotary speaker, 100–123 the [[h-008-settings-to-experiment|settings]]. At their defaults the engine sounds as before (tested; drive is rounded to 27 %).
- **Automation:** everything on the console may be automated. Of the settings only those that glide or act on the next key. A test moves each such parameter under held notes and allows no step above a hundredth of the peak.
- **State and presets:** seven factory presets, written for this purpose. No Scala tunings: the gears fix the scale.
- **Hum and hiss** sound without a key, as in the original, so a host cannot put the plugin to sleep unless *Noise* is 0.
- **Editor** (cargo feature `editor`): drawbars that are pulled down with the pointer, the switches and the speaker on *Play*, the settings on *Edit*, three keyboards below. English and German; Chinese shows English until [[o-009-chinese-texts|O-009]]. The drawbars, the keyboards and the page layout are shared widgets in `crates/gui` (`drawbars`, `keyboards`, `panels`); the pipe organ could use the last two, too.
- **Checked in a window** with a registration that is not committed: both pages draw in the plugin's editor under X11.

**To register it:** `EditorState::default()`, `EditorState::publish(engine)` and `TonewheelEditor::new(state, notes, host)`. The plugin crate has the two organ crates as dev-dependencies already, because its catalogue test checks their texts; they become dependencies. The X11 test for the pipe organ expects silence before the first key, which this organ only gives with *Noise* at 0.

**Open:** the registration in plugin and app, the modulation wheel, the plugin gates, the review.

**Done when:** The organ plays from `Instruments.clap`, the VST3 and the standalone app, and all plugin gates pass.
