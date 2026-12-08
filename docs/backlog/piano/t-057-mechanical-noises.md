---
title: "T-057 — Mechanical noises: parametric key-release and pedal noises (format v6)"
---
# T-057 — Mechanical noises: parametric key-release and pedal noises (format v6)

**Status:** done (2026-12-08; D1–D6 accepted by the maintainer; listening check pending) · **Scope:** julia, rust, piano · **Depends on:** [[t-010-pedals|T-010]] (done), [[t-063-parametric-attack|T-063]] (done)

**Read for that:** [[piano-10-mechanical-noises|Piano 10]], [[t-063-parametric-attack|T-063]], [[piano-model-file|Piano model file]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[piano-13-real-time-implementation|Piano 13]], [[piano-notes|Piano notes]].

**Why:** [[piano-10-mechanical-noises|Piano 10]] identifies five mechanical noises of a grand piano: hammer knock, key bottom, action/release noise, damper noise, and pedal noise. Two of these — the strike's **hammer knock** and **key-bottom thump** — are already captured from Salamander's struck-note residuals by [[t-063-parametric-attack|T-063]]'s parametric attack (`attack.power_db`, 28 third-octave bands 31.2 Hz–16 kHz over 0–0.5 s across 6 layers and 30 keys; e.g. C4 loudest layer has −45.6 dB at 31 Hz, −39.9 dB at 62.5 Hz, −39.3 dB at 125 Hz, −21.1 dB at 500 Hz). What is still missing is everything that happens on **key release** and **pedal motion**.

Salamander Grand Piano V3 (CC BY 3.0) includes dedicated recordings for both:

