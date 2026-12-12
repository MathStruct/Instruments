# Demo renders

The current piano playing the demo set of `demos/` on `main` (T-040): rendered offline with the plugin's engine and model, Ogg Vorbis q 6. Rendered from `main` at `e7b432f` on 2026-12-12.

## Current

| Piece | File | Length | Gain | Peak | Licence |
| --- | --- | --- | --- | --- | --- |
| F. Schubert: Impromptu in G-flat major, Op. 90 No. 3, D. 899 | [schubert-impromptu-op90-3.ogg](current/schubert-impromptu-op90-3.ogg) | 1:34 | 1.0 dB | -2.5 dBFS | CC BY-NC-SA 4.0: performance from MAESTRO v3.0.0 (Hawthorne et al. 2019) |
| F. Chopin: Nocturne in D-flat major, Op. 27 No. 2 | [chopin-nocturne-op27-2.ogg](current/chopin-nocturne-op27-2.ogg) | 1:34 | -3.0 dB | -2.7 dBFS | CC BY-NC-SA 4.0: performance from MAESTRO v3.0.0 (Hawthorne et al. 2019) |
| C. Debussy: Reflets dans l'eau (Images, Book I) | [debussy-reflets-dans-leau.ogg](current/debussy-reflets-dans-leau.ogg) | 1:34 | -5.0 dB | -2.8 dBFS | CC BY-NC-SA 4.0: performance from MAESTRO v3.0.0 (Hawthorne et al. 2019) |
| J. S. Bach: Prelude and Fugue in A major, BWV 864 (WTC I) | [bach-wtc1-prelude-fugue-a-bwv864.ogg](current/bach-wtc1-prelude-fugue-a-bwv864.ogg) | 1:34 | -3.0 dB | -2.1 dBFS | CC BY-NC-SA 4.0: performance from MAESTRO v3.0.0 (Hawthorne et al. 2019) |
| F. Chopin: Étude in C-sharp minor, Op. 10 No. 4 | [chopin-etude-op10-4.ogg](current/chopin-etude-op10-4.ogg) | 1:04 | -6.0 dB | -1.7 dBFS | CC BY-NC-SA 4.0: performance from MAESTRO v3.0.0 (Hawthorne et al. 2019) |
| Boogie in C (written for the demos) | [boogie.ogg](current/boogie.ogg) | 0:57 | -6.0 dB | -2.6 dBFS | CC BY 4.0: written for the demos |
| Ballad and jazz voicings (written for the demos) | [ballad.ogg](current/ballad.ogg) | 0:57 | -1.0 dB | -2.3 dBFS | CC BY 4.0: written for the demos |
| Test: velocity ladder, register A0–C8, repeated notes, pedal | [test-velocity-register.ogg](current/test-velocity-register.ogg) | 0:39 | -6.8 dB | -1.0 dBFS | CC BY 4.0: written for the demos |

48000 Hz, rendered in 64-sample blocks with `Model salamander-c5 2026-12-09 (CC-BY-4.0), fitted from Salamander Grand Piano V3 by Alexander Holm (CC BY 3.0)`.

### Room versions

The T-076 placement A room adds third-order images with octave-dependent walls and the full late tail with its 10 ms onset fade. The wet multiplier is 1.0 (the fitted level). The Salamander recordings already include their original microphones and room. Each room version is RMS-matched to its dry render over the whole piece, including the release tail. The −1 dBFS peak cap is applied after matching.

| Piece | File | Length | RMS adjustment | Gain | Peak | Licence |
| --- | --- | --- | --- | --- | --- | --- |
| F. Schubert: Impromptu in G-flat major, Op. 90 No. 3, D. 899 | [schubert-impromptu-op90-3.ogg](current/room/schubert-impromptu-op90-3.ogg) | 1:36 | -4.72 dB | -3.72 dB | -3.00 dBFS | CC BY-NC-SA 4.0: performance from MAESTRO v3.0.0 (Hawthorne et al. 2019) |
| F. Chopin: Nocturne in D-flat major, Op. 27 No. 2 | [chopin-nocturne-op27-2.ogg](current/room/chopin-nocturne-op27-2.ogg) | 1:36 | -4.76 dB | -7.76 dB | -5.23 dBFS | CC BY-NC-SA 4.0: performance from MAESTRO v3.0.0 (Hawthorne et al. 2019) |
| C. Debussy: Reflets dans l'eau (Images, Book I) | [debussy-reflets-dans-leau.ogg](current/room/debussy-reflets-dans-leau.ogg) | 1:36 | -4.35 dB | -9.35 dB | -3.11 dBFS | CC BY-NC-SA 4.0: performance from MAESTRO v3.0.0 (Hawthorne et al. 2019) |
| J. S. Bach: Prelude and Fugue in A major, BWV 864 (WTC I) | [bach-wtc1-prelude-fugue-a-bwv864.ogg](current/room/bach-wtc1-prelude-fugue-a-bwv864.ogg) | 1:36 | -4.62 dB | -7.62 dB | -3.13 dBFS | CC BY-NC-SA 4.0: performance from MAESTRO v3.0.0 (Hawthorne et al. 2019) |
| F. Chopin: Étude in C-sharp minor, Op. 10 No. 4 | [chopin-etude-op10-4.ogg](current/room/chopin-etude-op10-4.ogg) | 1:06 | -4.53 dB | -10.53 dB | -1.90 dBFS | CC BY-NC-SA 4.0: performance from MAESTRO v3.0.0 (Hawthorne et al. 2019) |
| Boogie in C (written for the demos) | [boogie.ogg](current/room/boogie.ogg) | 0:59 | -4.32 dB | -10.32 dB | -4.57 dBFS | CC BY 4.0: written for the demos |
| Ballad and jazz voicings (written for the demos) | [ballad.ogg](current/room/ballad.ogg) | 0:59 | -4.19 dB | -5.19 dB | -3.75 dBFS | CC BY 4.0: written for the demos |
| Test: velocity ladder, register A0–C8, repeated notes, pedal | [test-velocity-register.ogg](current/room/test-velocity-register.ogg) | 0:42 | -2.19 dB | -9.12 dB | -1.00 dBFS | CC BY 4.0: written for the demos |

