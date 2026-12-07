---
title: "T-066 — Measure the model on performances: where notes in context sound wrong, before fitting anything to them"
---
# T-066 — Measure the model on performances: where notes in context sound wrong, before fitting anything to them

**Status:** done (2026-12-07; listening check pending) · **Scope:** julia, piano · **Depends on:** T-014, T-048

**Read for that:** [[piano-12-fitting-to-recordings|Piano 12]] (*Data*, *Step 4*), [[t-012-spike-soundboard-radiation-responses|T-012]] (*What 6*: the band-envelope error), [[t-048-maestro-velocity-calibration|T-048]] (MAESTRO data, the velocity preset), [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[piano-notes|Piano notes]].

**Why:** every parameter is fitted on Salamander's single notes. What music adds is not measured yet: overlapping and repeated notes, the sustain pedal, sympathetic resonance, releases in context. Fitting the per-note tables on performances would make them worse, since overlapping notes share partials and cannot be separated. And MAESTRO is a different piano, room and set of mics. Its audio can still show *where* the model goes wrong in context, and by how much. That should be known before T-056 (sympathetic resonance), T-058 (physical strings) and T-061 (fit and validate, M5) decide what to build and fit.

**What:**

1. **Render:** a few MAESTRO performances (T-048's subset; MIDI with pedals) through the current engine with the MAESTRO velocity preset, at 48 kHz.
2. **Error over time:** T-012 *What 6*'s band-envelope error between render and recording, in short frames, after aligning levels per band over the whole piece. The aim is not to match MAESTRO's instrument, only to see where the error changes.
3. **Split by context:** label each frame from the MIDI:
   - isolated note (nothing else sounding);
   - overlapping notes;
   - same key re-struck while it still sounds;
   - sustain pedal down or up;
   - half-pedal;
   - after a release.

   Report each context's error *minus* the isolated notes' error on the same recording. The piano, the room and the mics are common to both, so what remains is what context costs the model.
4. **Listen:** short excerpts of the worst contexts, render beside recording, for the maintainer.
5. **Outcome:** a table of context against excess error, and which task each finding goes to (T-056, T-057, T-058, T-061, or a new one). Nothing is fitted and no model is changed in this task.

## Design (2026-12-07)

**Render:** `cargo run --release -p instruments-demos -- measure IN.midi OUT_DIR --curve -45.4 --hardest 84.1` plays the whole MIDI file through `PianoEngine` (48 kHz, 64-sample blocks, as T-040), each strike shaped by the plugin's own `shape_velocity` with the MAESTRO preset's values. It writes `render.wav` (peak −1 dBFS) and `events.csv` (`sample,event,key,value`: `on` with the shaped velocity, `off`, `sustain`/`soft` travel 0…1, `sostenuto` 0/1, the closing pedal-ups and note-offs included), so the labels come from exactly what the engine played.

**Module** `InstrumentsTraining.PerformanceError` (`training/src/PerformanceError.jl`):

- `read_events(path; fs = 48000) -> Vector{PerfEvent}`; `PerfEvent(t, kind::Symbol, key::Int, value)`, `t` in seconds, sorted as in the file.
- `note_spans(events; undamped_from = 89, half = (0.35, 0.65)) -> Vector{Span}`; `Span(key, on, up, damped, restrike::Bool)`. Each `on` opens a span of its key and ends the key's previous one (a new strike; if the key was still down, both `up` and `damped` end at the re-strike). `up` is otherwise the key's next `off` after `on` (`Inf` if none). `damped` is when the string stops sounding: the first time ≥ `up` at which the sustain travel is ≤ `half[1]` (dampers fully down) and the sostenuto does not hold the key (it holds the keys down when it went down, until it goes up); keys ≥ `undamped_from` have no damper (`damped = Inf`); `:all_off` damps every open undamped span and resets sustain, sostenuto, and held keys; in every case `damped` is at most the key's next `on`. `restrike` is true when the key's previous span had not been damped at this `on`.
- `contexts(spans, events, times; win, release = 0.5, after = 0.2, half = (0.35, 0.65))`: for frames centred at `times` covering `[t − win/2, t + win/2]`, a named tuple of `BitVector`s:
  - `sounding`: number of distinct keys with a span `on < t + win/2` and `damped > t − win/2` (an `Int` vector);
  - `overlap`: `sounding ≥ 2`; `silent`: `sounding == 0`;
  - `onset`: a strike in the window;
  - `restrike`: a span with `restrike` and `on ∈ [t − win/2 − after, t + win/2]`;
  - `pedal_down`, `half_pedal`, `pedal_up`: the sustain travel at `t` (reset to 0 by `:all_off`) is ≥ `half[2]`, strictly between, ≤ `half[1]`;
  - `after_release`: a span's finite `damped ∈ [t − win/2 − release, t + win/2]` and no strike in the window;
  - `isolated`: `sounding == 1`, `pedal_up`, not `restrike`, no span's `damped` in `[t − win/2 − release, t + win/2]`.
- `band_error(rec, ren; range_db = 50) -> (; err, signed, offsets)` and `band_group_error(rec, ren, groups; range_db = 50)`: `rec`, `ren` are band × frame energies (`band_envelopes`). The floor is `range_db` below the loudest finite cell of `rec`. Per band, `offsets[b]` = median over frames where both cells are finite and ≥ floor of `10 log10(rec/ren)` (NaN if there are none; the band is then left out): this aligns the levels per band over the whole piece. Per frame, over bands (or each band group in `groups`) with a finite offset and `rec ≥ floor`: `d = 10 log10(max(ren·10^(offset/10), floor) / rec)`, `err` = energy-weighted (by `rec`) mean of `|d|`, `signed` = the same mean of `d` (negative: the model is too quiet there); NaN where no band counts.
- `partial_band_envelopes(x, fs, start, nframes, centres, spans, times, key_freqs; hop, win, ...) -> (; on, off)`: splits each band's FFT power in each frame into bins within `max(2 fs/win, 0.005 f)` of the partials of the keys sounding in that frame (`on`) and the remaining bins (`off`, rescaled to the band's full bin count where at least 3 bins and 20 % of the band remain).
- `best_lag(a, b; maxlag) -> Int`: the lag `L ∈ −maxlag:maxlag` at which `a[i]` matches `b[i − L]` best, by the correlation of the positive first differences (onsets) of `log` of finite pairs of both (ties broken toward 0).
- `context_costs(err, cols, group) -> Vector of (; context, frames, cost)`: least squares of `err` (finite frames) on the Bool columns of `cols` plus one intercept per `group` (piece), solved via thin QR + SVD of `R`; `cost` is a column's coefficient, NaN if it is never true or participates in any null-space collinearity.
- `context_table(err, ctx; baseline = :isolated) -> Vector of (; context, frames, mean, excess)`: for each context of `ctx` (Bool vectors only), over frames with finite `err`: count, mean `err`, and the mean minus the baseline's mean.
- `select_excerpt(times, score, mask; dur = 6.0, min_frames = 10, margin = 0.0)`: picks the window maximising mean finite `score` over masked frames, earliest start breaking ties.

