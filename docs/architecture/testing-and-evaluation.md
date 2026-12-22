---
title: "Testing and evaluation — what CI checks and how we judge the sound"
---
# Testing and evaluation — what CI checks and how we judge the sound

## CI

On GitHub Actions ([[t-021-ci|T-021]]). **Every push to `main` and every pull request** (`.github/workflows/ci.yml`):

| Gate | What |
| --- | --- |
| Rust | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo nextest run`, which includes each model's golden vectors ([[piano-model-file\|Piano model file]]) |
| Julia | `Pkg.test()` in `training/` |
| Licences | `cargo deny check bans licenses sources` (`deny.toml`) |
| Plugin | in `nix develop .#gui-test`: release bundle, `clap-validator`, GUI smoke test |

**Every Monday, and when a push to `main` changes a dependency file** (`.github/workflows/weekly.yml`): `cargo deny check advisories`, the flake (`nix flake check --no-build`, `nix build .#instruments`, the Julia tests in `.#pure`), and the benchmarks.

## Plugin tests

- **In-process host** (`crates/plugin/tests/host.rs`, with clack-host): descriptor and ports, a note sounds, the gain parameter follows host automation (-40 dB), released notes decay, state saves and loads and rejects unknown versions. Part of `cargo nextest run`.
- **GUI smoke test on X11** (`crates/plugin/tests/gui_x11.rs`, ignored by default): opens the editor as a host would (`create` embedded X11 → `set_parent` with an X11 window we own → `show`), checks it became a child window and drew (pixel read-back; `GUI_SMOKE_PPM=<file>` saves the image), that a pointer press on a drawn key plays the plugin (T-046), and that `destroy` removes it. Run with `nix develop .#gui-test -c scripts/gui-smoke-test.sh`. It does not replace trying the plugin in a real DAW.
- **clap-validator** on the release bundle: `cargo xtask bundle --release && clap-validator validate target/bundled/Instruments.clap`.

## Unit and property tests in Rust

- **Resonator precision:** a 27.5 Hz partial with a 20 s T60, at 44.1/48/96 kHz: frequency within 0.1 cent, decay within 1 % after 20 s ([[piano-13-real-time-implementation|Piano 13]]).
- **Block-size independence:** identical output for block sizes 1, 64, 513 and varying sizes.
- **Sample-rate consistency:** partial frequencies and decays agree at 44.1, 48, 96 kHz.
- **No allocation in `process`:** `assert_no_alloc` in debug test builds.
- **Restrike:** a repeated note continues from the vibrating state (not reset).
- **Model validation:** malformed model files are refused.

## Benchmarks

The whole engine on a dense pedalled passage and on a 10-note chord (`crates/piano/examples/`: `pi_passage`, `chord_attack`), and the resonator banks (`criterion`, `spikes/modal-bench`). CI runs them weekly and **reports them** in the run's summary, **not gated** (shared runners are noisy); compared on a fixed machine before merging performance work.

## Objective evaluation of the sound

Implemented in [[t-022-evaluation-protocol|T-022]] (`InstrumentsTraining.EvalProtocol`, `training/scripts/t022_eval.jl`, rendered through the real Rust `PianoEngine` via `render-demos eval-notes` and `measure --model DIR`). On **held-out** recordings (Salamander unfitted interior layers `{v3, v6, v10, v14}` × 29 valid keys `A0–A7` = 116 notes, plus the frozen 5-key slice `F#1, D#3, C4, A4, F#5` reserved for T-061; CC BY 4.0):

- multi-resolution STFT log-magnitude distance on the first 2.0 s (512 / 2048 / 8192 periodic Hann, raw and RMS gain-aligned);
- partial frequency error (cents) and effective early/mid decay-rate error (0.05–0.5 s & 0.5–2.0 s where SNR ≥ 10 dB) plus envelope MAE;
- spectral centroid against velocity across all 16 Salamander layers (`v1..v16`, first 0.5 s), compared with the recordings (MAE in cents, monotonicity, Spearman $r$);
- for performances (MAESTRO frozen 10-piece test slice, 1/year from T-014, research only per [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]): lag-aligned multi-res STFT distance + [[t-066-performance-error-measure|T-066]] third-octave band-envelope and context excess-error costs.

## Listening tests

Numbers don't decide whether it sounds like a piano. Two small, documented blinded protocols built by `t022_eval.jl listening` (ITU-R BS.1770-4 K-weighted loudness-matched, seeded permutation with `answer_key.json` never served to the browser) and run locally via `python3 scripts/listening-test.py <pack-dir>` (zero-dependency HTML5 / Web Audio UI on `127.0.0.1`), scored into Markdown reports by `t022_eval.jl report`:

1. **ABX discrimination:** recording vs model for 16 held-out Salamander isolated notes across all 4 registers (3.0 s, loudness-matched), scored with exact one-sided binomial $p$-value and Clopper–Pearson 95 % CI. If listeners can't tell above chance, that note range is done.
2. **MUSHRA-style rating** (0–100) across two blocks — 6 dry held-out Salamander notes (no hall-reverb confound) and 6 MAESTRO 7 s musical excerpts — with hidden reference recording, candidate model versions, and a deterministic plain harmonic additive low anchor ($B = 0$), scored with medians, means, 95 % bootstrap CIs, hidden-reference checks (< 90 flagged), and paired Wilcoxon signed-rank tests.

Results (listeners, setup, scores) go into a page per test run under `docs/evaluation/`, linked here:

- [[repository-audit-2026-12-22|Repository audit 2026-12-22]] — shortcuts in the sound, bugs, performance, structure; what the scores do not see.
- [[t022-baseline|T-022 baseline]] — v8 `salamander-c5` (`measured-modal`) vs `salamander-c5-physical` (`physical` + T-060 phantoms); listening pack ready in `data/t022/baseline-2026-12-10/`.
- [[t061-validation|T-061 validation]] — three-way Salamander + 10-piece & 50-piece MAESTRO comparison of `measured-modal` vs `physical` (T-058/T-060) vs `physical` (T-061 refined); 3-way blinded pack ready in `data/t022/t061-2026-12-10/`.
- [[t094-student|T-094 student]] — first teacher-assisted `measured-modal` student (`salamander-c5-student/2026-12-14`, 12 velocity layers) vs clean 24-key `baseline24`, shipped `salamander-c5`, `teacher_only`, and T-061 physical teacher; blinded pack ready in `data/t022/t094-2026-12-14/`.
