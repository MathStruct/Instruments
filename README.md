# Listening files

Renders for listening, kept off `main` so its history stays free of audio.

## demos/ — demo renders of the current piano

See [demos/README.md](demos/README.md): a few pieces rendered with the current piano, refreshed by every task that changes the sound (T-040).

## t079/ — T-079 SSM/FDN reverb D1(a) listening pack (temporary until checked)

See [t079/README.md](t079/README.md): Ogg Vorbis q 8 A/B listening clips comparing T-076 convolution against passive FDN variants (`F16-S6` 0.58 s, `F16-S6-long` 0.95 s, `F8-S6` 0.29 s, with T-076 early vs sparse `early24`) across `ballad`, `bass_check`, and `test_velocity_register`, in both equal-direct-level (`pairs_equal_direct/`) and RMS-matched (`pairs/`) sets.

## t075/ — T-075 upper-register blind trials

`listen/<trial>/{original,matched}/{A,B[,C]}.wav`: anonymous stereo clips of the B6–C8 diagnosis, at original level and RMS-matched (one gain per clip keeps its mic balance). `k<key>v<layer>/` are isolated notes at soft, medium and hard velocity (v3, v10, v14); `c8-pitch-*`, `c8-attack-*` and `a7-c8-interpolation-*` are the candidate fixes; `control-then-scale-*` plays C4, then B6–C8 chromatically; `released-and-repeated/` releases at 150 ms and restrikes 40 ms later.

Start with `listen/k108v10/raw-reference.wav` (the Salamander recording of C8), then compare A and B in `c8-pitch-v10/matched/` and `c8-attack-v10/matched/`, then the A7–C8 interpolation trials; repeat at v3 and v14 and at original level. Write down per trial the letter or no preference, your setup, the perceived pitch, attack and transition, and whether the original complaint persists. The decode table is **not** on this branch: it stays in `data/t075/decode.csv` on the maintainer's machine. Procedure: `docs/evaluation/t075-treble.md` on `main`.

## t039/ — T-039 release fit

`release_<note>_placeholder_then_fitted.wav`: the reference piano plays the key at velocity 80, holds it 1 s and releases it. The first render uses T-007's placeholder dampers (T60 0.3 s), then 0.5 s of silence, then the dampers fitted in T-039 (T60 about 1.1–2.7 s). Stereo, 48 kHz, the two Salamander mic positions; normalised to a peak of 0.5. See `docs/backlog/t-039-release-fit.md` on `main`.

Rendered from the model `models/piano/salamander-c5/2026-12-01-r2/` (CC BY 4.0), fitted to the Salamander Grand Piano V3 by Alexander Holm (CC BY 3.0).
