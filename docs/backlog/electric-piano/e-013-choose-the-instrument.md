---
title: "E-013 — The Electric Piano in the plugin, the standalone app and the web remote"
---
# E-013 — The Electric Piano in the plugin, the standalone app and the web remote

**Status:** in progress: built (2026-12-26); a DAW check, listening and a second reviewing family open · **Scope:** rust, plugin, standalone, gui, epiano · **Depends on:** [[e-011-bar-pickup-engine|E-011]], T-122

**Read for that:** [[spec-006-electric-pianos|Spec 006]], [[t-133-assemble-the-instruments|T-133]], [[t-071-one-plugin-for-all-instruments|T-071]] (D2), [[t-107-model-selector-and-comparison-toolbox|T-107]], [[t-118-notes-across-engine-swaps|T-118]].

**What:** Choosing among instruments exists since [[t-133-assemble-the-instruments|T-133]]: one CLAP or VST3 plugin per instrument in the one bundle, `--instrument ID` in the app, one view per instrument on the remote. What is left is to put the *Electric Piano* there: the engine of E-011 as an `Instrument`, with volume, tuning and the choice between Tine Piano and Reed Piano. The *Electric Clavichord* follows with [[e-012-clavinet-engine|E-012]].

**Done when:** It plays in both plugin formats, the app and the remote; the model changes while it plays, without hanging notes; state and presets survive save and reload; `clap-validator`, `vst3-validator` and the GUI smoke test pass; a DAW check by the maintainer is listed.

## Outcome (2026-12-26)

Plugin *Instruments Electric Piano* (`org.mathstruct.instruments.electric-piano`), `instruments-standalone --instrument electric-piano`, and a view on the web remote. Code: `crates/electric-piano/src/{instrument,editor,params,model,presets}.rs`.

- **One instrument, two models** (Spec 006; three since 2026-12-27, see below). Both published models were compiled in and appeared in the list of models as *Tine Piano* (the default) and *Reed Piano*; the A/B button at the top switches between them. Model files in the user's folder `Instruments/models/electric-piano` appear below them. The piano's `ModelManager` does the work: the new engine is built off the audio thread and fades in; what sounded ends, and pedal, gain and tuning go over.
- **Parameters:** 1 *Gain* (−60 to +6 dB) and 2 *A4* (415 to 466 Hz; a sounding note moves along). The other controls are [[e-014-parameters-editor-and-presets|E-014]].
- **Keys:** those of the model, E1–E7 or A1–C7. The keyboard in the editor and on the remote changes with the model; for the remote, an entry in the list of models carries its key range (an optional field, so the protocol's version stays).
- **State:** projects and preset files of the user's keep the model with its version. The factory preset *Default* leaves the model alone, as all of the piano's do.
- **Engine:** a key can be choked, and a note-on without velocity is a note-off. Below 22.05 kHz it runs at a multiple of the rate, as the organs do.
- **Models built in** now keep the order that their instrument gives them; before, the list was sorted by name and the first one served as the replacement for a missing model.

**Since 2026-12-27** three models are built in: *Bright Tine Piano* (the default, before *Tine Piano*), *Warm Tine Piano* ([[e-016-fit-the-rhodes|E-016]]) and *Reed Piano*. The factory presets *Bright Tine Piano* and *Warm Tine Piano* bring their model; an instrument says with `FACTORY_PRESETS_CHOOSE_MODEL` that its factory presets may. A preset names the exact version, so a new version of a model needs the new version in its preset (a test checks it). Reviewed by one other model family (Codex): four findings, all fixed. A test of the remote switched to the wrong model, the credits lacked the links, and two pages were out of date.

**Level:** a chord of ten notes at velocity 100 peaks at 0.46 (Tine Piano) and 0.25 (Reed Piano) of full scale at 0 dB. The two are not matched in loudness.

**Not there yet:** Scala files and MTS-ESP, the quality levels (the engine always runs at *High*; the app refuses `--quality` for this instrument), amplifier and tremolo. The soft pedal does nothing, as on the instruments.

**Review.** One other model family (Codex, gpt-6.2-sol): four findings, all fixed with tests. A key held on the remote stayed down when the model that came lacks it; the first notes after a switch could be refused, since the new key range was published after the engine; the reported delay was one sample too long at some rates below 22 kHz; a test of the choke could not fail. The recheck was clean. **A second family has not reviewed it**, which the project asks for before `main`.

**Checked:** all Rust (1447) and Julia (176,636) tests, `clap-validator` 193 passed, 0 failed, 36 skipped, `vst3-validator` 282 passed, 0 failed, the GUI smoke test for the plugin's editor and the app's window, and the build of the web remote. Not checked: a real DAW, a phone, sound by ear, the Raspberry Pi 3.

**For the maintainer:** load *Instruments Electric Piano* in a DAW (CLAP and VST3), switch the model while holding the pedal, save and reopen the project, and listen: *Bright Tine Piano* and *Reed Piano* come from published values, *Warm Tine Piano* is fitted to recordings.
