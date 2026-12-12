# T-076 synthetic room calibration

Placement A met **42 of 48** limits and held-out B met **35 of 48**
(T60 ≤ 10%, C50 ≤ 1 dB and Schroeder curve RMS ≤ 1.5 dB per octave per channel).
See `scores_A.csv` and `scores.csv` for every check.

The 9 × 7 × 4.5 m reference follows the [Allen–Berkley image method](https://doi.org/10.1121/1.382599).
Reflection coefficients are pressure amplitudes and vary per wall and octave.
The shoebox image renderer uses its own geometry and Blackman-windowed sinc.
Fitting and scoring use the same fixed 20 Hz LR4 source high-pass on both
the model and reference.
Image horizons are 2.8876 s (A) and
2.9825 s (B), obtained by iterating 1.5 times the
slowest measured octave decay. Both pairs are spaced 36 cm.
Room size, material values, placement coordinates and seed are declared in the driver.

The two-stage fit uses placement A only. Six broadband wall amplitudes
fit the direct path plus six first-order and eighteen second-order images.
Each second-order amplitude is the product of its two walls' amplitudes.
The wall fit uses a time-domain window ending 0.052643 s
after the reference arrival. The crossover allpass aligns the T-077 basis
with the reference for that fit. The wall amplitudes are then fixed.
The late onset is bounded by the last first-order fractional-delay kernel,
0.024811 s after the reference arrival. This lets
diffuse energy overlap sparse second-order arrivals. The late fit
uses fixed-length late noise and magnitude-calibrated Schroeder energy curves
in each octave and channel, sampled every 2 ms through −50 dB relative to the
corresponding reference energy. Enzyme forward mode supplies the Jacobians.
The damped least-squares step respects individual parameter step bounds
and enforces the onset bound directly.
Placement B uses the same fitted parameters and its own known geometry.
Scoring measures the full response using the same octave analysis on both renders.
Curves are individually normalised for scoring and compared at every sample
through the reference's −50 dB point. C50 is anchored to each capsule's direct arrival.

Reproduce with `julia --project=training training/scripts/t076_room.jl calibrate`.

