# T-077 synthetic microphone calibration

Run with `julia --project=training -t 8 training/scripts/t077_mic.jl calibrate`.

- `parameters.csv` records the initial, true and fitted parameters. The filter
  values and directivity and reflection logits are raw model parameters. Source
  tilt values are log-amplitude weights for four overlapping bands. The final
  three rows are the separate left-capsule position fit in metres.
- `scores.csv` compares the time-domain fit with the independent FFT reference
  for placement 5. Level uses whole-signal RMS, arrival uses interpolated
  correlation on the direct pulse before the floor return, and spectral error
  uses integrated third-octave band power from 50 Hz to 16 kHz. The position
  score is Euclidean distance from the true capsule position.

The calibration fits the first four placements with Enzyme derivatives,
waveform error and log-spectral error from two window lengths. All five
placements share a source and a 36 cm microphone pair, with a single floor
image. The separate position fit starts 10 cm from the true position in
placement 1 and uses known capsule colour, source tilt and reflection strength.
