---
title: "T-121 — A reverb crate of its own: true stereo, adjustable, after the instrument"
---
# T-121 — A reverb crate of its own: true stereo, adjustable, after the instrument

**Status:** open (proposed) · **Scope:** rust, dsp, julia, plugin, standalone · **Depends on:** T-122 (steps 1–2)

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Room*), [[t-076-room-response|T-076]], [[t-078-room-in-the-products|T-078]], [[t-079-ssm-reverb|T-079]], [[t-017-partitioned-convolution|T-017]].

**What:** The room works, but it is a fixed setup inside the piano:

- **Mono input.** It is fed $(L+R)/2$ (T-078 D2). With the spaced Salamander microphones whole keys cancel: measured per key at velocity 80, the mono sum lies 0.4 to 13.8 dB below the stereo energy (median 2.3 dB), and F6–G6, D7–E7 and G#7–A#7 lie 11–14 dB below, so they get roughly 10 dB less room than the keys beside them. The same keys lose their level on a mono output.
- **One synthetic room.** Fitted to an image-source shoebox, not to a hall; T-076's last holdout meets 30 of 48 limits (C50: 4 of 16). The Salamander model already contains its own room, so the two add up.
- **Static.** The feedback delay network has 16 lines without modulation. The player can set on/off, level and engine only.
- **In the wrong place.** `PianoEngine` owns it, while [[adr-0010-interchangeable-model-kinds|ADR-0010]] item 2 calls the room instrument-free. Every further instrument would copy it.

Build `crates/reverb` behind one trait, used by every instrument after its engine:

1. Stereo in and out (decorrelated or 2×2), replacing the mono sum.
2. Feedback delay network with size, decay per band, pre-delay, damping, width and slow modulation; no added latency.
3. Convolution on `crates/convolution` with impulse responses loaded from a file, resampled off the audio thread.
4. A few presets (room, chamber, hall, church, plate), and the current T-076 room as one of them.
5. Only the selected engine is built, and nothing when it is off.

**To decide:** own network or a library. Checked on crates.io on 2026-12-22: `fundsp` 0.23 (MIT OR Apache-2.0) has reverb nodes, `fft-convolver` 0.4 (MIT) covers only what `crates/convolution` does already; no maintained dedicated reverb crate turned up in the search. Recommendation: own network, `fundsp` as a listening reference. Also: which impulse responses may ship ([[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]).

**Done when:**

- Room energy per key follows the dry stereo energy within 1 dB on the default piano.
- Decay per band within 5 % of its setting at 44.1, 48 and 96 kHz; stable and passive for every setting; no audible ringing on a snare-like impulse (echo density measured against T-079's).
- No allocation, block-size independence, cost per block measured on the desktop and the Pi 3; off means bit-identical and free.
- Old projects keep their room parameters. The piano crate no longer contains a room.
