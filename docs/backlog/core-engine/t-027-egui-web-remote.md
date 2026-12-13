---
title: "T-027 — The egui editor as web remote for the standalone app, over a WebSocket"
---
# T-027 — The egui editor as web remote for the standalone app, over a WebSocket

**Status:** open · **Scope:** rust, web · **Depends on:** T-026

**Read for that:** [[adr-0008-standalone-instrument-with-web-remote|ADR-0008]] (point 4), [[standalone-and-remote-control|Standalone and remote control]], [[adr-0006-gui-with-egui|ADR-0006]], `crates/gui/src/lib.rs` (`EditorHost`, `InstrumentEditor`)

**What:** egui is the UI everywhere (ADR-0008, 2026-12-13). In two steps:

1. **Spike (go/no-go):** build the current piano editor for the browser (eframe web target, WebAssembly), with parameters held locally and no engine, and try it on a real phone (Android Chrome, iOS Safari): dragging sliders and the keyboard, scrolling, pinch-zoom, a text field with the on-screen keyboard, high-DPI sharpness, the size of the download. Record the findings on this page. If touch does not feel acceptable, the fallback is a Dioxus web remote with only the controls needed on stage (ADR-0008 point 4).
2. **Build:** a parameter interface for the editor that is served either locally (plugin, standalone window) or by a WebSocket client that keeps a mirror of the values; today the piano editor reads the engine's shared atomics directly (`crates/piano/src/editor*`), which a browser cannot. The standalone app serves the WebAssembly bundle and `/ws` (protocol and pairing code: [[standalone-and-remote-control|Standalone and remote control]]); a phone layout built from the same widgets.

**Done when:** spike — findings and the go/no-go decision on this page; build — a phone on the same network changes a parameter and hears it, a MIDI CC change shows up on the phone, a client without the pairing code cannot change anything; gates green, including a test of the protocol round trip.
