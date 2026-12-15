---
title: "T-027 — The egui editor as web remote for the standalone app, over a WebSocket"
---
# T-027 — The egui editor as web remote for the standalone app, over a WebSocket

**Status:** in progress (step 1 spike: **go**, 2026-12-15; step 2 next) · **Scope:** rust, web · **Depends on:** T-026

**Read for that:** [[adr-0008-standalone-instrument-with-web-remote|ADR-0008]] (point 4), [[standalone-and-remote-control|Standalone and remote control]], [[adr-0006-gui-with-egui|ADR-0006]], `crates/gui/src/lib.rs` (`EditorHost`, `InstrumentEditor`)

**What:** egui is the UI everywhere (ADR-0008, 2026-12-13). In two steps:

1. **Spike (go/no-go) — done (GO, 2026-12-15):** build the current piano editor for the browser (eframe web target, WebAssembly), with parameters held locally and no engine, and try it on a real phone (Android Chrome, iOS Safari): dragging sliders and the keyboard, scrolling, pinch-zoom, a text field with the on-screen keyboard, high-DPI sharpness, the size of the download. Record the findings on this page. If touch does not feel acceptable, the fallback is a Dioxus web remote with only the controls needed on stage (ADR-0008 point 4).
2. **Build:** a parameter interface for the editor that is served either locally (plugin, standalone window) or by a WebSocket client that keeps a mirror of the values; today the piano editor reads the engine's shared atomics directly (`crates/piano/src/editor*`), which a browser cannot. The standalone app serves the WebAssembly bundle and `/ws` (protocol and pairing code: [[standalone-and-remote-control|Standalone and remote control]]); a phone layout built from the same widgets.

**Done when:** spike — findings and the go/no-go decision on this page (done); build — a phone on the same network changes a parameter and hears it, a MIDI CC change shows up on the phone, a client without the pairing code cannot change anything; gates green, including a test of the protocol round trip.

## Step 1 spike findings (2026-12-15 — GO)

- **Spike:** `spikes/web-remote` (`web-remote-spike`, `eframe 0.37` + `glow`, `wasm32-unknown-unknown`) built with `scripts/build-web-spike.sh` (`wasm-bindgen 0.2.130` + `wasm-opt -O3` from `flake.nix`), rendering the real `PianoEditor` (`EditorState::new_local` / `PianoEditor::new_local`) on local `SharedParams` and `EditorNotes` with no engine and no `model.safetensors`.
- **Download size (served from Pi 3 over plain HTTP with `Content-Encoding: gzip` and `application/wasm`):**
  - `index.html`: 1.9 KB raw / 872 B gzip (0.014 s over Pi 3 Wi-Fi)
  - `web_remote_spike.js`: 77.1 KB raw / 11.8 KB gzip (0.009 s)
  - `web_remote_spike_bg.wasm`: 6.03 MB raw / 2.94 MB gzip (0.947 s)
  - **Total:** **6.11 MB raw / 2.95 MB gzip** (0.97 s wire transfer over Pi 3 Wi-Fi). Verified: includes the 1.9 MB `InstrumentsKaiSC-Subset.ttf` CJK font; excludes the 3.3 MB `model.safetensors`.
- **Phone test verdict (maintainer, real phone): GO.** Sliders, 88-key keyboard, scrolling, pinch-zoom, text input / on-screen keyboard, and high-DPI sharpness all work acceptably; the Dioxus fallback is not needed.
- **Load-time finding for Step 2:** initial startup feels noticeably slow on a phone (downloading ~2.95 MB gzip + compiling 6.03 MB WASM + parsing the 1.9 MB embedded CJK font on startup). Step 2 should address this with:
  1. content-hashed assets served with immutable `Cache-Control` headers so repeat visits load from browser cache without re-downloading;
  2. a size-optimised WASM profile (`opt-level = "z"` / `wasm-opt -Oz`);
  3. loading the 1.9 MB CJK font lazily on demand when Chinese is selected rather than baking it into the initial `.wasm`.
- **Browser/touch pitfall caught & fixed in the spike:** `eframe 0.37` emits `TouchPhase::Cancel` on `touchcancel` without a matching `PointerButton { pressed: false }`, which would leave a piano key stuck held; fixed in `crates/piano/src/editor/keyboard.rs` with a latched `pointer_cancelled` guard (with regression test in `spikes/web-remote/src/tests.rs`). Also wired `multi_touch().zoom_delta` to `ctx.set_zoom_factor` (since `eframe` prevents native browser pinch-zoom on the canvas).
