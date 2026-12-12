# Demo renders

A few pieces rendered offline with the current piano: the plugin's engine (`instruments_piano::PianoEngine`) and the model it compiles in, at 48 kHz in 64-sample blocks, as a host plays it ([T-040](../docs/backlog/piano/t-040-demo-renders.md)). The rendered audio is **not** on `main`; it is on the branch [`listening`](https://github.com/DanielBoigk/Instruments/tree/listening/demos), in `demos/current/` with the renders before the last refresh in `demos/previous/`.

Every task that changes the sound (model, engine, plugin DSP) refreshes them and adds a line to [CHANGES.md](CHANGES.md):

```bash
cargo xtask render-demos      # → target/demos/{wav,ogg}/ with room/ and listing.md (Ogg needs oggenc)
scripts/publish-demos.sh      # after the task's commit: force-pushes `listening` (current + previous)
```

Every piece gets a fixed gain, the same in every refresh, so a change in loudness between two refreshes is audible: −6 dB (`GAIN_DB` in `crates/demos/src/lib.rs`) plus the piece's own `boost_db` in `SET`, which lifts the quiet pieces to a peak near −2 dBFS. A piece whose peak would pass −1 dBFS is lowered to it (that piece alone; the listing gives each piece's gain). Long pieces are cut (the keys and the pedal are let go there), and each render ends with 4 s of release, the last 1.5 s faded out. The five classical pieces are **performances by pianists**, recorded as MIDI on a Yamaha Disklavier at the International Piano-e-Competition and published in the MAESTRO dataset: their timing, dynamics and pedalling are human. The three pieces written in the repo are sequenced and exact.

## Room versions

Each piece has a stereo room version in `room/` alongside its dry render. The added [T-076 room](../docs/backlog/core-engine/t-076-room-response.md) uses the fitted placement A, third-order reflections with octave-dependent walls, and the full late tail. The Salamander recordings already include their original microphones and room. Room versions are matched to the dry render's whole-piece stereo RMS before applying the −1 dBFS peak cap. Use the dry renders to compare changes to the piano model.

## The pieces

| File | Piece | Source and licence | Listen for |
| --- | --- | --- | --- |
| `midi/schubert-impromptu-op90-3.mid` | F. Schubert: Impromptu in G-flat major, Op. 90 No. 3, D. 899, first 90 s | MAESTRO v3.0.0, `2017/MIDI-Unprocessed_073_PIANO073_MID--AUDIO-split_07-08-17_Piano-e_2-02_wav--2.midi`; **CC BY-NC-SA 4.0** | A singing melody over soft, even triplets in the same hand, legato pedal, a quiet bass |
| `midi/chopin-nocturne-op27-2.mid` | F. Chopin: Nocturne in D-flat major, Op. 27 No. 2, first 90 s | MAESTRO v3.0.0, `2017/MIDI-Unprocessed_058_PIANO058_MID--AUDIO-split_07-07-17_Piano-e_2-02_wav--4.midi`; **CC BY-NC-SA 4.0** | Wide left-hand arpeggios under the pedal, an ornamented melody, rubato |
| `midi/debussy-reflets-dans-leau.mid` | C. Debussy: Reflets dans l'eau (Images, Book I), first 90 s | MAESTRO v3.0.0, `2008/MIDI-Unprocessed_06_R2_2008_01-05_ORIG_MID--AUDIO_06_R2_2008_wav--4.midi`; **CC BY-NC-SA 4.0** | Long pedalled washes of sound over the whole keyboard, very soft to loud, the treble |
| `midi/bach-wtc1-prelude-fugue-a-bwv864.mid` | J. S. Bach: Prelude and Fugue in A major, BWV 864 (WTC I), first 90 s | MAESTRO v3.0.0, `2015/MIDI-Unprocessed_R1_D2-13-20_mid--AUDIO-from_mp3_16_R1_2015_wav--1.midi`; **CC BY-NC-SA 4.0** | Clear, mostly unpedalled counterpoint: evenness from key to key, articulation, the middle register |
| `midi/chopin-etude-op10-4.mid` | F. Chopin: Étude in C-sharp minor, Op. 10 No. 4, first 60 s | MAESTRO v3.0.0, `2017/MIDI-Unprocessed_044_PIANO044_MID--AUDIO-split_07-06-17_Piano-e_1-04_wav--3.midi`; **CC BY-NC-SA 4.0** | Fast and loud: attacks in runs, accents, the hammers at high velocity |
| `midi/boogie.mid` | Boogie in C: 12-bar blues, two choruses, swung at 112 bpm | Written for the demos (`crates/demos/src/compose.rs`); MIT | The walking bass in the second octave, chord stabs, repeated triplet double stops in the treble, a low C1 chord with pedal at the end |
| `midi/ballad.mid` | Ballad: I–V/3–vi–IV broken chords, a melody over them, then ii–V–I in rootless jazz voicings | Written for the demos; MIT | Legato pedalling (a change every bar), soft broken chords, voicings in the tenor register, the last chord ringing |
| `midi/test-velocity-register.mid` | Test: C4 at velocities 10–127; A0, C1 … C8 at velocity 80; 16 repeated G4 without and with pedal; a chord over the whole keyboard held 6 s with the pedal, then damped | Written for the demos; MIT | The blend of the velocity layers, the register from A0 to C8, re-strikes, sustain and damping |

The composed pieces are generated: change `compose.rs`, then `cargo run -p instruments-demos -- compose` (a test checks the committed files match).

**Licence of the renders:** every render is played by the model `salamander-c5` (CC BY 4.0), fitted from the Salamander Grand Piano V3 by Alexander Holm (CC BY 3.0) ([ADR-0007](../docs/decisions/adr-0007-licences-of-data-and-fitted-parameters.md)).

- The renders of the five **MAESTRO** performances, and those MIDI files themselves, are under **[CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/)** (ADR-0007, point 5): non-commercial use only, adaptations under the same licence. Attribution: *Curtis Hawthorne, Andriy Stasyuk, Adam Roberts, Ian Simon, Cheng-Zhi Anna Huang, Sander Dieleman, Erich Elsen, Jesse Engel and Douglas Eck, "Enabling Factorized Piano Music Modeling and Generation with the MAESTRO Dataset", ICLR 2019*; [MAESTRO v3.0.0](https://magenta.tensorflow.org/datasets/maestro), performances from the International Piano-e-Competition. The files are unchanged; the renders cut them at the time given above. They are kept apart from the code (MIT): nothing in `crates/` reads them except the demo renderer, and the plugin does not contain them.
- The renders of the three pieces **written in the repo** are under CC BY 4.0 (the MIDI files themselves: MIT, like the code).

Until 2026-12-07 the set used four sequenced public-domain files from the Mutopia Project (Bach BWV 846, Chopin Op. 28 No. 4, Satie Gymnopédie 1, Joplin Maple Leaf Rag); they are in the history of `demos/midi/`.
