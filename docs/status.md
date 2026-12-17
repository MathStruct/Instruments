---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-079-ssm-reverb|T-079]] **D1(a) listening pack, sparse `early24`, D4 long delay, D5 parity, and real Pi 3 benchmarks** (2026-12-17): added `training/scripts/t079_d1a_eval.jl` and `spikes/modal-bench/src/t079_fdn.rs` + `t079_fdn_bench.rs` (parameters in `spikes/modal-bench/data/t079-params.txt`), rendered 44 stereo WAVs in `data/t079/` (RMS-matched `pairs/` + equal-direct-level `pairs_equal_direct/` across `ballad`, `test_velocity_register`, and custom `bass_check`), and ran 3× isolated Raspberry Pi 3 benchmarks (1.200 GHz under 2 s load sampling, `throttled=0x0`, logs in `spikes/modal-bench/results/2026-12-17-pi3-t079-*`). **Pi 3 results:** `F16-S6` `f32` late-only is **1,025–1,036 ns/s** (peak **0.16–0.27 ms**, 10–16× lower peak than T-017 `Full`), `F16-S6-long` (0.95 s, 185 KiB) is `< 1%` slower (`1,033–1,044 ns/s`), `F8-S6` (0.29 s) is **570–574 ns/s**, `early24` is **1,238–1,241 ns/s**, and combined `F16-S6 + early24` `f32` peaks at **0.34–0.42 ms** (6.4–7.7× lower peak than T-017). **D5 settled for pure `f32`:** 1.69× faster than `f32/f64` on Pi 3 with worst octave ΔT60 = **0.0012–0.0039%** (tail err RMS `4.59e-11`); FTZ eliminates the +18–20% Pi 3 p99.9 subnormal spike. Open D3/D4 listening trade-offs (`early24` −3.7 dB 125 Hz dip & 8 kHz rolloff; 0.95 s slower 100 ms NED) recorded on [[t-079-ssm-reverb|T-079]] §8. Reviewed by Claude Opus (7/7 findings confirmed & fixed).

## Next task

Maintainer listens to `data/t079/` (`pairs_equal_direct/` recommended for D3/D4 bass checks) and decides on [[t-079-ssm-reverb|T-079]] (D1(b) Rust `FdnRoom` implementation vs shelve), or proceeds with [[t-107-model-selector-and-comparison-toolbox|T-107]] (D1–D5) or a proposed piano task ([[t-096-piano-from-published-physical-measurements|T-096]], [[t-109-missing-string-energy|T-109]]).

**Read for that** — [[t-079-ssm-reverb|T-079]] (§7–§8, if implementing `FdnRoom`), [[t-107-model-selector-and-comparison-toolbox|T-107]] (if proceeding with the toolbox), or [[backlog|Backlog]] to select the next task.

## Hints for the next session

- T-079 D1(a) listening pack is in `data/t079/` (`README.md`, `pairs/`, `pairs_equal_direct/`). Re-run with `julia -t 8 --project=training training/scripts/t079_d1a_eval.jl fit-and-render`; parity check via `cargo run --release -p modal-bench --bin t079_fdn_bench -- --dump-ir data/t079/rust_ir` + `julia --project=training training/scripts/t079_d1a_eval.jl check-rust-ir data/t079/rust_ir`.
- Build the embedded web remote before building/cross-compiling `instruments-standalone`: `nix develop -c scripts/build-web-remote.sh`, then build with `INSTRUMENTS_WEB_DIR=target/web-remote` (or pass `--web-dir target/web-remote` at runtime).
- Cross-build standalone for Pi 3 inside `nix develop` with `INSTRUMENTS_WEB_DIR=target/web-remote` + `PKG_CONFIG_ALLOW_CROSS=1` + `PKG_CONFIG_LIBDIR`/`PKG_CONFIG_PATH` pointing at a temp `alsa.pc` + Pi's `libasound.so.2`, then `cargo-zigbuild build --release --target aarch64-unknown-linux-gnu.2.38 -p instruments-standalone`.
- `cargo xtask bundle --release` builds both `target/bundled/Instruments.clap` and `target/bundled/Instruments.vst3`; validate with `clap-validator validate target/bundled/Instruments.clap` and `vst3-validator target/bundled/Instruments.vst3`.
- Live hardware/DAW checks pending with the maintainer: T-079 listening pack (`data/t079/`); T-110 VST3 DAW check; T-108 bass listening; T-027 phone + Pi web remote acceptance; listening packs T-094 (`data/t022/t094-2026-12-14/`), T-091, T-092, T-070; DAW checks T-090, T-082, T-080/081, T-046/047, T-030, T-029.
