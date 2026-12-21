---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-095-physical-units-in-editor-and-model|T-095]] (2026-12-21): completed independent review of `718b637..3c57166` (by Gemini Neon) and fixed all 7 confirmed findings (F1–F7): replaced unrenderable `N/mmᵖ` (`U+1D56`) with `"N/mm^p"` and dropped `.00` on 4-digit treble `K_H`; made the *Felt stiffness* row match `HammerParams::voiced` to `< 1e-12` under Brightness, Contact, Hammer mass, and Felt exponent via exact `(p+1)/(p0+1)` power-law conversion with honest `INSTRUMENT`/`NOTE` scope tags; disabled live-inert hammer Note fields on v11 precomputed-pulse models (`reason.precomputed_pulse`); offloaded `C::GetPhysicalValues` to `spawn_blocking` and cached `ParsedModel` inside `ReadoutCache`; added FIFO sequence filtering and readout-only invalidation in `remote-ui`, `"Loading..."` while physical readouts are in flight, and `string_counts`-based D5 hovers in `note_popup`; added post-division finiteness guards, `estimated_b` fallback, and single-string/self-beat suppression. Fixes independently reviewed and rechecked by Codex (`gpt-6.2-sol`) and Claude (`opus`/`sonnet`); all gates green (`fmt`, `clippy`, `nextest`, `bundle`, `clap-validator` 38/38, `vst3-validator` 47/47, `gui-smoke-test.sh`).

## Next task

**Maintainer:** record per-design verdicts for the refreshed literature pianos (`2026-12-21-r2` MIT + `2026-12-21` hybrid, including `noises.wav`) in [[t096-literature-pianos|the evaluation page]]'s *Listening acceptance* table and close [[t-115-literature-pianos-listening-and-scores|T-115]].

**Triage the T-112 review** (`data/t112/REVIEW-from-claude.md`; #5 already done by T-095), then implement [[t-113-distribution-packages|T-113]].

**Read for that** — [[t-112-standalone-as-a-desktop-app|T-112]] (*Review and triage*) and `data/t112/REVIEW-from-claude.md`; for T-115: [[t-115-literature-pianos-listening-and-scores|T-115]] and [[t096-literature-pianos|the evaluation page]]'s *Listening clips*; for T-113: [[t-113-distribution-packages|T-113]] and the pages it names.

## Hints for the next session

- On the desktop the standalone is the Nix profile's `instruments` (update with `nix profile upgrade instruments`); push over SSH (`git push git@github.com:MathStruct/Instruments.git main`), the HTTPS remote has no credentials there.
- `t022_eval.jl objective` writes `<dataset>_<name>.*`, while committed runs are named `t022_<name>.*`: rename after a run (or fix the driver).
- The Pi 3 builds `instruments-standalone` with `--no-default-features` (ALSA only, no window, T-112 D3); the Linux archive with `--no-default-features --features window,pulseaudio,jack` (`xtask package`).
- `crates/plugin/tests/note_edits.rs` waits for the coefficient worker with fixed sleeps (now 300 ms); if it flakes again, poll instead.
- Try the interactive toolbox with `nix develop -c cargo run --release -p instruments-standalone -- --models-dir models/piano` (or `INSTRUMENTS_MODELS_DIR=models/piano` for the plugin); refresh desktop scorecard with `nix develop -c cargo xtask toolbox-bench --update-doc docs/evaluation/modelling-toolbox.md`.
- Build embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or `--web-dir target/web-remote` at runtime).
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator` and `vst3-validator`.
- Live hardware/DAW checks pending with the maintainer: T-115 (`2026-12-21-r2` MIT + `2026-12-21` hybrid); T-095 physical units editor; T-112 window + *Setup*; T-111 live MIDI re-record; T-079 *Room engine*; T-107 Models/A-B/telemetry; T-110 VST3 DAW; T-109/T-108 bass listening; T-027 phone + Pi web remote; listening packs T-094, T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
