---
title: "Pipe organ 12 — Fitting to recordings: from pipe recordings to model parameters"
---
# Pipe organ 12 — Fitting to recordings: from pipe recordings to model parameters

> [!tip] Builds on
> all pages before, and the piano's pipeline: [[piano-12-fitting-to-recordings|Piano 12]] (analysis, smoothing across the keyboard, differentiable refinement, validation). Runs in Julia; the result crosses to Rust as a model file ([[adr-0003-julia-trains-rust-infers-via-safetensors|ADR-0003]]). Next: [[pipe-organ-13-real-time-implementation|13 Real-time implementation]].

The piano's pipeline carries over: analyse single notes, smooth the results into curves, refine with a differentiable model, validate on music. What changes is that the organ's **steady tone is periodic** (easy to analyse very precisely), while the **model is a self-oscillator** (hard to fit by gradient descent), and that organ recordings are usually **reverberant**.

## Data

> [!warning] Licences — [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]
> No organ dataset has been chosen or checked yet. The same rules apply as for the piano: recordings are downloaded, never committed; a model file carries the licence of its most restrictive source; only data that allows fitting and redistributing the parameters can feed the default organ.

| Kind of source | What it offers | What to check |
| --- | --- | --- |
| **Virtual-organ sample sets** (for GrandOrgue, Hauptwerk and similar) | every pipe of every rank, sustained, often with releases and several microphone positions; the closest thing to Salamander for organs | the licence: many are free to download but forbid redistribution or derived works; a set with a CC licence would be the primary source |
| **Recordings of organ music** under free licences (archive.org, Wikimedia Commons) | real playing: chords, wind, registration, the room | no isolated pipes, no MIDI; useful for validation by ear and for wind effects at most |
| **Acoustics research** on flue and reed pipes | pipes with known geometry and wind pressure, sometimes dry, with jet or pressure measurements | availability and terms; few pipes |
| **Own recordings** | exactly what the model needs: close and dry microphones, the wind pressure, every pipe, releases, chords for wind sag | access to an organ, time; the cleanest licence. **Not planned:** the small organ is built from literature, so published values and free recordings have to do |

What the model needs from the data, in order of importance: the **steady spectrum** of every pipe (or every few pipes per rank), the **attack**, the **noise**, the **release** (needs dry or close recordings, [[pipe-organ-11-placement-radiation-and-room|page 11]]), and for the wind system **chords** with many stops.

## Step 1 — Analyse single pipes

For each pipe (Julia, `training/`, reusing the piano's analysis code where it fits):

1. **Pitch.** The steady tone is periodic, so $f_0$ is measured to a fraction of a cent from many periods. The deviations from the nominal temperament ([[pipe-organ-07-ranks-stops-and-scaling|page 07]]) are the pipe's own detuning ([[pipe-organ-09-coupled-pipes|page 09]]).
2. **Steady spectrum.** Average the waveform over many periods (synchronous averaging): amplitude and phase of every harmonic, very precisely, per microphone. In a reverberant recording each harmonic includes the room's gain at its frequency (page 11).
3. **Noise.** What remains after subtracting the periodic average: its spectrum between and around the harmonics is the breath noise ([[pipe-organ-05-speech-attack-noise-voicing|page 05]]); its slow variation in the harmonics is the jitter.
4. **Attack.** Harmonic envelopes over the first 20–300 ms: time to steady state, precursor (which harmonic leads, how strong), pitch drift during the onset.
5. **Release.** Decay per harmonic after the pallet closes: the linear resonator's $Q_n$ ([[pipe-organ-03-losses-and-radiation|page 03]]), from dry or close recordings only.
6. **Residual.** Action and stop noises, the blower, the room — material for page 10's noises and page 11's room.

## Step 2 — Smooth across each rank

Organ ranks are built from smooth scaling laws ([[pipe-organ-07-ranks-stops-and-scaling|page 07]]) and voiced to be even, so the parameters are **curves over the compass per rank**, with breaks only where the builder made them (a mixture's repetition, a change from wood to metal, a bass octave from another stop). Fitting curves removes noise and room colour from the per-pipe data (on average), fills pipes that were not recorded, and turns "brighter treble" into a change of one curve — as on the piano ([[piano-12-fitting-to-recordings|Piano 12]], step 2).

## Step 3 — Refine with a differentiable model

The hard part. A self-oscillating model's output depends on its parameters through a **limit cycle**: after a long run, the phase of the oscillation is extremely sensitive to the pitch, and gradients through thousands of periods explode or average out. The piano's approach — simulate the whole note, compare STFT magnitudes — works only for the attack. Options, to be tried in a spike before the organ's fit is designed:

- **Split linear and nonlinear.** The resonator (effective length, loop filter, radiation filter) is linear and is fitted like the piano's decays: from the release (step 1.5) and the measured pitch. The nonlinear exciter is then fitted with the resonator fixed.
- **Steady state by harmonic balance.** Solve directly for the periodic solution (unknowns: the period and a few dozen harmonics of the internal pressure), and differentiate through the solution with the implicit-function theorem instead of through time. Fits the jet's gain, offset and saturation to the measured steady spectrum, without simulating.
- **Attack by short simulations.** Simulate only the first 100–300 ms from the measured foot pressure rise and compare STFT magnitudes (phase-insensitive, as for the piano); fit the foot and pallet dynamics, the precursor, the build-up.
- **Parameters are rank curves** (step 2), not per-pipe values, so the fit cannot overfit single pipes; per-pipe deviations are a second, regularised layer.

**Identifiability.** Absolute wind pressure, jet thickness and mouth geometry trade against each other in a recording: only their combinations in the loop gain, the jet delay and the offset are visible. Fix the geometry to plausible values from page 07 (normal scale, typical mouth ratios) and fit the rest; report which parameters the data actually determine. The overall level of a recording is arbitrary, so levels are fitted relative to one reference rank.

## Step 4 — Validate on music

Render the organ with the fitted model and compare by listening, and where recordings of real playing on the same organ exist, by the spectra of chords: wind sag, beating and locking between ranks, the plenum's balance. Listening tests follow the piano's protocol ([[testing-and-evaluation|Testing and evaluation]]).

## A measured organ first?

As for the piano, there is a shortcut: a **measured** organ that plays the analysed steady spectrum per pipe (step 1.2) as a harmonic oscillator bank or wavetable, with a parametric attack and noise fitted from steps 1.3–1.4. It needs no self-oscillator fit and sounds right in steady state, but has none of the interactions (wind, coupling, pallet speed). Whether to ship it first is question 3 on [[pipe-organ-00-overview|page 00]]; it is also the natural **reference** to compare the physical pipes against.
