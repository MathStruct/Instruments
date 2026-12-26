---
title: "Hammond organ 12 — Fitting to recordings: measure each stage, fit what cannot be measured, validate on music"
---
# Hammond organ 12 — Fitting to recordings: measure each stage, fit what cannot be measured, validate on music

> [!tip] Builds on
> all pages before, and the piano's pipeline: [[piano-12-fitting-to-recordings|Piano 12]] (analysis, smoothing, differentiable refinement, validation). Runs in Julia; the result crosses to Rust as a model file ([[adr-0003-julia-trains-rust-infers-via-safetensors|ADR-0003]]). Next: [[hammond-organ-13-real-time-implementation|13 Real-time implementation]].

The piano had to be fitted from recordings because its parameters are hidden in wood and steel. Much of a Hammond is **known or directly measurable**: the gear ratios are published, a wheel's output can be recorded on its own, every stage after the keys has an input and an output that can be probed. The fit therefore works **stage by stage**, from the generator outwards, each stage with its input known, and recordings of music are mainly for validation and for what cannot be probed.

## Data

> [!warning] Licences — [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]
> The recordings found so far are listed below. The same rules apply as for the piano: recordings are downloaded, never committed; a model file carries the licence of its most restrictive source; only data that allows fitting and redistributing the parameters can feed the default instrument.

| Kind of source | What it offers | What to check |
| --- | --- | --- |
| **Published technical data**: service manuals, gear tables, schematics | gear ratios, wheel numbering, foldback, circuit topologies and component values | facts and circuit values are not creative works, but the documents are copyrighted: use the numbers, do not copy the documents |
| **Own measurements** of a real organ and Leslie | everything below: isolated wheels, contacts, the scanner, the preamp, Leslie responses | access to a well-documented instrument (and ideally a worn one); the cleanest licence |
| **Sample libraries** of tonewheel organs | isolated keys and drawbars, sometimes dry generator output | licence: most forbid derived works; a CC-licensed set would be valuable |
| **Recordings of music** under free licences | the instrument in use: Leslie speed changes, overdrive, click in context | no isolated notes, effects mixed in; validation and Leslie speeds at most |
| **Research measurements** (literature) | leakage levels, Leslie polar responses and speeds | availability and terms |

### Recordings found (2026-12-23)

No free set of single notes over a whole console, and no free Leslie impulse responses, were found. Usable are:

