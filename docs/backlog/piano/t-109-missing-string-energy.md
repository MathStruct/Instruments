---
title: "T-109 — String energy the measured model lacks: above partial 60 in the low bass, and the top keys' attack"
---
# T-109 — String energy the measured model lacks: above partial 60 in the low bass, and the top keys' attack

**Status:** open (proposed) · **Area:** julia, rust, piano · **Depends on:** [[t-108-bass-strings-noise|T-108]]

**What:** T-063's noise covered two gaps in the strings themselves, which T-108 uncovered:

1. **A0–D#1 above about 2–3 kHz.** The fits (T-037, T-038) stop at 60 partials: 2.2 kHz on A0, 2.8 kHz on D#1. Without noise these keys lack 8–21 dB above 2 kHz against the recordings; with T-108's noise A0 is 10 dB low at 2–3 kHz and 7 dB at 3–5 kHz.
2. **D#7–C8, first 100 ms.** The whole note is about 4 dB softer than the recordings (2 dB with T-063's noise); T-063's 0–0.3 s error is 6.43 dB. The missing energy lies at the partials, so it is the modes' attack, not the knock.

**To decide first:** how many partials the low bass needs, against their cost per voice (`max_partials = 60` is in the model file and sets the engine's work; T-029's quality levels); whether the phantom partials carry part of it.

**Done when:** A0–D#1 match the recordings within about 4 dB per band up to 5 kHz, as the keys from F#1 up do, D#7–C8's first 100 ms within 2 dB, the cost is measured on the Raspberry Pi 3, and all gates are green.
