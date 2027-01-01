# Salamander Grand Piano V3: per-note analysis (T-006)

Measured from the 48 kHz / 24 bit samples of Salamander Grand Piano V3 (Yamaha C5, two AKG
C414): 30 keys (A0, C1, D#1, F#1, … C8) × 16 velocity layers × 2 channels. Licence: CC BY 4.0
(`LICENSE`, `ATTRIBUTION.md`; ADR-0007). Method and results:
`docs/backlog/piano/t-006-per-note-analysis-of-salamander.md`. Regenerate (about 40 minutes on four
threads; needs `data/salamander/` from `training/scripts/download.jl salamander`):

```sh
julia --project=training -t 4 training/scripts/t006_analyse_salamander.jl
```

Times are in seconds from the onset, rates σ in 1/s (T60 = 3 ln 10 / σ ≈ 6.91 / σ), levels in
dB re full scale of a sinusoid's amplitude. Empty cells are "not measured".

## notes.csv — one row per sample and channel

| Column | Meaning |
| --- | --- |
| `note`, `key`, `velocity`, `channel` | sample name (`C4`), MIDI key (60), layer 1–16, channel 1 (left) or 2 (right) |
| `onset_s` | onset in the file |
| `f0_hz`, `B` | fit of $f_n = n f_0\sqrt{1+Bn^2}$ to the tracked partials (first 1.5 s) |
| `cents_et` | $f_0$ against equal temperament with A4 = 440 Hz |
| `npartials`, `dropped` | partials kept; partial numbers rejected as more than 3 cents (or 4 robust SDs) off the formula |
| `resid_rms_cents` | RMS of the kept partials' deviation from the formula |

## partials.csv — one row per sample, channel and partial

The envelope of each partial is fitted in dB with up to three components of that partial on
top of the measured floor (`NoteAnalysis.DecayFit`):

$$
A(t)^2 = \left|a_p e^{-\sigma_p t} e^{i\varphi} + a_s e^{-\sigma_s t} + a_b e^{-\sigma_s t} e^{i(2\pi f_b t + \varphi_b)}\right|^2 + \text{floor}^2
$$

| Column | Meaning |
| --- | --- |
| `n`, `f_hz`, `resid_cents` | partial number, measured frequency, deviation from the $f_0$/$B$ formula |
| `floor_db` | noise floor next to the partial (measured halfway to the neighbours) |
| `kind` | 0 not fitted, 1 one slope (`a_s_db`, `sigma_s` only), 2 prompt + slow (`a_b` = 0), 3 prompt + beating slow pair |
| `a_p_db`, `sigma_p`, `phase` | prompt component: level at the onset, rate, phase relative to the slow one |
| `a_s_db`, `sigma_s` | slow component |
| `a_b_db`, `beat_hz`, `phase_b` | second slow component, its frequency offset and phase (kind 3) |
| `knee_s` | where prompt and slow components are equally loud (empty without a knee) |
| `t_end_s`, `rms_db` | last frame used (6 dB above the floor), RMS error of the fit in dB |

## keys.csv — one row per key: medians over 16 velocities × 2 channels

| Column | Meaning |
| --- | --- |
| `f0_hz`, `cents_et`, `B` | medians |
| `cents_vel_iqr`, `logB_vel_iqr` | interquartile range over velocities and channels (cents; natural log of B) |
| `cents_channel_diff`, `logB_channel_diff` | median over velocities of the difference between the two channels |
| `npartials`, `resid_rms_cents` | medians |
| `fits_none` … `fits_beat` | number of partial fits of kind 0, 1, 2, 3 |
| `beat_hz_median` | median beat frequency of the kind-3 fits |
| `law_partials`, `alpha_*`, `beta_*`, `law_err_*` | decay law $\sigma(f) = \alpha + \beta f^2$ fitted to the per-partial median rates (kinds 2 and 3 with a knee) of the prompt (`_p`) and the slow (`_s`) component; relative RMS error |

## curves.toml — smoothed over the keyboard (Piano 12, step 2)

Robust piecewise polynomials in $x = (k - 60)/12$ over the per-key values of `keys.csv`:
`cents_et`, `log10_B`, `log10_alpha_s`, `log10_beta_s`, `log10_alpha_p`, `log10_beta_p`.
Each has `breaks`, `segments` (`lo` ≤ key < `hi`, `coeffs` from $x^0$ up) and `values` at all
88 keys (`keys` = 21 … 108).

## t036_fits.csv — the differentiable fit of T-036 (Salamander C4 v8)

`InstrumentsTraining.PairFit` fitted jointly to the first 6 s of each channel (STFT loss with
noise floor + frequency term; `docs/backlog/piano/t-036-differentiable-fit-on-real-notes.md`).
Regenerate (about 18 minutes on four threads):

```sh
julia --project=training -t 4 training/scripts/t036_fit_real_note.jl C4v8
```

One row per sample, channel, fit and partial. Times are from the start of the fitted window
(5 ms before the onset `NoteAnalysis.find_onset` gives); phases in radians at that time.

| Column | Meaning |
| --- | --- |
| `note`, `velocity`, `channel`, `n`, `f_hz` | as above; `f_hz` is the model's $f_n$ |
| `fit` | `T-006`: T-006's per-partial fits rendered as they are (not fitted); `laws`: decay laws shared by all partials; `free`: each partial with its own two rates |
| `a_p_db`, `sigma_p`, `phi_p` | prompt component at $f_n$ |
| `a_s_db`, `sigma_s`, `phi_s` | slow component at $f_n$ |
| `a_b_db`, `beat_hz`, `phi_b` | its partner at $f_n$ + `beat_hz`, same rate `sigma_s` |
| `env_err_db` | RMS dB difference of the partial's envelope, model vs recording, where the recording is 6 dB above its floor |
| `f0_hz`, `B`, `t0_ms`, `tau_ms`, `loss` | the note's $f_0$, $B$, onset and rise time of the onset gate, final loss |

## T-037 — the keyboard-wide fit (t037_samples.csv, t037_partials.csv, t037_curves.toml)

`InstrumentsTraining.KeyboardFit`: 30 keys × velocity layers 4, 8, 12, 16 (A0 v4 left out:
T-006 mis-tracked both mics), both mics jointly with shared frequencies, rates and beats;
stage A fits each sample with its own decay laws, stage B with the decay laws as curves over
the key. Method and results: `docs/backlog/piano/t-037-keyboard-wide-differentiable-fit.md`.
Regenerate (about 7 hours on four threads):

```sh
julia --project=training -t 4 training/scripts/t037_fit_keyboard.jl
```

**t037_samples.csv** — one row per sample and stage (`A`, `B`): `fs_fit` (rate after
decimation), `window_s`, `npartials`; `loss_ch1/2` (STFT loss per mic of the fit),
`t006_ch1/2` (the same loss for T-006's per-partial fits of that mic, rendered as they are),
`env_err_ch1/2` (RMS dB envelope error over all partials from 0.3 s on), `f0_hz`, `B`, the
decay-law coefficients `alpha_s`, `beta_s`, `alpha_d`, `beta_d` (σ_s = α_s + β_s f²,
σ_p = σ_s + α_d + β_d f²), onsets `t0_ch1_ms`, `t0_ch2_ms` from the window start.

**t037_partials.csv** — stage B, one row per sample, mic and partial: `f_hz`; prompt
`a_p_db`, `sigma_p`, `phi_p`; slow `a_s_db`, `sigma_s`, `phi_s`; partner `a_b_db`,
`beat_hz` (shared by the mics), `phi_b` (phases at the window start).

**t037_curves.toml** — `log_alpha_s`, `log_beta_s`, `log_alpha_d`, `log_beta_d` (natural
logs): `segments` (quadratics in x = (key − 60)/12, coefficients from x⁰ up, keys < 45 and
≥ 45) and `values` at keys 21 … 108; `t60_slow_f0`, `t60_prompt_f0`: T60 in seconds at each
key's $f_0$ (tuning curve of `curves.toml`).

## T-038 — the slow tail beyond 6 s (t038_curves.toml, t038_keys.csv)

`InstrumentsTraining.TailFit`: T-037's model fitted in the **envelope domain** to the whole
usable length of each sample (up to its measured fade-out), with the spans 0–0.5 s, 0.5–2 s,
2–6 s and 6 s–end weighted a quarter each (T-007 H8; T-038 itself used 0–2, 2–6, 6 s–end), and **per-partial deviations** of the decay rates for partials
1–8 as curves over the key (pulled towards the law by a penalty). Checked against the audio
domain on 7 samples (level-weighted slow T60 of partials 1–8 within 10 %). Method and
results: `docs/backlog/piano/t-038-slow-tail-beyond-six-seconds.md`. Regenerate (about 5 minutes
for `fit`, an hour for `audio`; `report` rebuilds the tables from the checkpoints):

```sh
julia --project=training -t 4 training/scripts/t038_slow_tail.jl fit
julia --project=training -t 4 training/scripts/t038_slow_tail.jl audio C2v8 C4v8 A4v8 C4v4 C4v12 C4v16 'D#4v8'
julia --project=training -t 4 training/scripts/t038_slow_tail.jl report
```

**t038_curves.toml** — as `t037_curves.toml` (the laws `log_alpha_s` … `log_beta_d`,
`segments` and `values` at keys 21 … 108), plus `dev_slow` and `dev_prompt`: for partials
`n = 1 … 8`, natural-log factors on σ_s and on the prompt difference (σ_p − σ_s) of partial
n, with `segments[n]` (same form as the laws) and `values[n]` at keys 21 … 108; partials
above 8 follow the law. `t60_slow_f0`, `t60_prompt_f0`: the laws alone at each key's $f_0$;
`t60_slow_partials[key]`, `t60_prompt_partials[key]`: T60 (s) of partials 1 … 8 with the
deviations (at n·f0); `t60_*_f0_6s`: T-037's for comparison.

**t038_keys.csv** — one row per fitted key: `usable_s` (median seconds from the onset to the
fade-out), slow and prompt T60 at $f_0$ of T-006 (`_t006`), T-037 (`_t037`), T-038 per sample
(`_t038_sample`, medians) and T-038's curves (`_t038`); envelope RMS errors (dB, medians over
partials) 0.3–6 s (`rms_early_*`) and 6 s–end (`rms_tail_*`); median tail excess (recording −
model after 6 s, dB); `t60_slow_t006fit_full`, `_6s`: T-006's decay fit over the whole length
and cut at 6 s (only with `report cut`, otherwise NaN).

## T-007 — the reference piano's input (t038_partials.csv)

T-038's stage EB per-sample parameters (the envelope fit with the final curves; phases and
beat rates from T-037), as the reference piano reads them
(`InstrumentsTraining.ReferencePiano`, `docs/backlog/piano/t-007-modal-reference-piano.md`).
Regenerate from T-038's checkpoints (seconds):