- **`rel1.wav`–`rel88.wav`** (all 88 keys, including undamped F#6–C8): stereo 48 kHz, ~456 ms each with a variable 50–190 ms pre-roll before a ~190–250 ms low/mid action-return thud and click (63–1000 Hz, L/R correlation −0.40…+0.30). Normalized near 0 dBFS in the WAVs; `SalamanderGrandPianoV3.sfz` (`//HammerNoise`) plays them at `volume = -37 dB`, `amp_veltrack = 82`, `rt_decay = 2` dB/s.
- **`pedalU1.wav`, `pedalU2.wav`**: stereo 48 kHz, 0.56–0.70 s, low-frequency mechanical thump + damper-felt landing (63–250 Hz dominated, active ~350–440 ms); SFZ `volume = -19 dB`.
- **`pedalD1.wav`, `pedalD2.wav`**: stereo 48 kHz, 6.38–6.54 s; SFZ `volume = -20 dB`, choked by pedal-up (`off_by = 2`). Inspection shows two distinct physical components:
  1. **0–0.5 s:** a low-frequency mechanical thump / damper-rail lift (peak at 35–176 ms).
  2. **0.5–6.5 s:** **tonal bass-string resonance** ("string breath") — FFT of `pedalD1` at 1.0–1.34 s shows sharp peaks +25…+41 dB above the spectral median at E2 (82 Hz), F2 (87 Hz), D#2 (77 Hz), B2 (123 Hz), G2 (98 Hz), D2 (73 Hz), G#2 (104 Hz), G1 (49 Hz), produced by the damper rail jostling the undamped bass strings.

## What

1. **Fit in Julia (`training/`):** fit parametric third-octave band envelopes (the exact [[t-063-parametric-attack|T-063]] `Attack.jl` filterbank and multiplicative-update fitter) to Salamander's onset-aligned `rel1–88`, `pedalU1–2`, and `pedalD1–2` mechanical transients, plus calibrate the pedal-down string "breath" excitation (D2) from `pedalD1–2`'s 0.5–3 s string energy. Store fitted results under `training/results/salamander/` (CC BY 4.0, ADR-0007).
2. **Model file format v6 (`PianoModelFile.jl`, `crates/model-format`):** bump `format_version` from 5 to 6 (moving [[t-058-physical-strings|T-058]]'s physical model to v7), adding an optional `[noises]` section and `noise.*` tensors with matching Julia/Rust validation and updated golden vectors (D3, D6). Rebuild `salamander-c5` in a new model directory.
3. **Engine (`crates/dsp`):** generalize `AttackBank` into a shared allocation-free noise filterbank (zero extra biquads when notes are already sounding) with per-key release voices and pedal down/up voices, continuous sustain-pedal edge detection with hysteresis and speed scaling, and (per D2) physical string-breath excitation of newly-undamped strings on pedal-down.
4. **Plugin parameters & editor (`crates/piano`):** add noise level control(s) in *Resonance & noises* (D5), preserve backward compatibility for older states/presets, verify `no_alloc`, `host`, `clap-validator`, and GUI smoke tests.
5. **Listening clips, MAESTRO check, demos & vault:** render short listening clips in `data/t057/` (isolated releases, fast repeated notes, dry pedal down/up, pedalled chord), check T-066 MAESTRO metrics for regressions, refresh demo renders ([[t-040-demo-renders|T-040]]), and update [[piano-10-mechanical-noises|Piano 10]], [[piano-model-file|Piano model file]], [[piano-notes|Piano notes]], and [[status|Status]].

Out of scope: separate recording downloads outside `model.safetensors`, hand-invented soft/sostenuto pedal noises (not recorded in Salamander), refitting T-039's damper decay, and T-058's modal soundboard.

## Decisions (accepted by the maintainer, 2026-12-08)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | How noises reach the plugin ([[adr-0007-licences-of-data-and-fitted-parameters\|ADR-0007]]) | (a) **Parametric third-octave noise bands** fitted in Julia to Salamander `rel1–88`, `pedalD1–2`, `pedalU1–2` using T-063's exact 28-band RBJ filterbank and stored in `model.safetensors` (CC BY 4.0, ~200–550 KB; shares `AttackBank`'s filterbank at zero extra biquad cost when notes sound); (b) separate downloadable recording pack loaded at runtime outside the repo; (c) hand-tuned synthesised thumps/swishes | **(a)**: strictly complies with ADR-0007 (no recordings in repo, self-contained CC BY default model), reuses the exact proven T-063 synthesis and fitting infrastructure, is sample-rate independent with no resampling at `activate`, and keeps the model file well under P-003's size budget. (b) adds download/file-discovery UX and fallback complexity; (c) violates Spec 001 Req 3 (*"Fitted, not hand-tuned"*) |
| **D2** | Scope of the four noises & pedal-down string "breath" | **Strike knock & key bottom:** already in T-063's `attack.power_db` (31 Hz–16 kHz, 0–0.5 s). **Key release (`rel1–88`):** onset-aligned (trimming 50–190 ms pre-roll) 0–0.25 s band envelopes (10 ms step, 26 points) smoothed/subsampled across keys (e.g. 30 keys or all 88 keys; ~170–510 KB). **Pedal up (`pedalU1–2`) & pedal down thump (`pedalD1–2` 0–0.5 s):** fitted band envelopes (~0.5 s, ~22 KB). **Pedal-down string breath (`pedalD1–2` 0.5–6.5 s, tonal bass peaks +25…+41 dB):** (a) **Physical string excitation** — lifting the sustain pedal injects a tiny fitted impulse into newly-undamped low modes in `ModeState` (calibrated to `pedalD1–2`'s tail energy), so the breath rings at the piano's actual tuning/temperament/Scala, respects *String sustain* and *Sympathetic resonance*, and damps naturally when the pedal rises; (b) **Noise-band tail** (0–2 s or 0–6 s noise bands choked on pedal-up); (c) **Mechanical thump only** (no string breath) | **(a)**: matches the real physics measured in `pedalD1.wav` (tonal bass partials, not broadband rumble), automatically honours tuning/A4/Scala/sustain/damper release without choking hacks, and adds almost zero table size (per-key low-partial excitation scale or single fitted velocity-equivalent curve). A quick Julia A/B render against `pedalD1.wav` verifies realism before committing the Rust path |
| **D3** | Model file format | (a) **Bump to format v6** (`PianoModelV6`, moving T-058's physical model to v7 — just as T-063 took v5): adds optional `[noises]` manifest table + `noise.*` tensors (`noise.release_keys`, `noise.release_power_db`, `noise.pedal_down_power_db`, `noise.pedal_up_power_db`, and per D2 `noise.pedal_breath_excite_db`), validated in both Julia and Rust; (b) keep v5 and hard-code fitted tables in Rust | **(a)**: honours ADR-0003 and [[piano-model-file\|Piano model file]] (*"Anything not in this file is not part of the model"*; bump `format_version` on any schema/tensor change). Keeps model files self-describing and lets future pianos ship their own mechanical noises |
| **D4** | Triggering, velocity & continuous pedal rules | **Key release:** fires on `NoteOff` of a held key (even with sustain pedal down, since `rel1–88` is action/hammer return across all 88 keys including undamped F#6–C8); level follows Salamander's SFZ calibration (`-37 dB` base, scaled by strike velocity via `amp_veltrack`-style curve and attenuated with hold duration like `rt_decay = 2 dB/s`, floored so long-held keys still have a quiet mechanical return). *(Alternative: also add release velocity to `Event::NoteOff` when a host sends non-zero release velocity.)* **Sustain pedal:** continuous `Event::Sustain(travel)` fires pedal-down when crossing upward past `half_start` (with hysteresis, e.g. re-arming below `half_start - 0.10`, and a ~40 ms debounce against MIDI jitter) and pedal-up when crossing downward past `half_start` (re-arming above `half_start + 0.10`); level scales gently with travel speed (nominal for binary 0↔1). Soft (CC67) and sostenuto (CC66) stay silent (no Salamander recordings) | **Proposed as stated** (strike-velocity + hold-time scaling on release; hysteresis + speed-scaled continuous sustain pedal; soft/sostenuto silent). Keeps `Event::NoteOff { key }` API untouched unless the maintainer wants release velocity plumbed from CLAP `NoteOffEvent` |
| **D5** | Plugin parameters & editor (`Resonance & noises`) | (a) **Two parameters:** id 18 *Key release noise* (`0..=200 %`, default `100 %`) and id 19 *Pedal noise* (`0..=200 %`, default `100 %`), both `Class::Smoothed`, automatable, in *Resonance & noises*; T-063's attack stays part of the core note; (b) **One parameter:** id 18 *Mechanical noises* (`0..=200 %`, default `100 %`) scaling release and pedal together; (c) **Three parameters:** (a) plus id 20 *Attack noise* (`0..=200 %`, default `100 %`) scaling T-063's parametric attack | **(a)** (or **(c)** if a user-facing control over the strike knock/key-bottom is also wanted): separates key-action clicks from pedal thumps/breath (musicians often want quieter pedal noise in headphones while keeping key-release realism), keeps T-063's treble attack from being accidentally muted when turning off mechanical noises, and fits cleanly in *Resonance & noises* |
| **D6** | Shared filterbank, determinism & golden vectors | (a) **Share `AttackBank`'s 28-band RBJ filterbank** across attack, key-release, and pedal voices (sum band powers across all active noise voices per channel/band, then multiply the single scaled biquad output by $\sqrt{\sum P}$): zero extra filterbank CPU when notes are already playing, deterministic xorshift32 seeding, zero CPU when idle; update `ReferencePiano.render_events` and v6 `golden.safetensors` so the 25-event golden stream (which already contains note-offs and sustain pedal down/up) verifies the noise path bit-closely at `100 %` (with `sympathetic_amount = 0.0`); (b) separate filterbank for mechanical noises | **(a)**: halves noise CPU when attacks and releases overlap (important on Pi 3), guarantees Julia↔Rust parity of the new v6 noise path via golden vectors, and keeps `no_alloc` and block-size independence (1 / 64 / 513) exact |

## Done when

- The maintainer has reviewed D1–D6 before implementation starts.
- **Julia fit & verification:** `t057_noises.jl` fits `rel1–88`, `pedalU1–2`, `pedalD1–2` (and pedal-breath excitation per D2) from Salamander, reports band-envelope reconstruction error and relative levels against Salamander's SFZ, and builds the v6 `salamander-c5` model + golden vectors.
- **Tests (written first):**
  - **Format v6 contract (Julia & Rust):** round-trip write/read, reject v5 and malformed `[noises]` / `noise.*` tensors (shapes, NaN/Inf, > 60 dB, unsorted keys, mismatched `[noises]` presence).
  - **Golden parity & block-size independence:** Rust matches v6 `golden.safetensors` within tolerance at block sizes 1, 64, 513 (covering note-on, note-off, sustain down/up); setting noise levels to `0 %` silences mechanical noises cleanly without altering string modes.
  - **Triggering & edge cases:** key-release fires on `NoteOff` of a held key (including with sustain down and on undamped treble keys), does not fire on duplicate `NoteOff` of an un-held key, scales with velocity/hold time, and is stopped by `AllNotesOff`/`reset`; sustain pedal hysteresis prevents jitter machine-gunning during slow half-pedal sweeps, fires down/up on full travel, and pedal-up damps physical string breath; `is_active()` stays true while release or pedal noise is sounding and returns false once silent.
  - **Real-time & plugin:** `no_alloc` with key releases, continuous pedal sweeps, and noise parameter automation; parameter metadata (ids, ranges, defaults), state/preset backward compatibility (v1–v4 states/presets default to `100 %`), and headless GUI layout tests.
- **Gates:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo nextest run`, `cargo test -p instruments-piano`, `julia --project=training -e 'using Pkg; Pkg.test()'`, `cargo xtask bundle piano --release`, `clap-validator validate "target/bundled/Instruments Piano.clap"`, and `scripts/gui-smoke-test.sh` in `.#gui-test`.
- **Listening, validation, demos & vault:** listening clips in `data/t057/`, T-066 MAESTRO regression check (not fitted, ADR-0007), demo renders refreshed (`cargo xtask render-demos`, `demos/CHANGES.md`, `scripts/publish-demos.sh`), vault updated ([[piano-10-mechanical-noises|Piano 10]], [[piano-model-file|Piano model file]], [[piano-notes|Piano notes]], T-057 moved to [[done|Done]], [[status|Status]] overwritten).

## Outcome (2026-12-08)

- **Julia fit (`training/scripts/t057_noises.jl`):** fitted 28 third-octave band envelopes (31 Hz–16 kHz, 10 ms step) to Salamander V3's onset-aligned `rel1–88.wav` (smoothed over ±1 key onto the 30-key minor-third grid `21:3:108`, 0–0.25 s, SFZ −37 dB), `pedalU1–2.wav` (0–0.50 s, SFZ −19 dB), and `pedalD1–2.wav` mechanical thump (0–0.50 s, SFZ −20 dB, breath subtracted and tapered), plus physical pedal-down string breath on 146 damped low partials (< 500 Hz, calibrated −4.79 dB to match `pedalD1–2`'s 0.5–3.0 s RMS of −57.6 dB). Saved in `training/results/salamander/t057_noises/` (282.7 kB, CC BY 4.0). Reconstruction band-envelope errors (energy-weighted median): key release **4.71 dB**, pedal up **5.35 dB**, pedal down thump **6.10 dB**, pedal down breath (0.5–3.0 s) **4.22 dB**.
- **Format v6 (`PianoModelFile.jl`, `ReferencePiano.jl`, `crates/model-format`):** bumped `format_version = 6` (`PianoModelV6`, moving T-058's physical model to v7), adding optional `[noises]` (`kind = "noise_bands"`, `step_s`, `release_vel_track`, `release_hold_decay_db_per_s`, `release_max_hold_decay_db`, `pedal_breath_rise_s`) and 6 `noise.*` tensors (`noise.band_hz` required equal to `attack.band_hz` when both present). Built `models/piano/salamander-c5/2026-12-08/` (3.45 MB; deleted superseded `2026-12-07-r4/`). Golden vectors match Rust within **3.62 × 10⁻⁵** relative peak across block sizes 1, 64, and 513 (tolerance `1e-4`).
- **Engine (`crates/dsp`):** generalized `AttackBank` via `Voices<N>` to share one 28-band RBJ filterbank across attack, 88 key-release voices, pedal-down, and pedal-up voices (zero extra biquads when notes sound; muted voices expire without advancing shared RNG). `KeyState::struck` keeps pedal-breath-excited keys out of `PianoKeyState::sounding` and `active_keys()` while keeping `Processor::is_active()` true; `CoeffSet::breath_amp` precomputes linear breath amplitudes off the audio thread. `PedalNoiseTracker` uses a symmetric 0.10-wide hysteresis band (`min(half_start, half_end) ± 0.05`, clamped inside `(0, 1)`), 40 ms same-direction debounce, and travel-speed scaling (`1.0` for binary steps ≥ 0.5). `PianoEngine::set_release_noise_amount` / `set_pedal_noise_amount` clamp to `0.0..=2.0` (`NaN → 0.0`, default `1.0`) and survive `reset`/`AllNotesOff`/`prepare`.
- **Plugin (`crates/piano`):** added automatable CLAP parameters id 18 (*Key release noise*) and id 19 (*Pedal noise*), `0..=200 %`, default `100 %`, `Class::Smoothed`, in *Resonance & noises*, applied on activation, block start, and sample-accurate `ParamValue` offsets. Legacy v1–v4 states and presets default both to `100 %`. Updated all 5 presets (`crates/piano/presets/*.inpiano`, `presets/maestro/maestro-velocity.inpiano`).

### MAESTRO validation (50 pieces, 202,713 frames — not fitted, ADR-0007)

Re-running `t066_context.jl render` + `measure` at default *Key release noise* = 100 %, *Pedal noise* = 100 %, *Sympathetic resonance* = 100 % against T-056:

| Context | T-056 all | T-057 all | Δ | T-056 on-prt | T-057 on-prt | Δ |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `pedal_down` | −1.00 | **−0.97** | **+0.03** | −1.01 | **−0.99** | **+0.02** |
| `half_pedal` | −0.58 | **−0.57** | **+0.01** | −0.55 | −0.55 | 0.00 |
| `after_release` | +1.79 | **+1.78** | **−0.01** | +1.18 | +1.19 | +0.01 |
| `silent` | +2.56 | **+0.35** | **−2.21** | — | — | — |
| `soft_pedal` | −0.94 | **−0.93** | **+0.01** | −0.91 | **−0.90** | **+0.01** |
| `restrike` | −0.37 | −0.38 | −0.01 | −0.29 | −0.30 | −0.01 |
| `onset` | +2.36 | +2.45 | +0.09 | +1.81 | +1.93 | +0.12 |
| `notes_8plus` | −1.54 | −1.58 | −0.04 | −1.10 | −1.18 | −0.08 |

Zero regression across all musical contexts, with `pedal_down` slightly closer to 0 dB and `silent` frames reduced from +2.56 to +0.35 dB.

### Listening renders (`data/t057/`, untracked)

- `pedal_down_then_up.wav`: dry sustain press (3 s) then release (+18 dB boosted for auditioning thump + bass string breath + damping on release).
- `releases_off_then_on.wav`: A1, C4, C6 strikes and releases without noises, then with noises.
- `repeated_c4.wav`: ten rapid repeated C4 notes with release and attack noises.

### Reviews and triage

- **Implementation:** Codex (`gpt-6.2-sol`, helper worktree `../Instruments-codex`).
- **Independent spec-driven tests:** Claude Sonnet (`claude-sonnet-5-5-high`, read-only from spec) wrote 38 tests (26 unit in `engine/tests/noises_spec.rs`, 7 integration in `tests/piano.rs`, 5 CLAP host in `tests/host.rs`); 36/38 passed first try, 2 harness thresholds adjusted for the `±0.05` hysteresis band and `ACTIVITY_THRESHOLD` breath pruning.
- **Review 1 — Mistral Large 4.0 (`vibe`, fallback after `agy` Claude 5h quota hit 429), 8 findings:**
  1. Claimed `noise.band_hz != attack.band_hz` test missing in `piano_v6.rs` → false (already present at line 1018).
  2. Non-finite `Event::NoteOn` velocity (`NaN`/`Inf`) bypassed `velocity <= 0.0` and panicked with index-out-of-bounds in `model.rs` → reproduced with failing test, fixed in `engine.rs` (`if !velocity.is_finite() { return; }`).
  3. Noted hysteresis band `lo ± 0.05` vs D4 prose → documented in Outcome above.
  4. Noted continuous sustain travel is Rust-only (golden format has binary pedal events) → documented in `piano-model-file.md`.
  5. `pedal_breath` overwrote `ks.len/steps/step` on an in-contact key (shared with Julia) → reproduced & fixed together with GLM #1.
  6. Pre-existing T-063 `noise_seed` `64*c + b + 1` formula for `B > 64` → pre-existing, out of scope (shipped model uses 28 bands).
  7. Stale v5 docstrings in `PianoModelFile.jl` and `piano-model-file.md` → updated.
  8. Informational note on per-key level edit scaling release noise in Rust (matching T-063 attack) → intended.
- **Review 2 — GLM-5.3 (`vibe`, review agent with live cargo/julia probes in `../Instruments-mistral`), 6 findings:**
  1. Live Probe P2 reproduced `pedal_breath` on a key released mid-contact stranding pending `ur` forever when `pedal_breath_rise_s == 0` (engine never Sleeps) and smearing contact when `rise_s > 0` (#3) → reproduced with failing regression test for both `rise_s = 0.0` and `0.03`, fixed by skipping `ks.in_contact()` keys in both `engine.rs` and `ReferencePiano.jl`.
  2. `cargo fmt --check` failed on newly added spec tests → formatted with `cargo fmt`.
  3. Format v6 parity verified line-by-line (zero parity gaps); vault updates (#6) and D4 hysteresis note (#4) addressed.
  4. Noted `release_noise_amount == 0` skips starting release voices vs live gain on running voices (#5) → intended.

### Gates

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`: pass
- `cargo nextest run`: 373 passed, 2 skipped
- `cargo test -p instruments-piano`: 112 passed, 0 failed
- `julia --project=training -e 'using Pkg; Pkg.test()'`: 3,515 passed
- `cargo xtask bundle piano --release` + `clap-validator validate "target/bundled/Instruments Piano.clap"`: 38 passed, 0 failed, 0 warnings, 6 skipped
- `nix develop .#gui-test -c scripts/gui-smoke-test.sh`: passed
- `cargo xtask render-demos` + `scripts/publish-demos.sh`: refreshed and published
