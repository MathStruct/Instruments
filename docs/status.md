---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-079-ssm-reverb|T-079]] **SSM room** (2026-12-17): `SsmRoom` in `crates/dsp`, in the standalone as `--room ssm` and in the plugin as *Room engine* (id 33, Convolution by default, live switching with a ringing tail). Timed on the Pi 3: 2.4 µs/sample with a 0.40–0.44 ms peak, against 3.4–4.2 µs and 2.6–2.7 ms for the convolutions. The Pi's default stays off, because the piano alone misses the deadline at Medium on one thread (§10).

## Next task

The maintainer selects the next proposed piano task, e.g. [[t-096-piano-from-published-physical-measurements|T-096]] (MIT-licensed physical piano), [[t-109-missing-string-energy|T-109]] (missing string energy), or one of [[t-097-spectral-modelling-piano|T-097]]–[[t-106-neural-latent-codec-piano|T-106]].

**Read for that** — [[backlog|Backlog]] and the chosen task's page; [[modelling-toolbox|modelling-toolbox.md]] for how the existing models compare.

## Hints for the next session

- Try the interactive toolbox with `nix develop -c cargo run --release -p instruments-standalone -- --models-dir models/piano` (or set `INSTRUMENTS_MODELS_DIR=models/piano` for the plugin); refresh the living desktop scorecard with `nix develop -c cargo xtask toolbox-bench --update-doc docs/evaluation/modelling-toolbox.md`.
- Build the embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or pass `--web-dir target/web-remote` at runtime).
- Cross-build standalone for Pi 3 inside `nix develop` with `INSTRUMENTS_WEB_DIR=target/web-remote` + `PKG_CONFIG_ALLOW_CROSS=1` + `PKG_CONFIG_LIBDIR`/`PKG_CONFIG_PATH` pointing at a temp `alsa.pc` + Pi's `libasound.so.2`, then `cargo-zigbuild build --release --target aarch64-unknown-linux-gnu.2.38 -p instruments-standalone`.
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator validate target/bundled/Instruments.clap` and `vst3-validator target/bundled/Instruments.vst3`.
- Live hardware/DAW checks pending with the maintainer: T-079 *Room engine* in a DAW; T-107 interactive Models/A-B/telemetry check; T-110 VST3 DAW check; T-108 bass listening; T-027 phone + Pi web remote acceptance; listening packs T-094, T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
