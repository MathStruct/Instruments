# T-076 synthetic room calibration

The selected configuration is **order3_octave_fixedfade**. A met **41 of 48**
limits, B met **43 of 48**, C met **35 of 48**, and D met **40 of 48** on its second look.
Limits are T60 ≤ 10%, C50 ≤ 1 dB and Schroeder RMS ≤ 1.5 dB.
All eight configurations fit A only. B and C rank them by fewest total failures,
with ties decided by the smaller maximum C50 error across both placements.
C informed the wet-gain gauge and participates in selection. D is rendered
only for the selected fit. Step 6 already scored D (37/48), so this is a
second look. D's scores are excluded from fitting and option ranking.
See `selection.csv` and the four score tables.

The 9 × 7 × 4.5 m reference follows the [Allen–Berkley image method](https://doi.org/10.1121/1.382599).
Reflection coefficients are pressure amplitudes and vary per wall and octave.
The shoebox image renderer uses its own geometry and Blackman-windowed sinc.
Fitting and scoring use the same fixed 20 Hz LR4 source high-pass on both
the model and reference.
Image horizons are 2.8876 s (A),
2.9825 s (B), 2.9706 s (C),
and 2.9834 s (D).
Each uses 1.5 times its slowest measured octave decay. All pairs are spaced 36 cm.
Room size, material values, placement coordinates and seed are declared in the driver.

The wall fit uses six broadband amplitudes or six amplitudes per octave.
Reflections have the product of the amplitudes of all walls hit. The
third-order option adds 38 paths to the 24-path baseline.
The wall fit uses a time-domain window ending 0.052643 s
after the reference arrival. The broadband fit applies the crossover
allpass to the T-077 basis. The octave fit compares octave-filtered
reflection responses after subtracting the independent direct reference.
It fits the six broadband logits first and applies a ridge of λ = 0.0035
toward each octave coordinate's matching broadband logit. The wall amplitudes
are then fixed.
The late onset is bounded by the last first-order fractional-delay kernel,
0.024811 s after the reference arrival. This lets
diffuse energy overlap sparse second-order arrivals. The late fit
uses fixed-length late noise and magnitude-calibrated Schroeder energy curves
in each octave and channel, sampled every 2 ms through −50 dB relative to the
corresponding reference energy. Enzyme forward mode supplies the Jacobians.
The damped least-squares step respects individual parameter step bounds
and enforces the onset bound directly.
The fitted wet gain is the reverberant-to-direct amplitude ratio at 1 m.
Multiply it by each scene's reference distance in metres before applying the
normalised late response. A/B/C/D reference distances are
2.1322, 2.1786, 3.9394, 3.315 m. The fitted parameters are shared.
Scoring measures the full response using the same octave analysis on both renders.
Curves are individually normalised for scoring and compared at every sample
through the reference's −50 dB point. C50 is anchored to each capsule's direct arrival.

Reproduce with `julia --project=training training/scripts/t076_room.jl calibrate`.

## Final holdout E

E met **30 of 48** limits with the frozen A fit and the selected
configuration **order3_octave_fixedfade**. See `scores_E.csv` for all
bands and channels. The pair was declared before its first score and
excluded from fitting and selection. Its reference distance is
4.8901 m and its image horizon is 2.8858 s.

Reproduce E alone from the saved parameters with
`julia --project=training training/scripts/t076_room.jl holdout`.