**Measure:** both channels' band energies summed, third octaves 39.4 Hz–16 kHz (`third_octaves(31.5, 16000.0)` gives 27 bands; 31.25 Hz has no FFT bin in 4096-sample frames at 48 kHz anyway), Hann frames 4096 samples (85 ms) every 2400 (50 ms), as T-012 *What 6*'s late window. **Two estimates.** (1) Per piece, a context's mean error minus the isolated frames' mean, as *What* 3 asks. But in pedalled music one note alone with the pedal up hardly occurs (only 1 of 50 pieces has ≥ 20 isolated frames), and the contexts overlap. So (2), from all frames of all 50 pieces at once: `context_costs` with the columns 2–3, 4–7, ≥ 8 distinct notes sounding, silent, onset, re-strike, half pedal, pedal down, soft pedal, after a release, and an intercept per piece; each cost is that context's error over one note sounding with sustain and soft pedals up and no onset, the others held fixed. The recording is shifted by `best_lag` on 10 ms frames (whole samples at both 44.1 and 48 kHz, ±200 ms) first. The recording carries the room's reverb and the model none, which shows in polyphony and `after_release`; splitting signed costs by frequency band and on/off the sounding partials separates sympathetic resonance from the room.

**Licence:** MAESTRO audio stays in `data/` and is never committed. Renders and excerpts of MAESTRO pieces are CC BY-NC-SA 4.0 (ADR-0007, point 5): kept out of `main`, or on `listening` beside the demos with that licence.

