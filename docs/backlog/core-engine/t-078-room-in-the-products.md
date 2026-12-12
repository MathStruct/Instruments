---
title: "T-078 — The room reverb in the demos, the plugin and the standalone app"
---
# T-078 — The room reverb in the demos, the plugin and the standalone app

**Status:** in progress (parts A and B done; C open) · **Scope:** rust, dsp, plugin, standalone · **Depends on:** [[t-076-room-response|T-076]]; parts B and C on [[t-017-partitioned-convolution|T-017]]

**Read for that:** [[t-076-room-response|T-076]] (*Design*, *Result*), [[t-029-quality-levels-and-cost-settings|T-029]] (quality levels), [[t-040-demo-renders|T-040]], [[t-026-standalone-app|T-026]], [[plugin-formats|Plugin formats]].

**What:** Put the T-076 room (`instruments_dsp::room`) behind the instruments, with the maintainer's defaults (2026-12-12):

- **A. Listening renders, best quality.** The demo renders ([[t-040-demo-renders|T-040]]) also get a version through the room in its best configuration (T-076's selected one: third-order images, octave walls, full late tail), rendered offline, so cost does not matter. The dry renders stay the reference for model changes; the room versions sit beside them on the `listening` branch. The offline renderer uses FFT overlap-add.
- **B. Plugin: reverb off by default.** A room on/off parameter plus wet level, default **off**; with it off the plugin's output, latency and cost are unchanged (no 24-sample latency). Turned on, it runs through T-017's convolver at the plugin's quality level (Ultra in offline bounce).
- **C. Standalone: on by default, a compromise between latency and quality.** Default room quality chosen from measurements on T-017's convolver: no added latency beyond the microphone stage's 24 samples, and a callback cost that leaves the piano its budget at 128 frames (the T-029 Medium target), e.g. second-order broadband early part plus a late tail truncated at −60 dB. The exact preset is decided from the numbers, recorded here.
- The shipped models already contain the Salamander room ([[t-077-microphone-model|T-077]], *Embedded microphone colour*); the room adds a second one. Say so in the parameter's tooltip and the demo listing.

**Done when:** A: room versions of all demo pieces published with a line in `demos/CHANGES.md`, level-matched to the dry ones. B: parameter default off; with it off, renders bit-identical to before and `clap-validator` passes; with it on, Julia/Rust parity and no audio-thread allocation. C: the default preset's latency and peak callback time measured on the reference machine and the Pi 3 (T-055), recorded with the choice.

## Part A implementation

`cargo xtask render-demos` writes the dry renders and a set of room versions in `room/`. The demo embeds the 48 kHz placement A export from `t076_room.jl rust-setup`, read by `instruments_dsp::room::RoomSetup::parse`. The stereo wet impulse sums the octave reflections and full late response in the 24-sample gauge. The wet level follows the fit (multiplier 1.0), fed by the stereo average. The piano's stereo direct sound is delayed by 24 samples.

The room versions extend the release by 113,251 frames and apply the existing fade at the end of that extension. Their stereo RMS is matched to the corresponding dry render before the −1 dBFS peak cap. All eight dry WAVs match their pre-change SHA-256 digests. The local verification is recorded in `scratch/t078/REPORT.md`.

**Review (GLM-5.3).** F1, "`rust-setup` does not write the reference distance the demo requires": false — the command appends it after `write_rust_setup` (`t076_room.jl`, the `rust-setup` branch); the reviewer probed the function alone. The parser's comment said older exports omit it; corrected (the extension golden file's setups omit it). F2, a corrupted image line short by one coefficient can bind the trailing $r_0$ as a coefficient (whitespace tokens): right, accepted as a note — the writer always writes complete lines.

## Part B design (2026-12-12)