```sh
julia --project=training training/scripts/t007_reference_piano.jl export
```

One row per sample, mic and partial: `f_hz` (the sample's own $f_n$), `t_on_ms` (the earlier
mic's onset, ms from T-037's window start), then per component its amplitude in dB and phase
in radians **at that onset** and its rate: prompt `a_p_db`, `sigma_p`, `phi_p`; slow `a_s_db`,
`sigma_s`, `phi_s`; partner `a_b_db`, `beat_hz`, `phi_b` (rate `sigma_s`). Full precision.
Since T-007's H8/H9 these come from T-038's fit rerun with an attack span (spans 0–0.5,
0.5–2, 2–6 s, 6 s–end a quarter each) and treble levels started from the recording's first
frame; `t038_curves.toml` and `t038_keys.csv` are from the same run. C7 v8 and A7 v8 stay too
loud and are left out by the reference (not by this file).

**t007_check.csv** — the reference against the recordings (`t007_reference_piano.jl check`, 1 min):
one row per sample; envelope RMS dB 0.3–6 s and 6 s–end of T-038's per-sample fit
(`env_*_t038`), the reference (`env_*_ref`) and the reference without the sample's key
(`env_*_loo`, F#1, D#3, C4, A4, F#5 only); STFT loss on T-037's 6 s windows (mean of the mics)
of T-037, T-038, the reference and without the key (`stft_*`); attack level error in dB
(`attack_*`, model − recording, each partial's peak in the first 0.5 s through
`partial_envelopes`, level-weighted median; counts the hammer knock in the treble).

## T-039 — the damper law (t039_damper.toml, t039_damper.csv, t039_samples.csv)

From Salamander's string-release samples `harmL<note>`, `harmS<note>`, `harmV3<note>` (23 keys
A0–D#6, three layers; *not* `rel1–88`, which are key noises). Written by

```sh
julia --project=training -t 4 training/scripts/t039_release_fit.jl fit    # ~1 min with loading
```

**t039_damper.toml** — the law (H3 on the T-039 page): $\log\sigma_d = a(k) + b \log f$ (1/s,
Hz), one `a` per sampled key (`keys`), one `b` for all keys (stored per key), `f` clamped to
`f_min_hz`…`f_max_hz` (the key's measured range); `a`, `log f_min`, `log f_max` linear between
keys, held outside. `t007_reference_piano.jl build` reads it for `partial.damped_decay`.

**t039_damper.csv** — one row per sample, mic and partial: `note`, `layer` (L, S, V3),
`channel`, `n`, `f_hz` (the reference's prompt frequency), `sigma_damped` (1/s, a line over the
first 30 dB after the damping onset, NaN if not measurable), `t60_damped_s`, `level_db` (dB at
the first frame after the onset), `drop_db` (span the line covers), `npoints` (10 ms frames),
`sigma_free` (the reference's slow rate), `sigma_law`, `rms_law_db` and `rms_placeholder_db`
(envelope RMS over the fitted frames of a line at the law's / T-007's placeholder's rate, started
at the first frame). The law uses the rows with `drop_db` ≥ 20 within 40 dB of the sample's
strongest partial.

**t039_samples.csv** — one row per sample and mic: `onset_s` (damping onset in the file, from
both mics), `slope_db_per_s` (broadband, after the onset), `residual_1s_db` (broadband level
1 s after the onset relative to it), `residual_slope_db_per_s` (0.6–1.4 s after the onset).

## T-042 — hammer contact (t042_rise.csv, t042_check.csv)

Written by `training/scripts/t042_contact.jl` (needs the samples; ~1 min each):

```sh
julia --project=training -t 4 training/scripts/t042_contact.jl measure
julia --project=training -t 4 training/scripts/t042_contact.jl check
```

**t042_rise.csv** — D3 (a)'s measurement, one row per sample and mic: the onset rise of the
recording (`rec_t30_ms`, `rec_t50_ms`, `rec_t90_ms`: from the 10 % point to the 30, 50, 90 %
points of the amplitude envelope of the signal high-passed at 500 Hz and smoothed over 0.5 ms,
relative to its peak within 30 ms of the onset), the same 10→50 % time of the reference struck
by an impulse (`impulse_t50_ms`), and the contact time at which the reference's 10→50 % time
equals the recording's (`contact_ms`, NaN if no contact up to 10 ms reaches it). The two mics
of one sample disagree by a median factor of 2–3, and in the bass the build-up takes ~10 ms:
the measurement sees the soundboard and the room, not the hammer, so the model uses D3's
fallback law (T-042 page).

**t042_check.csv** — the reference with contact (model `2026-12-02`) against the impulse, one
row per sample (its key and layer velocity): `contact_ms`; `attack_shift_db` (T-007's attack
level, contact − impulse, through `partial_envelopes`); `first_impulse`, `first_contact` (the
note's first sample as a share of its peak); `step_impulse`, `step_contact`, `step_recording`
(the largest sample-to-sample step from silence to the end of the contact time against the
largest after it, to 300 ms; the recording's from its onset).


## T-050 — the attack level of all 16 layers (t050_layers.csv)

`t050_layers.jl measure` (needs the samples, ~1 min) writes `t050_layers.csv`: per sampled key from
C2 to C7 (`note`, MIDI `key`) and layer 1–16, the attack level `level_db` in T-048's feature (the
power in the key's harmonic bands 1–6 below 5 kHz, Hann window 10–110 ms after the onset, both
channels averaged; dB, arbitrary reference). `t050_layers.jl fit` prints the table relative to v4 and
writes `t050_below_first.toml`: the slope of the model's level below its first layer (MIDI 40),
fitted through v4 on v1–v3 (velocities 13.5, 30.5, 35.5, the middles of their SFZ ranges), as
`below_first_layer_db_per_velocity` (the law of model format v3; 0.36 dB per step, RMS 1.94 dB) and,
for comparison, per decade (20.5 dB, RMS 2.28 dB; the guessed 40 dB/decade it replaces: RMS 5.95 dB).
`t050_plot.py` draws `t050_layers.png`.

## T-035 — the spectral tilt of the 16 layers and the hammer (t035_tilt.csv, t035_tilt.toml, t035_check.csv, t035_hammer.csv)

`t035_tilt.jl measure` (needs the samples, ~10 s with `-t 8`) writes `t035_tilt.csv`: per sampled key
C2–C7 and layer, the tilt of the per-partial level difference to layer v4, a Huber line in $\log_2 n$
over $n \le 12$ (dB per octave of partial number), from two sources: `fits` (T-006's component fits in
`partials.csv`, level at the onset = sum of the components' amplitudes, mean of the two mics; also with
$n \le 24$ as a check of the law's shape) and `audio` (band power of harmonic $n$ 10–110 ms after the
onset, both channels averaged, harmonics below 8 kHz; a band within 10 dB of the floor next to it,
halfway to its neighbours, is left out). Columns: `note`, `key`, `layer`, `source`, `nmax`,
`tilt_db_per_octave`, `scale_db` (robust residual scale), `partials` (used, summed over mics).

`t035_tilt.jl fit` prints the tables and writes `t035_tilt.toml`: the model's law below its first layer
(D1 b): the slope $s(k)$ at the knots (MIDI 36, 48, 66, 78, 90; linear between, held outside, never
negative), fitted on both sources' v1–v3 together, and the pivot $c$ (D3) that keeps the level summed over
harmonics 1–6 (T-048's feature) unchanged in the least-squares sense over keys 36–96 and velocities
1–40; also the keyboard-wide slopes per source for comparison. It reads `data/t048/model.csv`.

`t035_tilt.jl check` renders every sampled key at v1–v4's velocities with the reference model and writes
`t035_check.csv` (`recording_tilt`, `model_tilt` against v4, over the bands the recording keeps), and
renders C4 and C6 at the velocities of v1, v2, v4 into `data/t035/` beside copies of Salamander's v1, v2, v4.

`t035_tilt.jl hammer` writes `t035_hammer.csv` (D2, analysis only): per key the felt fit (`tau4_ms`, the
Gaussian pulse's width at v4; `q`, `felt_p` = $(1+q)/(1-q)$; `rms_felt_db` against `rms_free_tilt_db`, a
free line per layer; `at_grid_edge` when $p$ or $\tau$ sits at the search grid's bound, i.e. not
determined) and the strike position (`strike_beta` = $x_0/L$ from comb notches in the component fits'
onset levels, median over v8–v16 and both mics; `rms_comb_db` against `rms_nocomb_db`; keys with at
least 16 partials).

`t035_plot.py` draws `t035_tilt.png`.

## T-012 — the alignment check (t012_align.csv, t012_align_bands.csv)

Written by `training/scripts/t012_soundboard.jl align` (needs the samples; ~15 s): C1, C3, C4, C6 ×
v4, v8, v12, v16, both mics, 2 s from the fitted onset (T-038's `t_on_ms`; window as T-037's).

**t012_align.csv** — one row per sample, mic, model and span: `shift_samples` (the reference's fine
shift, ±96 at the search bound), `contact_ms`, `model` (`reference`: the reference piano's note,
shifted; `refit`: its modes and contact with amplitudes refitted by least squares), `span` (0–50 ms,
50–300 ms, 0.3–2 s after the onset), the recording's and the residual's energy (dB).

**t012_align_bands.csv** — the same per third-octave band (`band_hz`, 25 Hz–16 kHz; Hann window over
the span). Both show that subtracting with the curves' frequencies does not cancel (T-012 page, *Step 1*).

## T-012 — the residual (t012_residual.csv, t012_residual_bands.csv)

Written by `training/scripts/t012_soundboard.jl residual` (needs the samples; ~4 h on 4 threads,
resumable from `data/t012/cache/`): the 119 samples T-038 fitted, both mics, 2 s from the fitted
onset, minus D3′'s per-partial free refit (`InstrumentsTraining.Soundboard.partial_refit`; T-012
page, *Step 2*).

**t012_residual.csv** — one row per sample, mic and span: `partials_own` (started from the sample's
T-038 fit), `partials_added` (above it, where the recording has a peak), `span` (0–50 ms, 50–300 ms,
0.3–2 s after the onset), the recording's and the residual's energy (dB), and for 0.3–2 s
`share_at_partials` (the residual's energy within ±1.5 Hz of the fitted partials, Hann window) against
`share_noise` (what white noise would give).

**t012_residual_bands.csv** — the same spans per third-octave band (`band_hz`, 25 Hz–16 kHz).

## T-012 — what is in the residual, the responses, the candidates (t012_split.csv … t012_candidates.csv, t012_soundboard.png)

Written by `training/scripts/t012_analyse.jl` (needs the residual run's `data/t012/cache` and `resid/`
and the samples, including `rel1–88.wav`; ~15 min on 4 threads); `t012_plot.py` draws
`t012_soundboard.png`. T-012 page, *Step 3*. "Between the partials": each fitted partial and partner
±1.5 Hz left out of the 2 s spectrum, the band scaled back to its width. Energies are sums of squares
of brick-wall third-octave band signals (dB, the same scale for all columns of a row).

- **t012_split.csv** — per sample, mic and band: `knock_db` (onset − 2 ms to contact + 5 ms),
  `ring_window_db` (from there to 0.3 s), `slow_db` (the 0.3–1.8 s field between the partials,
  extrapolated into the ring window), `ring_db` (the window less the slow field), the decay of the
  slow field and of the ring (`*_slope_db_s`), and `note_db` (the refit, 0–0.3 s).
- **t012_coherence.csv** — L/R coherence per band (frequency-averaged, delay-compensated) of the
  recording (0–50 ms), the residual (0–50 ms, 50–300 ms, 0.3–1.8 s between the partials) and the
  release noises (`rel<j>`, −5–200 ms around their peak), with the delay (ms, mic 2 after mic 1).
- **t012_release.csv** — the release noises' decay per mic and band (dB/s, 10–210 ms after the peak).
- **t012_hrad.csv** — the response × hammer spectrum per band and mic: (a) from the residual's first
  0.3 s, (b) from the partials' onset amplitudes (T-038) over the strike-position comb; each 0 dB on
  average over 100 Hz–1 kHz; L/R (mic 2 − mic 1, median); the number of points behind each.
- **t012_lowfreq.csv** — 20–500 Hz, 0.5 Hz grid: the release noises' spectrum and the strikes'
  residual (0–0.3 s, between the partials, over the contact's spectrum, relative to the note), dB.
- **t012_p007.csv** — per key up to C5: the fundamental's frequency, T-038's prompt and slow rates and
  their onset difference, the refit's prompt rate, its measured decay (band f1 ± f1/3, 0.05–0.5 s and
  0.5–1.8 s, 1/s), the nearest low resonance in each source.
- **t012_modal.csv** — the designed modal response (What 4): frequency, decay rate, gain and phase per
  mic of each resonator (impulse response Σ g e^(−σt) cos(2πft + φ), levelled to the median ring).
- **t012_candidates.csv** — per sample and mic: the band-envelope error against the recording (dB,
  0–0.3 s and 0.3–2 s, energy-weighted and unweighted) of the reference piano and of the refit, alone
  and with candidate A (the nearest key's residual) or B (the modal design) added.

## T-051 — two soft excitation layers

`training/scripts/t051_soft_layers.jl fit` writes the fitted v1/v2 samples. `model` builds
the six-layer model in `data/t051/model/`. `compare` measures both model files and writes
listening renders under `data/t051/renders/`. `smoke` puts its two-key outputs entirely
under `data/t051/smoke/`.

- **t051_partials.csv** uses the `t038_partials.csv` columns and units. `velocity` is the
  Salamander layer (1 or 2), `channel` is the mic (1 or 2), and `n` is the partial number.
  `f_hz` and `beat_hz` are in Hz, `t_on_ms` is in ms from the fit window start,
  `a_*_db` and `phi_*` are component levels in dB and phases in radians at that onset, and
  `sigma_p` and `sigma_s` are decay rates in 1/s.
- **t051_fast.csv** uses the `t062_fast.csv` columns and units for partials 1–2. It includes
  the held `sigma_f` rate in 1/s and the four refitted onset amplitudes and phases. `resid_db`
  and `resid3_db` are residual-to-signal power in dB for the four- and three-component fits.
  `use` is T-062 step 3's two-mic acceptance flag for that sample and partial.
- **t051_compare.csv** has one row per `note`, MIDI `key`, Salamander `layer`, mapped
  `midi_velocity`, mic `channel`, and `model` (`shipped` or `six`). `partials` counts
  the T-006 partials with onset levels that the model also has (both models share the modal
  basis; a recorded partial above the model's count is left out). `rms_db` compares the dB of
  summed prompt and slow magnitudes at onset, including the model's mic gains. `tilt_error_db_per_octave` subtracts the recording's
  slope from the model's slope, each measured on the level difference from its own v4.
  It uses T-035's Huber slope over common partials through number 12 and is `NaN` when
  fewer than four qualify. `band_error_db` is the model's level minus the recording's
  level using T-050's 10–110 ms window and bands around harmonics 1–6 below 5 kHz, per mic.

## T-058 — physical strings, coupled nonlinear hammer and modal soundboard

`julia --project=training -t 4 training/scripts/t058_physical.jl fit | eval | render` (plot: `python3 training/scripts/t058_plot.py`). Fitted solely from Salamander's committed CC BY 4.0 analysis tables (`curves.toml`, `t038_curves.toml`, `t038_partials.csv`, `t051_partials.csv`, `t039_damper.toml`, `keys.csv`, `t012_modal.csv`, `t012_hrad.csv`, `t012_p007.csv`, `t035_hammer.csv`; ADR-0007).

- **t058_params.toml** — global physical settings (`y0`, `n_coupled`, `direct_gain`, `velocity_law`, `half_pedal_start`/`end`), smoothed 88-key hammer curves (`log10_felt_k`, `felt_p`, `strike_pos`, `width_ratio`, `felt_alpha`), and CC BY 4.0 provenance.
- **t058_keys.csv** — all 88 keys' physical parameters (`n_strings`, `has_damper`, `modal_mass_kg`, `f0_hz`, `B`, `n_partials`, space-separated per-string/per-partial `detune_cents`, `sigma_int`, `sigma_damped`, `gamma_v`, `gamma_h_ratio`, and `HammerParams` fields).
- **t058_soundboard.csv** — the 334 tuned modal soundboard resonators (`f_hz`, `sigma`, `bridge_mu`, `out_re1`, `out_im1`, `out_re2`, `out_im2`).
- **t058_eval.csv** and **t058_summary.md** — side-by-side evaluation of `v6`, `physical`, and `physical_knock` (D5 refitted broadband knock) across all 30 sampled keys × 6 layers × 2 mics against Salamander recordings and T-012's radiation targets (a)/(b).
- **t058_physical.png** — 4-panel summary plot (hammer curves, low-frequency bridge admittance, stereo radiation vs T-012 targets, and model error comparison).

## T-060 — Bass longitudinal phantom partials

Produced by `training/scripts/t060_phantom.jl fit | eval | render` (CC BY 4.0, fitted on Salamander Grand Piano V3 bass keys `A0–F#2` × `v4, v8, v12, v16` only):

- **t060_phantom.toml** — fitted 4-mode parity-split longitudinal resonator table (`odd, even, odd, even`, `max_partial_hz = 5000 Hz`, `dc_block_hz = 15 Hz`) interpolated across the 24 copper-wound bass keys `A0–G#2` (MIDI 21–44, with gentle taper on `G2–G#2`), loaded by `t058_physical.jl export` into format v8 `salamander-c5-physical`.
- **t060_keys.csv** — per-key longitudinal frequencies (`f1..f4`, Hz), dampings (`s1..s4`, 1/s), and bridge-force coupling gains (`g1..g4`) for MIDI 21–44.
- **t060_eval.csv** & **t060_summary.md** — side-by-side clean non-transverse even & odd phantom partial MAE (dB), transverse partial MAE, `v16` top phantom level, and `v16 − v4` quadratic growth ratio comparing Salamander recordings, linear physical (`T-058`/`T-067`), and physical + phantom (`T-060`).

## T-108 — the attack's noise from between the partials (t108_attack/, t108_levels.csv, t108_check.csv, t108_between.csv)

Written by `training/scripts/t108_attack_noise.jl` (`fit`, `check`); method and result: [T-108](../../../docs/backlog/piano/t-108-bass-strings-noise.md).

**t108_attack/** — the shipped `attack.power_db` (as `t063_attack/`, T-063's superseded fit).
**t108_levels.csv** — per sample, mic and third-octave band the level of the ring's energy over time (dB, arbitrary
reference): `fit_db` of the sample's own fit, `table_db` after the check against the neighbouring keys;
`short_frames` = 1 where the short frames see between the partials.
**t108_check.csv** — T-063's envelope error against the recordings, columns as in `t063_check.csv`.
**t108_between.csv** — level between the partials, model less recording (dB, 0–0.5 s): without noise, with T-063's
and with T-108's table; `band_hz` 0 is the whole note's level over the first 0.1 s.

## T-109 — the low bass's partials above the fits (t109_lines.csv, t109_caps.csv)

Written by `training/scripts/t109_partials.jl measure`; method and result: [T-109](../../../docs/backlog/piano/t-109-missing-string-energy.md).

**t109_lines.csv** — A0–C2, per sample and partial from 25 up: the line's frequency, T-038's frequency for it, level over the
local floor, fitted level at the strike (dB), T-038's prompt and slow rates and the envelope's measured rate (1/s).
**t109_caps.csv** — band level, model less recording (dB), per sample, tables (shipped, caps, up to 5 kHz) and time span.

Written by `training/scripts/t109_low_bass.jl`, the sources of model version `2026-12-17`:

**t109_freq.csv** — A0–C2, per partial: median line over the layers (Hz), number of layers that show it, its distance from
T-006's curve and the deviation used (cents).
**t109_partials.csv** — the refitted partials, columns as in `t038_partials.csv`; `over_beside_db`: the line's energy over what lies beside it.
**t109_attack/** — T-108's attack noise with A0–C2 fitted again.
**t109_check.csv** — band level, model less recording (dB), shipped model and T-109, per sample, time span and band.

## T-109 — the top keys' first 100 ms (t109_treble.csv, t109_top_*.csv)

Written by `training/scripts/t109_treble.jl`; method and result: [T-109](../../../docs/backlog/piano/t-109-missing-string-energy.md).

**t109_treble.csv** (`measure`) — F#6–C8, layers 4–16, per sample, mic and time slice: energy of the recording, the model
`2026-12-17` and the model without T-108's noise in each partial's band, between the partials and in all up to 20 kHz; the
recording's partial frequency less the model's (Hz); the onset (ms).
**t109_top_gaps.csv** (`fit`) — per sampled key: partial 1's band 10–100 ms, model less recording (dB, median), the fit's rms
error 10–300 ms without and with a fast component, its rate, whether T-062 has one there, whether the key is fitted.
**t109_top_fast.csv** (`fit`), the source of model version `2026-12-18` — per sample of the fitted keys: the key's fast rate
(1/s), ρ (the fast component's amplitude over the prompt's), partial 1's gap 10–100 ms and 0.3–1 s per mic before and after,
rms error before and after.
**t109_top_check.csv** (`check`) — per sample of the fitted keys: partial 1's band and the whole note, model less recording
(dB), `2026-12-17` and `2026-12-18`, per time span.

## T-131 — pitch glide and undamped lines (t131_glide.csv, t131_lines.csv)

```bash
julia --project=training -t 4 training/scripts/t131_glide_duplex.jl glide
julia --project=training -t 4 training/scripts/t131_glide_duplex.jl duplex
```

**t131_glide.csv** — per sampled note A0–A4, velocity layer and microphone: how far the partials
start sharp (cents, 0.135 s after the strike, proportional to the note's energy), the median
absolute deviation over the partials, their number.

**t131_lines.csv** — spectral lines 0.6 to 1.4 s after the damper in `harmL` C5–D#6: frequency,
level relative to the note's strongest line before the release (dB), and whether it belongs to the
struck string, to an undamped top string or to neither.

## T-144 literature piano diagnostics

Both tables are validation measurements under this directory's CC BY 4.0 terms.
See the T-144 task page for windows, swap definitions, assumptions and limitations.

- `t144_development.csv` gives the rendered minus recorded band energy shares in dB and amplitude decay differences in s⁻¹ by MIDI key and diagnostic swap.
- `t144_decay.csv` gives medians of amplitude decay rates (s⁻¹) over matched channel/partial observations. Reproduce from `partials.csv` and the Julia designs with `julia --project=training training/scripts/t144_decay.jl`. Columns count observations and distinct keys, then report measured prompt and slow rates, intrinsic model loss, estimated total loss for an in-phase unison and Bensa's equivalent total loss evaluated on each design's geometry.

For the development table, build `cargo build --release -p instruments-demos` and install the Salamander samples as above. Run `julia --project=training training/scripts/t144_bands.jl` for CSV or `julia --project=training training/test/t144_bands.jl` for the optional reproduction test. Scratch swaps are temporary and do not update any model.