## Outcome (2026-12-07)

**Built:** `render-demos measure` (`crates/demos/src/main.rs`; `shape_velocity` re-exported from `instruments_piano`), `InstrumentsTraining.PerformanceError` (`training/src/PerformanceError.jl`, 526 assertions in `training/test/performanceerror.jl`), and `training/scripts/t066_context.jl render | measure | excerpts`. All 50 MAESTRO subset pieces (model `salamander-c5` `2026-12-07-r4`, MAESTRO velocity preset `−45.4 %` / `84.1`) rendered (`data/t066/<piece>/`, untracked) and measured (`training/results/maestro/t066_context.txt`, `t066_pieces.csv`, CC BY-NC-SA 4.0). Recordings lag the renders by 0–20 ms; MAESTRO tuning across all 10 years sits within ±3 cents of the model.

### Context against excess error (50 MAESTRO pieces, 202,725 finite frames)

The per-piece *minus isolated* estimate fails on performance repertoire: only 1 of 50 pieces has ≥ 20 isolated frames (`2017-046`, 22 frames; 187 baseline-like frames across all 50 pieces). The pooled regression with per-piece intercepts separates every context (cost in dB over one note sounding, sustain & soft pedals up, no onset; negative signed dB = model too quiet):

| Context | Frames | Cost `|dB|` | Signed (all) | `< 250 Hz` | `250–1k` | `1–4k` | `≥ 4k` | On-partial | Off-partial | On `250–1k` | Off `250–1k` | On `1–4k` | Off `1–4k` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `onset` | 109,954 | −1.44 | **+2.62** | +2.03 | +2.28 | +0.72 | +0.81 | +2.09 | +3.37 | +2.12 | +3.09 | +0.50 | +3.56 |
| `after_release` | 69,333 | −1.15 | **+2.02** | +1.28 | +1.58 | +0.38 | +0.64 | +1.43 | +2.03 | +1.38 | +1.88 | +0.23 | +2.20 |
| `notes_8plus` | 100,858 | −0.23 | **−1.59** | +0.15 | −2.08 | −1.73 | −0.88 | −1.15 | −3.66 | −1.20 | −3.22 | −0.64 | −4.60 |
| `notes_4to7` | 54,727 | −0.31 | **−1.33** | +0.19 | −1.75 | −1.47 | −0.76 | −0.84 | −2.93 | −0.96 | −2.93 | −0.43 | −3.73 |
| `notes_2to3` | 36,026 | −0.20 | **−1.27** | +0.01 | −1.54 | −1.13 | −0.63 | −0.82 | −1.47 | −0.89 | −1.40 | −0.33 | −2.06 |
| `pedal_down` | 93,253 | +0.13 | **−1.11** | −0.76 | −1.29 | −1.07 | −0.70 | **−1.12** | **−0.19** | **−1.13** | **+0.20** | **−0.99** | **−0.49** |
| `soft_pedal` | 51,722 | **+0.36** | **−0.94** | −1.50 | −0.93 | −0.24 | −1.30 | −0.91 | −0.68 | −0.90 | −0.95 | −0.27 | −0.19 |
| `half_pedal` | 44,138 | +0.01 | **−0.56** | −0.41 | −0.62 | −0.47 | −0.13 | **−0.52** | **−0.15** | **−0.46** | **−0.10** | −0.38 | −0.35 |
| `restrike` | 78,811 | +0.09 | **−0.37** | −0.14 | −0.30 | −0.63 | −0.08 | −0.29 | −1.32 | −0.25 | −1.14 | −0.56 | −1.49 |
| `silent` | 3,914 | +0.91 | +0.33 | −1.22 | +2.56 | +2.34 | +1.63 | NaN | +0.06 | NaN | +0.57 | NaN | +1.21 |