| Recording | Licence | Gives |
| --- | --- | --- |
| [M-100, one C, line output](https://freesound.org/people/Olichite/sounds/244711/), 9.7 s, equalised by its author | CC0 | leaks, wobble, harmonics; the start is cut, so no contact times |
| [M-100 drones](https://archive.org/details/beckstrom_hammond_organ_drones), Chris Beckstrom, 24 bit, close and room microphone | CC BY 4.0 | gears, wobble, leaks; includes amplifier and loudspeaker |
| [Leslie starting and stopping](https://freesound.org/people/stomachache/sounds/136653/), [wide](https://freesound.org/people/stomachache/sounds/136652/) | CC0 | the speed curve from 0 to 5.9 Hz; cabinet not named |
| [C3 and Leslie 122XB](https://archive.org/details/C3Demo1), Adam Sampson | CC0 | music for listening tests; mono, 11 kHz: rotor speeds could not be read from it |
| [H series and Leslie](https://freesound.org/people/MrAuralization/sounds/158628/), MrAuralization | CC BY 4.0 | the same |
| [M-111 motor](https://freesound.org/people/Olichite/sounds/238890/), Olichite | CC0 | mechanical noise, start and stop |

A second search on 2026-12-26 (Freesound, Internet Archive, Zenodo) found nothing better for the console or the Leslie. J. Herrera, C. Hanson and J. Abel, *Discrete Time Emulation of the Leslie Speaker* (AES 127, 2009), tabulated horn and drum of a 44W over their angles; only the abstract could be found.

Freesound's files were analysed as its public MP3 previews; the originals need an account. Rejected: a pack of B3 notes (CC0, but 1 s, 32 kHz, through a rotor), a "Hammond C" without leaks or wobble that is probably an emulation, FreePats' organ (rendered from an emulator), Jon Hammond's recordings (no derivatives).

**Method.** The strongest wheel serves as the clock: the recording is resampled to constant shaft angle, after which each wheel is one line, 0.06 Hz wide in a minute. Wheels, third harmonics (1.3 cents beside the wheel a twelfth up) and sidebands separate. Second harmonics do not: an octave is exact.

| Quantity | CC0 note | CC BY drones (check only) |
| --- | --- | --- |
| amplitude wobble at the wheel's rotation | 0.7 and 1.4 % | median 2.4 %, quartiles 1.5 and 3.3 % |
| phase wobble there | 0.039 and 0.010 rad | mostly 0.01–0.05 rad |
| third harmonic | −62 dB (wheel 68) | mostly −45 to −60 dB, loudspeaker included |
| wobble at the main shaft's 20 Hz, not modelled | 0.02 rad | 0.001–0.08 rad, largest on D |

Only CC0 values went into the engine, so it stays MIT; the drones, under their own licence, were used to check. Münster and Pfeifle, "Non-linearities of the mechano-electrical tonegenerator of the Hammond organ" (ISMA 2019), saw the same amplitude modulation at the pickup of a 1938 Model A and the wheel's wobble on a high-speed camera.

The contacts of a C-3 are measured in Moro, McPherson and Sandler (JASA 142, 2017): [[hammond-organ-05-key-contacts-and-key-click|page 05]].

## Step 1 — The generator

With the organ's output taken **before** the vibrato (or with vibrato off) and the Leslie bypassed:

1. **One wheel at a time.** One key, one drawbar: the recording is one wheel plus its leakage. Over all keys and drawbars every wheel appears, several times (cross-checks).
2. **Frequency.** Measured to a fraction of a cent from long, steady recordings; checks the gear table ([[hammond-organ-01-the-tonewheel-generator|page 01]]) and gives the instrument's shaft speed (its mains frequency and drift).
3. **Waveform.** Synchronous averaging over many periods gives each wheel's harmonic amplitudes and phases ([[hammond-organ-02-the-tonewheel-and-its-pickup|page 02]]); the remaining slow modulation at the rotation rate is the eccentricity.
4. **Leakage.** Everything in the spectrum at **other wheels' frequencies**: since those frequencies are known exactly, each leak's amplitude and phase is a least-squares fit of known sinusoids — very precise even at −60 dB ([[hammond-organ-03-leakage-crosstalk-and-noise|page 03]]).
5. **Noise.** What remains: hum lines, hiss level and spectrum.
6. **Drawbar law and mixing network.** The same key at each drawbar step gives the tap law; chords of 1, 2, 4, 8 keys on one footage give $G_\text{load}$ against $G_c$ ([[hammond-organ-04-drawbars-busbars-and-the-mix|page 04]]).

## Step 2 — Contacts and percussion

- **Click.** Many repeated presses of the same key, recorded at a high sample rate (96 kHz or more): the closure times of the nine contacts (each footage set alone, or all at once and separated by their frequencies), the bounce patterns, the release. The output is a **distribution** per busbar, not one value ([[hammond-organ-05-key-contacts-and-key-click|page 05]]).
- **Percussion.** Single and repeated strikes in all four tablet settings: decay time constants, levels, the drawbar attenuation, the recharge time ([[hammond-organ-06-percussion|page 06]]).

## Step 3 — The circuits after the keys

For each stage — scanner line, preamp with expression, Leslie amplifier — inject **test signals** (a sine sweep, multi-tones, level sweeps) at its input and record its output, as is done for analogue effects:

- the **scanner**: the delay and low-pass along the line per tap, the scanner's periodic delay curve at each V setting, the C mixes ([[hammond-organ-07-vibrato-and-chorus-scanner|page 07]]);
- the **expression**: frequency responses at several pedal positions ([[hammond-organ-08-preamp-expression-and-overdrive|page 08]]);
- the **valve stages**: harmonics against level and frequency, the bias drift after loud bursts. A behavioural model's filters and curve are fitted by **gradient descent through the model** (Julia, differentiable as in [[piano-12-fitting-to-recordings|Piano 12]], step 3); a circuit model starts from the schematic and refines a few component values the same way.

Where injecting signals is impossible (only recordings of the organ are available), the stages after the keys can still be fitted from recordings of **known key and drawbar input**, because the generator stage (step 1) predicts the stage's input.

## Step 4 — The Leslie

1. **Speeds and constants.** From recordings with speed changes: the amplitude modulation's rate in the horn band and in the drum band over time gives $\Omega(t)$ of each rotor, hence the slow and fast speeds and the acceleration and deceleration constants ([[hammond-organ-10-the-leslie-cabinet-and-microphones|page 10]]). Works from recordings of music too.
2. **Directivity and paths.** With rotors stepped and stopped at, say, 5° intervals, an impulse response per angle and microphone position: the data of the measured model ([[hammond-organ-09-the-leslie-rotors|page 09]]), and the targets for fitting the parametric model's directivity filters and reflection paths.
3. **Amplifier and drivers.** As step 3, through the cabinet with rotors stopped.

## Step 5 — Validate on music

Render the same performance (MIDI with drawbar, switch and expression changes) and compare with a recording made with the same settings: listening tests following the piano's protocol ([[testing-and-evaluation|Testing and evaluation]]), and spectra over time for the Leslie and the overdrive. Since the model is deterministic given its random seeds, renders are reproducible, and a stage can be swapped (behavioural vs circuit scanner, parametric vs measured Leslie) to hear what each one contributes — the ablations of [[t-070-model-variants-and-selector|T-070]] carried over.

## Measured first, physical later?

For the piano and the pipe organ, "measured" meant playing analysed spectra and "physical" meant simulating the mechanism. For the Hammond the line runs **per stage** instead: the generator is measured either way (its physics is simple and its data exact); the scanner, preamp and Leslie each have a behavioural or measured form and a circuit or geometric form. Stage 1 of the engine ([[hammond-organ-13-real-time-implementation|page 13]]) uses the measured or behavioural forms throughout; circuit-level stages come in where a comparison shows they are heard.
