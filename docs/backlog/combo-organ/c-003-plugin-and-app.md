---
title: "C-003 — The combo organs in the plugin and the app"
---
# C-003 — The combo organs in the plugin and the app

**Status:** in progress (the crate side is built, review pending) · **Scope:** rust, plugin, standalone · **Depends on:** [[t-122-engine-structure-before-new-kinds|T-122]], [[t-123-events-for-the-next-instruments|T-123]], C-002

**What:** Implement `Instrument` and `Engine` for both models, together with [[h-005-plugin-and-app|H-005]], whose rules for names and notices hold here too. Drawbars and tabs become parameters. The tone controls redraw the circuit and need a glide before they can be automated.

**Built (2026-12-24), in `crates/combo-organ`:** two instruments, `DrawbarCombo` and `TabCombo`, called *Drawbar Combo Organ* and *Tab Combo Organ*. Both are `Combo<K>`, a thin layer over `ComboOrgan`. As for H-005, the interface rests on the *proposed* ADR-0011.

- **Keys:** MIDI 48–96 play the manual on every channel; 36–47 play the tab organ's bass section, which so lies directly below the manual.
- **Pedals:** controller 11 is the volume pedal. The other pedals do nothing: the originals have none.
- **Parameters:** what the two organs have in common has the same id: 1–2 output, 10–15 drawbars, 30–32 vibrato, 35–39 pedal, knee lever and tone, 40–42 reverberation, 50–55 amplifier, 60–73 tabs, 100–111 settings.
- **Glides:** tone controls, reverb depth and the amplifier's five controls now glide with 20 ms. Every 16 samples, counted from the start and not from the block, the circuit is redrawn. A test moves each control that may be automated under a held note and allows no step above a hundredth of the peak. Tabs and drawbars are switches in the originals and here.
- **State and presets:** five and six factory presets, written for this purpose.

- **Editor** (cargo feature `editor`): drawbars or tabs, vibrato, reverberation and amplifier on *Play*, the settings on *Edit*, one keyboard below. Texts and widgets as in H-005; both organs drew in the plugin's editor under X11 with a registration that is not committed.

The modulation wheel switches the vibrato on in its upper half; the originals have no wheel.

**Sample rates:** 1 kHz to 1.5 MHz, because the validators try 1 kHz to 1.23 MHz. Below 22.05 kHz the engine runs at a multiple and the mean goes out (`instruments_dsp::low_rate`).

**Validators:** with the uncommitted registration of the three organs, `clap-validator` passed 162 checks and skipped 30, `vst3-validator` passed 235; none failed (2026-12-24). Of the tests of plugin and app only `factory_preset_loads_through_clap_and_matches_state_load` failed: it expects two plugins in the bundle, there are five.

**To register them:** `EditorState::default()`, `EditorState::publish(engine)` and `ComboEditor::<Drawbars>::new(state, notes, host)`, likewise with `Tabs`; the instruments are `DrawbarCombo` and `TabCombo`.

**Open:** the registration in plugin and app ([[t-133-assemble-the-instruments|T-133]]), the plugin gates, the review.

**Done when:** Both organs play from `Instruments.clap`, the VST3 and the standalone app, and all plugin gates pass.