Valid frames: 202,725 all, 197,248 on-partial, 167,919 off-partial. Negative `|dB|` costs on `onset` and `after_release` occur because sustained non-onset baseline frames sit negative against the hall's reverb tail, so a positive shift moves them closer to 0 dB.

### Findings and follow-up tasks

1. **Sustain pedal (`pedal_down` −1.11 dB, `half_pedal` −0.56 dB) → [[backlog-piano|T-056]] (sympathetic resonance).** Nearly 100 % of the sustain-pedal deficit sits **on the partials of the sounding notes** (−1.12 dB on-partial vs −0.19 dB off-partial; in 250–1000 Hz, −1.13 dB on-partial vs +0.20 dB off-partial), peaking in 250 Hz–4 kHz, with half-pedal cleanly half as strong (−0.52 vs −0.15 dB). This rules out broadband room reverb and confirms missing sympathetic string coupling as a real, ~1 dB effect in pedalled playing.
2. **After a release (`after_release` +2.02 dB, `silent` +2.56 / +2.34 dB in 250 Hz–4 kHz) → new damper-decay refit (follow-up to [[t-039-release-fit|T-039]]) / [[backlog-piano|T-061]].** Even against a reverberant concert hall, the dry model is +1.3 to +1.6 dB louder than the recording after releases below 1 kHz (and +2.3 to +2.6 dB louder in 250 Hz–4 kHz during `silent` frames). T-039's damped decay (C4 damped T60 ≈ 1.5 s, fitted on Salamander's reverberant tails) is too slow. (Mechanical release noise stays in [[backlog-piano|T-057]].)
3. **Soft pedal (`soft_pedal` −0.94 dB, largest active `|dB|` excess +0.36 dB) → [[backlog-piano|T-058]] (real una corda) and the T-062/T-064 soft-pedal open points.** Used in 25 % of frames (51,722). T-010 D4's velocity shift attenuates `< 250 Hz` (−1.50 dB) and `≥ 4 kHz` (−1.30 dB) too strongly compared to a real una corda shift.
4. **Polyphony (`notes_2to3` −1.27, `notes_4to7` −1.33, `notes_8plus` −1.59 dB) → mostly room reverb (no model fit); smaller on-partial step (−0.82 → −1.15 dB) partly [[backlog-piano|T-056]] / [[backlog-piano|T-058]].** Unlike `pedal_down`, polyphony's deficit grows steeply **off-partial** (−1.47 → −2.93 → −3.66 dB; in 1–4 kHz −2.06 → −3.73 → −4.60 dB) as diffuse hall reverb accumulates between partials, while bass (`< 250 Hz`) stays flat (+0.01 to +0.19 dB).
5. **Onsets (`onset` +2.62 dB; +2.09 dB on-partial, +3.37 dB off-partial) → largely dry-vs-reverberant contrast + check T-063 attack level by ear ([[backlog-piano|T-061]] / T-063).** Because the dry render decays faster than the hall, piece-median alignment puts strikes above 0 dB and sustained decays below; the extra off-partial jump (+3.56 dB vs +0.50 dB on-partial in 1–4 kHz) reflects T-063's attack noise standing out over a dry off-partial floor.
6. **Re-strikes (`restrike` −0.37 dB; −0.29 dB on-partial, −1.32 dB off-partial) → minor; coupled hammer re-strike belongs to [[backlog-piano|T-059]].**

### Listening excerpts