What changed in the sound (the latest lines of `demos/CHANGES.md`):

- 2026-12-11 — T-075 — Downward tuning now restores string partials that enter the audible band across a quality or sample-rate cutoff. The demo set plays at recorded tuning.
- 2026-12-11 — T-040 — Louder renders, the sound unchanged: each piece has its own fixed gain (`boost_db`) on top of −6 dB, so the quiet pieces peak near −2 dBFS (Schubert +7.8 dB, Ballad +5.8, Nocturne and Bach +3.8, Debussy +1.8, Étude and Boogie +0.8 dB; the test piece stays at −6.8 dB). `demos/previous/` is the same main commit at the old gain.
- 2026-12-12 — T-078 A — Added room versions of all eight pieces with T-076’s third-order octave reflections and full late tail, RMS-matched to the dry renders before the −1 dBFS peak cap.

## Previous

The renders before this refresh, for an A/B comparison:

| Piece | File | Length | Gain | Peak | Licence |
| --- | --- | --- | --- | --- | --- |
| F. Schubert: Impromptu in G-flat major, Op. 90 No. 3, D. 899 | [schubert-impromptu-op90-3.ogg](previous/schubert-impromptu-op90-3.ogg) | 1:34 | 1.0 dB | -2.5 dBFS | CC BY-NC-SA 4.0: performance from MAESTRO v3.0.0 (Hawthorne et al. 2019) |
| F. Chopin: Nocturne in D-flat major, Op. 27 No. 2 | [chopin-nocturne-op27-2.ogg](previous/chopin-nocturne-op27-2.ogg) | 1:34 | -3.0 dB | -2.7 dBFS | CC BY-NC-SA 4.0: performance from MAESTRO v3.0.0 (Hawthorne et al. 2019) |
| C. Debussy: Reflets dans l'eau (Images, Book I) | [debussy-reflets-dans-leau.ogg](previous/debussy-reflets-dans-leau.ogg) | 1:34 | -5.0 dB | -2.8 dBFS | CC BY-NC-SA 4.0: performance from MAESTRO v3.0.0 (Hawthorne et al. 2019) |
| J. S. Bach: Prelude and Fugue in A major, BWV 864 (WTC I) | [bach-wtc1-prelude-fugue-a-bwv864.ogg](previous/bach-wtc1-prelude-fugue-a-bwv864.ogg) | 1:34 | -3.0 dB | -2.1 dBFS | CC BY-NC-SA 4.0: performance from MAESTRO v3.0.0 (Hawthorne et al. 2019) |
| F. Chopin: Étude in C-sharp minor, Op. 10 No. 4 | [chopin-etude-op10-4.ogg](previous/chopin-etude-op10-4.ogg) | 1:04 | -6.0 dB | -1.7 dBFS | CC BY-NC-SA 4.0: performance from MAESTRO v3.0.0 (Hawthorne et al. 2019) |
| Boogie in C (written for the demos) | [boogie.ogg](previous/boogie.ogg) | 0:57 | -6.0 dB | -2.6 dBFS | CC BY 4.0: written for the demos |
| Ballad and jazz voicings (written for the demos) | [ballad.ogg](previous/ballad.ogg) | 0:57 | -1.0 dB | -2.3 dBFS | CC BY 4.0: written for the demos |
| Test: velocity ladder, register A0–C8, repeated notes, pedal | [test-velocity-register.ogg](previous/test-velocity-register.ogg) | 0:39 | -6.8 dB | -1.0 dBFS | CC BY 4.0: written for the demos |

48000 Hz, rendered in 64-sample blocks with `Model salamander-c5 2026-12-09 (CC-BY-4.0), fitted from Salamander Grand Piano V3 by Alexander Holm (CC BY 3.0)`.

Sources and licences of the pieces: `demos/README.md` on `main`.