- **D1. No added latency.** The plugin reports no latency and has no latency extension, and switching the room on must not change that or require a host restart. The wet kernel is the demo's: octave reflections plus the late tail, without the microphone's direct path, so the dry piano passes through unchanged. The kernel is in the microphone's 24-sample gauge. The plugin uses it **shifted 24 samples earlier**. That is exact because its first 24 taps are zero for the selected room. The first nonzero tap is at 154, 168, 335 and 670 samples at 44.1, 48, 96 and 192 kHz. Dry and wet keep the demo's relative timing. Building the room fails, and leaves it unavailable, if a future setup has nonzero taps there.
- **D2. Signal.** The input is the mono sum $(L+R)/2$ of the engine's output after gain, fade and upsampling, as in the demo. The output is dry $+\, g \cdot$ wet on both channels.
- **D3. Place.** `PianoEngine` renders the room after `render_using`'s chunk loop, inside the timed region, so the adaptive quality sees its cost. The standalone app gets it too, because it uses the same engine (part C).
- **D4. Kernel.** At activation (main thread), the kernel is computed at the host rate from the embedded setup with `OctaveReflections::compute` and `LateResponse::compute_at_distance`. This takes 65 ms at 44.1 kHz and 280 ms at 192 kHz. `instruments_convolution::Convolver<2>` with `Partitioning::default()` is prepared there. The setup file moves to `crates/dsp/data/room-t076.txt`, and the demos include it from there.
- **D5. Parameters.** *Room* (id 31, Off/On, default **Off**) and *Room level* (id 32, dB, −24 to +12, default 0 = the fitted wet level) sit in a new group *Room* on the Play tab. Both are automatable and applied per block like the noise amounts. Old states and presets load with the room off. A parameter tooltip (new, optional per parameter) says that the models already carry the Salamander hall's colour and that the room adds a second one.
- **D6. Switching.** Switching on resets the convolver on the audio thread, with no allocation, and ramps the wet gain linearly from 0 over 20 ms. Switching off ramps it to 0 over 20 ms, after which the convolver is no longer fed. Level changes are smoothed like *Gain*. A room that is on at activation starts at its level without a ramp. With the room off and its ramp finished, the room code does no work, so the output is bit-identical to the engine without it.
- **D7. Activity.** With the room on, the engine stays active until the kernel length has passed since the last nonzero room input. The plugin then sleeps as before. Once the switch-off ramp has finished, the remaining tail no longer counts, because the convolver is not fed and the wet gain is 0. `reset` and *All notes off* also reset the room.
- **D8. Quality levels.** For now there is one room configuration, the full selected room, at every quality level and in offline bounce. T-017 measured its peak on the desktop at 0.059 ms of the 2.67 ms budget at 128 frames. Reduced room presets per level come with part C's Pi 3 measurements.

## Part B implementation

`crates/piano/src/dsp/room.rs` holds the room: the shifted kernel in an `instruments_convolution::Convolver<2>`, a mono scratch, the switch ramp, the level smoothing and the tail counter. `PianoEngine::activate` builds it at the host rate (`RoomSetup::octave_wet_kernel`, setup in `crates/dsp/data/room-t076.txt` as `instruments_dsp::room::SELECTED_SETUP`). A rate at or below 11.3 kHz, which the octave model rejects, leaves the room unavailable and logs once. Parameter help is new and optional: `ParamTable::with_help` keyed by id, shown on the control's label. Only *Room* carries help.

Switching on again during the off ramp turns the ramp around from the current blend without resetting the convolver. Its history is intact, because it is fed until the ramp ends.

Measured (release, Ryzen 7 7800X3D, 48 kHz, 128-frame callbacks, full kernel): the room averages **109.8 ns/sample** with a **0.062 ms** peak callback. The callback that switches it on peaks at **0.025 ms** for the room including the reset, and **0.074 ms** for the whole engine with a note sounding (`cargo test --release -p instruments-piano --lib room_cost -- --ignored --nocapture`).

Gates: fmt, clippy, `cargo nextest run` (738 passed, 3 skipped), Julia tests (22,003 passed), the release bundle with `clap-validator` (38 passed, 6 skipped, 0 failed), and the GUI smoke test.

**Review (GLM-5.3).** No defects. Three probes: a fuzz of 400 switching scenarios against an independent reference, the room at rates from 4 to 384 kHz, and the real kernel end to end. F1, the room is silently unavailable at host rates ≤ 11.3 kHz: right, accepted as designed (D1). F2, `Processor::prepare` and `prepare_with_settings` leave the room absent until the next `activate`: right, latent. No production path calls them; both the plugin and the standalone activate. F3, the failure is logged once per process: kept. F4, the engine sleeps when the off ramp ends rather than a kernel length later: right, intended; D7 now says so. F5, the cost measurement is an ignored test: kept as a manual measurement.