Generated by `t066_context.jl excerpts` in `data/t066/excerpts/` (MAESTRO-derived, CC BY-NC-SA 4.0, kept out of git; 6 s each, lag-aligned, 48 kHz, render matched to recording by whole-piece RMS, `_rec.wav`, `_ren.wav`, and `_pair.wav` = recording → 0.6 s silence → render, see `data/t066/excerpts/README.txt`):

- `onset_1`, `onset_2` (+3.63 / +2.91 dB): `2014-21_R3` 17.6–23.6 s, `2014-11_R1` 80.1–86.1 s
- `after_release_1`, `after_release_2` (+12.72 / +6.72 dB): `2015-11_R1--5` 99.6–105.6 s, `2017-046--2` 51.1–57.1 s
- `notes_8plus_1`, `notes_8plus_2` (−7.81 / −7.36 dB, soft pedal up): `2009-11_R1` 119.0–125.0 s, `2006-24_R1` 136.3–142.3 s
- `pedal_down_1`, `pedal_down_2` (−10.35 / −8.65 dB, soft pedal up): `2011-18_R1` 65.8–71.8 s, `2009-11_R1` 119.0–125.0 s
- `soft_pedal_1`, `soft_pedal_2` (−10.95 / −10.03 dB): `2014-01_R1--2` 82.7–88.7 s, `2018-Recital16--3` 92.0–98.0 s

### Reviews and triage

Two independent reviews of the full T-066 diff:
- **Codex (`gpt-6.2-sol`, high effort, read-only), 8 findings:**
  1. `excerpts66` hard-coded contexts/directions instead of ranking measured costs → fixed (`excerpts66` now ranks dynamically via `context_costs`).
  2. `midi::arrange` uses `e.sample < stop` (drops events at exact End-of-Track) → pre-existing T-040 design shared by both `render_score` and `events.csv` (both match); no change.
  3. `sustain_at` and `pedal_at66` ignored `:all_off` → reproduced with failing test, fixed.
  4. `best_lag` turned isolated `NaN`s into giant fake attacks via `1e-30` substitution and broke ties to `-maxlag` → reproduced with failing tests, fixed.
  5. Design said 5 ms lag frames while code uses 10 ms (whole samples at 44.1 and 48 kHz) → fixed in *Design*.
  6. Re-strike while key is still down ends `up` at the re-strike → intentional so `up ≤ damped`; documented in *Design*.
  7. `context_costs` fixed `1e-8` null-space cutoff missed a 28-step chained-doubling exact null vector → reproduced with failing test, tightened to `p * eps(Float64) * 1e3`.
  8. `resample_fft` doubled the source Nyquist bin on upsampling → verified on alternating signal, fixed (`* 0.5` on upsample, real doubling on downsample).
- **GLM (`glm-5-3` via `vibe`, review agent with live Julia probes), 4 findings:**
  1. `contexts.sounding` counted spans instead of distinct keys, double-counting a re-struck key as `sounding == 2` / `overlap` → reproduced with failing test, fixed (`keys_buf` distinct keys), re-measured all 50 pieces (`notes_8plus` 103,976 → 100,858 frames).
  2. `third_octaves(31.5, 16000.0)` starts at 39.4 Hz (31.25 Hz has no bin in 4096-sample frames anyway) → fixed in *Design*.
  3. `best_lag` degenerate ties returned `-maxlag` → same as Codex #4, fixed.
  4. Near-collinear column (differing on 1 frame from a piece intercept) gets a finite cost → mathematically full-rank OLS by design; no change.

**Gates:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo nextest run` (272 passed, 2 skipped), `julia --project=training -e 'using Pkg; Pkg.test()'` (3404 passed, incl. 526 in `PerformanceError`), `cargo xtask bundle piano --release` + `clap-validator` (38 passed, 0 failed).

**Done when:** the context-against-excess-error table is on this page for at least three performances, with excerpts for the worst two contexts. The maintainer has listened to them (pending; listed under *Left over from done tasks*), and each finding names its follow-up task.
