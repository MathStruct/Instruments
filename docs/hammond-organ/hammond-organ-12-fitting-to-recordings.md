---
title: "Hammond organ 12 — Fitting to recordings: measure each stage, fit what cannot be measured, validate on music"
---
# Hammond organ 12 — Fitting to recordings: measure each stage, fit what cannot be measured, validate on music

> [!tip] Builds on
> all pages before, and the piano's pipeline: [[piano-12-fitting-to-recordings|Piano 12]] (analysis, smoothing, differentiable refinement, validation). Runs in Julia; the result crosses to Rust as a model file ([[adr-0003-julia-trains-rust-infers-via-safetensors|ADR-0003]]). Next: [[hammond-organ-13-real-time-implementation|13 Real-time implementation]].

The piano had to be fitted from recordings because its parameters are hidden in wood and steel. Much of a Hammond is **known or directly measurable**: the gear ratios are published, a wheel's output can be recorded on its own, every stage after the keys has an input and an output that can be probed. The fit therefore works **stage by stage**, from the generator outwards, each stage with its input known, and recordings of music are mainly for validation and for what cannot be probed.

## Data

> [!warning] Licences — [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]
> No Hammond data has been chosen or checked. The same rules apply as for the piano: recordings are downloaded, never committed; a model file carries the licence of its most restrictive source; only data that allows fitting and redistributing the parameters can feed the default instrument.

| Kind of source | What it offers | What to check |
| --- | --- | --- |
| **Published technical data**: service manuals, gear tables, schematics | gear ratios, wheel numbering, foldback, circuit topologies and component values | facts and circuit values are not creative works, but the documents are copyrighted: use the numbers, do not copy the documents |
| **Own measurements** of a real organ and Leslie | everything below: isolated wheels, contacts, the scanner, the preamp, Leslie responses | access to a well-documented instrument (and ideally a worn one); the cleanest licence |
| **Sample libraries** of tonewheel organs | isolated keys and drawbars, sometimes dry generator output | licence: most forbid derived works; a CC-licensed set would be valuable |
| **Recordings of music** under free licences | the instrument in use: Leslie speed changes, overdrive, click in context | no isolated notes, effects mixed in; validation and Leslie speeds at most |
| **Research measurements** (literature) | leakage levels, Leslie polar responses and speeds | availability and terms |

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
