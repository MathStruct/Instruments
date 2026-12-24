---
title: "H-008 — Settings to experiment with"
---
# H-008 — Settings to experiment with

**Status:** in progress: built and tested (2026-12-23), independent review pending ([[h-003-review-and-listening|H-003]]) · **Scope:** rust, dsp · **Depends on:** H-002

**What:** At the maintainer's request everything uncertain in the organ can be changed by the player. `Event::Set(Setting, value)` in `crates/tonewheel-organ/src/settings.rs`; each setting has a stable name, a range and a default.

| Settings | What they change |
| --- | --- |
| `tone`, `preamp-source` | the preamplifier's tone control, and what feeds it: lower is brighter ([[hammond-organ-08-preamp-expression-and-overdrive\|08]]) |
| `wheel-scatter`, `old-capacitors`, `second-harmonic`, `third-harmonic`, `pedal-harmonic`, `wobble` | the wheels |
| `taper`, `bus-load`, `contact-spread`, `bounce`, `rebound` | busbars and key contacts |
| `percussion-level`, `percussion-length`, `percussion-duck` | percussion |
| `valve-bias`, `sag` | the amplifiers |
| `directivity`, `rotor-radius`, `rotor-inertia`, `walls` | the Leslie |

Leakage (`Age`), click, hum, drive, microphones and balance were events before.

**Rules:** Most settings are factors, 1 is the value in `model.rs`. At the defaults the output is that of an organ without settings, bit for bit. Values outside the range are clamped. `tone`, `percussion-level` and `percussion-duck` glide; the others take effect at once and can click under a held chord. The key's contact settings act from the next key on. `reset` keeps the settings.

**Try it now:** `cargo run --release -p instruments-tonewheel-organ --example render -- target/tonewheel-organ tone=0.5 bounce=2`; `-- list` prints names, ranges and defaults. In the plugin they arrive with [[h-005-plugin-and-app|H-005]], which decides which of them get a control in the editor.

**Checked:** each setting changes the sound; both ends of every range, and all together, stay finite at 22.05–192 kHz, do not allocate and do not depend on the block size.

**Done when:** H-003 has reviewed it.
