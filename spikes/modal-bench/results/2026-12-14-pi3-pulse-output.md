```text
# pulse

Dense pedalled passage: 40 keys over C2..C6 struck together, pedal down, 10 s of audio, 7500 blocks
  resonators struck: 10020 real, 10336 with padding; engine bank: 16544 modes
  RTF (best of 3): 20.753 · ns per resonator-sample (real, best of 3): 43.15
  resonators still sounding after 10 s: 10020 real
  slowest block, run 1 (cold): 51597.3 µs (3869.8 % of the 1.333 ms budget), block 5044 of 7500
  slowest block, run 2: 55092.9 µs (4132.0 % of the 1.333 ms budget), block 53 of 7500
  slowest block, run 3: 49430.0 µs (3707.2 % of the 1.333 ms budget), block 6775 of 7500

10-note chord, 2454 real resonators (2544 with padding), 256 samples at 48000 Hz (median of 1000):
  first 5 ms (in contact): 24908.8 µs (467.04 % of real time), 39.65 ns per resonator-sample
  5 ms after contact:      24047.6 µs (450.89 % of real time), 38.28 ns per resonator-sample
  ratio: 1.04
  blocks inside a contact window: 99.9th percentile 7068.7 µs (530.2 % of the 1.333 ms budget), slowest 7400.0 µs (555.0 %)
```
