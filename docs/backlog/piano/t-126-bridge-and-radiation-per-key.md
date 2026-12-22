---
title: "T-126 — The bridge and the radiation of each key: a place on the soundboard"
---
# T-126 — The bridge and the radiation of each key: a place on the soundboard

**Status:** open (proposed) · **Scope:** julia, rust, piano · **Depends on:** T-099 or measured data for the shapes (to decide)

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Soundboard*), [[t061-validation|T-061 validation]] (*Honest gap report*), [[t-058-physical-strings|T-058]], [[piano-06-bridge-and-soundboard|Piano 06]].

**What:** In the physical model all 88 keys push on **one point**: `soundboard.bridge_mu` has one value per board mode and `out_gain` one per microphone and mode, neither depends on the key. Two keys that share a frequency (C3's partial 4, C4's partial 2) therefore get the same coupling, colour and stereo image, and the bass bridge does not exist. T-061 names this as the reason for its remaining gap to the measured model (partial envelopes 5.66/6.50 dB against 3.14/3.54 dB) and there is no task for it.

- Mode shapes along the treble and the bass bridge as smooth functions of the key, few parameters per mode: $\mu_m(k)$ and gains $g_{c,m}(k)$.
- Coupling between keys through a low-rank bridge instead of a scalar. Only 11 of 334 board modes react on the strings today; decide with the fit how many must.
- Start from the plate modes the literature pianos already compute (T-116) and fit the deviation with T-061's adjoint, on its split.

The same shapes give the controls Spec 001 asks for and nobody has built: lid and microphone position ([[t-128-lid-and-microphone-position|T-128]]).

**To decide:** source of the initial shapes (T-116's plate, T-099's FEM, or free fit); the format version; the cost allowed per block.

**Done when:** On T-061's split the 0.3–2 s partial envelope error falls by at least 1 dB on the held-out keys, without a worse decay or MAESTRO score; the energy balance of the coupled system stays passive (test); golden parity; block time measured with [[t-129-exact-block-wise-bridge|T-129]] in place.
