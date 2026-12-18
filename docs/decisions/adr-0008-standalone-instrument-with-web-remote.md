---
title: "ADR-0008 — A standalone instrument for PC and Raspberry Pi, controlled from a phone through a web UI; no mobile app"
---
# ADR-0008 — A standalone instrument for PC and Raspberry Pi, controlled from a phone through a web UI; no mobile app

**Status:** accepted (2026-12-15; "no mobile app" Nov 2026, egui web remote spike GO 2026-12-15)

**Context:** Besides running as a plugin in a DAW, the instruments should run on their own on a PC or a Raspberry Pi, played from a MIDI keyboard and adjusted from a phone. An Android (or iOS) app was considered and dropped: USB MIDI and low-latency audio exist on Android (android.media.midi, AAudio), but latency varies widely across devices and cannot be guaranteed, and a separate mobile app would be a second product to maintain. The DSP core itself would build for Android without trouble (pure Rust), so this is a choice about the product, not a technical limit. For the UI, Dioxus was weighed against egui ([[adr-0006-gui-with-egui|ADR-0006]]): Dioxus desktop renders in a system web view and owns its event loop, which makes embedding it in a host's plugin window fragile (especially on Linux, the maintainer's platform); its native renderer is not mature. Dioxus's **web** target runs in any browser, but it would be a second UI beside the egui editor. egui also builds for WebAssembly (eframe's web target), so the same editor can run in a phone's browser; its weak points there are touch, the on-screen keyboard for text fields, and accessibility, because egui draws everything onto one canvas.

**Decision:**

1. **No Android or iOS app.** A phone is a remote control, never the sound engine.
2. A **standalone instrument** (`crates/standalone`): the same DSP core as the plugin, with audio out through `cpal` (ALSA/PipeWire/JACK, CoreAudio, WASAPI) and MIDI in through `midir`, running headless on a PC or a Raspberry Pi.
3. It serves a **web UI over Wi-Fi**: a phone, tablet or laptop opens it in a browser; parameter changes travel both ways over a WebSocket. No install on the phone. Without a network (stage, rehearsal room) the Pi runs its own Wi-Fi hotspot.
4. **egui everywhere** (maintainer's decision, 2026-12-13; the window built in [[t-112-standalone-as-a-desktop-app|T-112]]): the standalone app's own window (where there is a screen) is the egui editor in an eframe window, and the web remote is the same egui editor built to WebAssembly, talking to the app over the WebSocket. The phone gets its own layout, built from the same widgets. A spike on a real phone confirms that touch is acceptable; if it does not feel native, a **Dioxus** web remote (or plain HTML/JS) is the fallback.
5. **Bluetooth only as Bluetooth LE MIDI** (a standard both phones and Linux/BlueZ speak) for playing and a few controllers; settings go through the web UI.
6. **One parameter description for every UI** (`crates/params`): ids, names, ranges, units, groups, which [[piano-13-real-time-implementation|recompute class]] a parameter belongs to. The CLAP plugin, the egui editor, the standalone engine and the web UI all derive from it; no UI holds logic.
7. The in-DAW editor stays **egui** (ADR-0006); point 4 makes it the only UI code base.

**Rejected alternative:** Dioxus for the in-DAW editor (web view embedding in host windows, event-loop ownership; same failure mode as Rune), and redoing the whole UI in Dioxus (about 12 000 lines of egui, with custom painter widgets, to rewrite, for no gain inside the DAW; egui already builds for the web). Dioxus for the web remote as the first choice (a second UI to keep in step; kept as the fallback of point 4). A native mobile app (latency variance, two more platforms to build and ship). Settings over a custom Bluetooth GATT protocol (needs an app on the phone; the web UI needs none).

**Note (2026-12-11):** [[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]] makes the standalone app one for all instruments.

**Note (2026-12-13):** the UI choice of point 4 changed from Dioxus web to egui web, with Dioxus as the fallback.

**Consequences:** One UI to maintain, if the spike passes; the editor must reach parameters only through an interface that can be served locally (plugin, standalone window) or remotely (a WebSocket client keeping a mirror of the values), not through the engine's shared atomics directly. The web remote downloads a few MB of WebAssembly plus fonts (the CJK font alone is 1.9 MB) over the Pi's Wi-Fi once, then from the browser cache. The standalone app adds a small web server and a control protocol to secure (local network only, no remote exposure; a pairing code before changes are accepted). The Raspberry Pi has far less CPU than a desktop: the piano needs **quality levels** (fewer partials, fewer sympathetic strings) and likely all four cores ([[problem-log|P-004]]). See [[standalone-and-remote-control|Standalone and remote control]].
