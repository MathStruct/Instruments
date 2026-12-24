# MAESTRO results (CC BY-NC-SA 4.0)

Derived from MAESTRO v3.0.0 (ATTRIBUTION.md); research use, never compiled into the plugin (ADR-0007).

| File | Written by | Content |
| --- | --- | --- |
| `t048_velocity.toml` | `t048_velocity.jl fit` | fitted exponent `gamma`, the *Velocity curve* value `velocity_curve` (−1…1; the preset holds it in %), onset and piece counts, Huber-clamped RMS residual (±6 dB) with the fit and with the default curve, the model; T-050: `curve_gamma`, `curve_velocity_curve`, `hardest_touch`, `rms_db_curve` of the fit with the *Hardest touch* (the preset holds these) |
| `t048_bins.csv` | `fit` | per Disklavier-velocity bin: onsets, mean and median residual (dB) with the fit and the default curve, the MIDI velocity the fitted curve gives at the bin's centre, and the velocity that zeroes the bin's median residual (the measured curve, with the single exponent's offsets); T-050: mean residual and velocity at the bin's centre with the *Hardest touch* fit |
| `t048_velocity.png` | `t048_plot.py` | the fitted curves (identity, exponent, exponent with *Hardest touch*); the mean residual per bin under each; the residual of every onset over velocity, per year |
| `t048_points.csv` | `fit` | per onset: piece (index in the sorted subset), year, key, Disklavier velocity `u`, measured level shifted by its fitted offsets, model level at the fitted curve, residual (dB) |
| `t130_maps.csv` | `t130_maps.jl` | **from MAPS, not MAESTRO (CC BY-NC-SA 2.0 FR)**: spread of repeated strikes per band, common to all partials and of each partial's own (dB), with 16 and 84 % bootstrap bounds; what it still contains besides random variation is in the script's header |

Inputs (not committed, under `data/t048/`): `model.csv` (band powers of the reference model per key
36–96, MIDI velocity 1–127, harmonic 1–6), `partials.csv`, `onsets.csv` (`measure`).
