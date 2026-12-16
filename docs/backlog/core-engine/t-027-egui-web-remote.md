---
title: "T-027 — The egui editor as web remote for the standalone app, over a WebSocket"
---
# T-027 — The egui editor as web remote for the standalone app, over a WebSocket

**Status:** done (2026-12-15; phone + Pi live acceptance pending) · **Scope:** rust, web · **Depends on:** T-026

**Read for that:** [[adr-0008-standalone-instrument-with-web-remote|ADR-0008]] (point 4), [[standalone-and-remote-control|Standalone and remote control]], [[adr-0006-gui-with-egui|ADR-0006]], `crates/gui/src/lib.rs` (`EditorHost`, `InstrumentEditor`)

**What:** egui is the UI everywhere (ADR-0008, 2026-12-13). In two steps:

1. **Spike (go/no-go) — done (GO, 2026-12-15):** build the current piano editor for the browser (eframe web target, WebAssembly), with parameters held locally and no engine, and try it on a real phone (Android Chrome, iOS Safari): dragging sliders and the keyboard, scrolling, pinch-zoom, a text field with the on-screen keyboard, high-DPI sharpness, the size of the download. Record the findings on this page. If touch does not feel acceptable, the fallback is a Dioxus web remote with only the controls needed on stage (ADR-0008 point 4).
2. **Build — done (2026-12-15):** a parameter interface for the editor (`ParamAccess` in `crates/gui`, `PianoBackend` in `crates/piano`) served either locally (`ParamStore` / `SharedParams` in plugin and standalone window) or by a WebSocket client mirror (`crates/remote-ui`, `crates/remote-protocol`). `instruments-standalone` serves the pre-gzipped, content-hashed WebAssembly bundle (embedded via `INSTRUMENTS_WEB_DIR` or loaded from `--web-dir`), lazy-loaded CJK font, and `/ws` with local-network + CSWSH Origin guards and pairing code auth; phone layout (`WidthClass::Phone`, `< 480 pt`) built from the same widgets.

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

## Follow-up: automatic start and port (2026-12-16)

`--web auto|on|off` (file: `[web] enabled`, left out = auto). Auto starts the server when the session is headless: over SSH (`SSH_CONNECTION`, `SSH_TTY`), or on Linux and the BSDs without `DISPLAY` and `WAYLAND_DISPLAY`. `--port N` replaces the port of the bind address in any order with `--web-bind`; a web option on the command line turns auto on. A taken port names `--port` in its message. A Windows service or macOS daemon is not recognised as headless: use `--web on` there. Codex review (2 findings): `--web auto --port N` did not start the server (fixed, test first); services on Windows and macOS (documented).

## Step 2 build & review summary (2026-12-15)

- **Editor decoupling & phone layout:** `crates/gui` adds `ParamAccess` (implemented for `ParamStore`), `WidthClass::Phone` (`< 480 pt`, leaving `480..700` `Narrow` and desktop layouts unchanged), stacked phone control rows from the same `slider::show` / `DragValue` / `ComboBox` widgets, and opt-in `embedded-cjk-font` default feature with runtime `i18n::install_cjk_font`. `crates/piano` adds `PianoBackend` (implemented for `SharedParams`) and `EditorState::publish_remote` / `set_undamped`, removing all direct `SharedParams` / `ParamCell` access from `PianoEditor`, `inspector`, and `tunings`.
- **Protocol & standalone server:** `crates/remote-protocol` defines versioned JSON `ClientMessage` / `ServerMessage` (`PROTOCOL_VERSION = 1`, `MAX_MESSAGE_BYTES = 262_144`). `crates/standalone` adds a lock-free `RemoteTelemetry` + `HOST_CHANGED` sync path in `Player::render_into` (verified 0-alloc via `assert_no_alloc`), CLI/TOML `[web]` settings (`--web`, `--web-bind`, `--web-dir`, `--pairing-code`), and an `axum` HTTP + `/ws` server (`src/web.rs`, `src/web/{auth,assets}.rs`) with loopback/RFC1918/link-local/ULA peer IP filtering, same-origin `Origin` check, 6-digit CSPRNG pairing code (`0600` persisted in `$XDG_CONFIG_HOME/instruments/pairing-code`), constant-time verification, per-IP rate limiting (5 failures / 30 s), strict read-only enforcement before pairing, MIDI CC -> WebSocket broadcast, per-connection MIDI note ownership with disconnect cleanup, and pre-gzipped content-hashed `immutable` assets + lazy CJK font endpoint.
- **Browser remote & size:** `crates/remote-ui` (`instruments-remote-ui`, built via `scripts/build-web-remote.sh` with `[profile.wasm-release]` `opt-level = "z"` + `wasm-opt -Oz`, zero warnings) excludes the 1.9 MB CJK font and fetches it lazily when Chinese is selected.
  - `index.html`: 1,936 B raw / 899 B gzip (`Cache-Control: no-cache`)
  - `assets/remote.<hash>.js`: 80,099 B raw / 12,024 B gzip (`immutable`)
  - `assets/remote.<hash>.wasm`: 5,421,504 B raw / 1,732,873 B gzip (`immutable`)
  - **Total initial load:** **5,503,539 B raw / 1,745,796 B gzip** (**41% smaller** than the 2.95 MB gzip step-1 spike; 0 B on cached repeat visits).
- **Independent cross-family review (GLM-5.3) triage:** 0 High findings; RT audio-thread safety, pairing auth gate, CSWSH/IP guards, path traversal, and input validation verified sound. All 6 GLM findings (M1 per-IP rate limiter + preserve `localStorage` code on lockout; L1 post-gesture server/mirror resync; L2 256 KiB frame cap for max string edits; L3 move `serde_json` to dev-deps; L4 release held keys when viewport shrinks below 480 pt; L5 treat `NoteOn { velocity: 0 }` as release) and 5 audit items (broadcast lag resync, model string-count validation, random temp filename, remove `strip` in `wasm-release`, visible pairing digits & no-tofu Chinese label) fixed with regression tests.
- **Gates:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo deny check bans licenses sources`, full `cargo nextest run`, `INSTRUMENTS_WEB_DIR=target/web-remote cargo nextest run -p instruments-standalone --test web_remote` (13/13 over real loopback TCP), `cargo xtask bundle --release` + `clap-validator` (38 passed, 0 failed), `nix develop .#gui-test -c scripts/gui-smoke-test.sh` (1/1), and `julia --project=training -e 'using Pkg; Pkg.test()'` (30,217/30,217) all green. Live phone + Pi acceptance remains with the maintainer.
