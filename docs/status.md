---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-115-literature-pianos-listening-and-scores|T-115]] (2026-12-19), items 1 and 3: listening clips of the five literature pianos (`t096_literature_piano.jl listen` → `data/t115/`, dead spots listed to hear first) and the hybrid's T-022/T-066 scores against Salamander/MAESTRO next to `salamander-c5-physical` (worse on every summary metric, most in the bass). Both on [[t096-literature-pianos|the evaluation page]]. Gates green. The desktop now has `data/salamander` and `data/maestro` (+ `data/t048/midi`).

## Next task

**Maintainer:** listen to `data/t115/<design>/{notes,chord,phrase}.wav` and give a verdict per design; record it in the evaluation page's *Listening acceptance* table, findings as new tasks, then close T-115.

**Triage the T-095 review** (Mistral, on the maintainer's other machine; brief = the review section of the request: defects only, diff `git diff 718b637 3c57166`): a failing test per finding, fix, record the triage on T-095's page, scorecard rows. Then the interactive check of the new rows with the maintainer.

Still waiting: triage of the T-112 review (`data/t112/REVIEW-from-claude.md`; its #5, bump `PROTOCOL_VERSION`, is done by T-095's 3 → 4), then [[t-114-golden-parity-without-culling|T-114]] and [[t-113-distribution-packages|T-113]].

**Read for that** — T-115's page and the evaluation page's *Listening clips*; for T-095: its *Design* and *Implementation*, the review file.

## Hints for the next session

- On the desktop the standalone is the Nix profile's `instruments` (update with `nix profile upgrade instruments`); push over SSH (`git push git@github.com:MathStruct/Instruments.git main`), the HTTPS remote has no credentials there.
- `t022_eval.jl objective` writes `<dataset>_<name>.*`, but the committed runs are named `t022_<name>.*`: rename after a run (or fix the driver).
- Push over SSH: the HTTPS token has no `workflow` scope (rejects commits touching `.github/workflows`), and GitHub redirects the repository to `MathStruct/Instruments`.
- The Pi 3 builds `instruments-standalone` with `--no-default-features` (ALSA only, no window, T-112 D3); the Linux archive with `--no-default-features --features window,pulseaudio,jack` (`xtask package`).
- `crates/plugin/tests/note_edits.rs` waits for the coefficient worker with fixed sleeps (now 300 ms); if it flakes again, poll instead.
- Try the interactive toolbox with `nix develop -c cargo run --release -p instruments-standalone -- --models-dir models/piano` (or set `INSTRUMENTS_MODELS_DIR=models/piano` for the plugin); refresh the living desktop scorecard with `nix develop -c cargo xtask toolbox-bench --update-doc docs/evaluation/modelling-toolbox.md`.
- Build the embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or pass `--web-dir target/web-remote` at runtime). The window needs no web build.
- Cross-build standalone for Pi 3 inside `nix develop` with `INSTRUMENTS_WEB_DIR=target/web-remote` + `PKG_CONFIG_ALLOW_CROSS=1` + `PKG_CONFIG_LIBDIR`/`PKG_CONFIG_PATH` pointing at a temp `alsa.pc` + Pi's `libasound.so.2`, then `cargo-zigbuild build --release --no-default-features --target aarch64-unknown-linux-gnu.2.38 -p instruments-standalone`.
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator validate target/bundled/Instruments.clap` and `vst3-validator target/bundled/Instruments.vst3`.
- Live hardware/DAW checks pending with the maintainer: T-112 window + *Setup* on the desktop and phone; T-111 re-record the live MIDI performance (scratching gone?); T-079 *Room engine* in a DAW; T-107 interactive Models/A-B/telemetry check; T-110 VST3 DAW check; T-109 and T-108 bass listening; T-027 phone + Pi web remote acceptance; listening packs T-094, T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
