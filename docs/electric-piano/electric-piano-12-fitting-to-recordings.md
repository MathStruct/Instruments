---
title: "Electric piano 12 — Fitting to recordings: measure the instrument, then let each note scan its pickup"
---
# Electric piano 12 — Fitting to recordings: measure the instrument, then let each note scan its pickup

> [!tip] Builds on
> [[piano-12-fitting-to-recordings|Piano 12]] (the fitting pipeline this reuses), [[hammond-organ-12-fitting-to-recordings|Hammond organ 12]] (measuring stage by stage). Next: [[electric-piano-13-real-time-implementation|13 Real-time implementation]].

The piano was fitted from recordings alone: Salamander's notes, analysed per note, smoothed across the keyboard, refined with a differentiable model ([[piano-12-fitting-to-recordings|Piano 12]]). The same pipeline works here, with one new difficulty and one new help. The difficulty: the tone is a **nonlinear function** of the bar's motion, so the partials in a recording are not the bar's modes, and amplitude and pickup shape can trade off. The help: every note **scans its own pickup curve** as it decays.

## Data

No electric-piano dataset has been checked against [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]. Free sample sets of Rhodes and Wurlitzer instruments exist, but their licences, recording chains and velocity coverage are unknown until checked. Most were recorded through amplifiers or effects, which hides the pickup ([[electric-piano-10-di-microphones-and-the-acoustic-sound|page 10]]).

The best data is our own, from a real instrument, as for the Hammond ([[hammond-organ-12-fitting-to-recordings|Hammond organ 12]]):

1. **DI per key and velocity.** Every key at 8–12 velocities, long enough to decay fully, with release, plus key-up-only and pedal events for dampers and noises. Record a velocity reference alongside: a hammer-speed sensor if one can be fitted, or a microphone near the action that times the key's travel. An acoustic electric piano sends no MIDI, so velocity has to be measured.
2. **The chain separately.** Inject test signals at the harp or plate output and record each stage's output (preamp, tremolo, amplifier, speaker with microphone), so that every circuit is identified with its input known. The Hammond does the same, and it removes most of the ambiguity of fitting a chain end to end.
3. **Optionally, the bar directly.** A laser vibrometer or a high-speed camera on a few tines measures $x(t)$ itself, which pins the amplitude scale. Moving a tine statically across its pickup and recording the flux change (or the capacitance, for a reed) measures $\Phi(x)$ or $C(x)$ directly.

Without an instrument, recordings alone have to carry everything, with the identifiability limits below.

## Step 1 — Analyse single notes

The piano's per-note analysis ([[t-006-per-note-analysis-of-salamander|T-006]]) finds onset, $f_0$, partial frequencies and decays. Applied here it finds, per note:

- the **fundamental** and the **upper bar modes** (the ping: inharmonic, short), with their frequencies and decays. A beat or two-stage decay of the fundamental, if there is one, may be the Rhodes' tine–tonebar pair, or the tine's two polarisations ([[electric-piano-02-the-rhodes-tine-and-tonebar|page 02]]);
- the **harmonics** $2f, 3f, \dots$. These are **not** bar modes but products of the pickup, and their behaviour shows it: for small amplitudes the $k$-th harmonic of a decaying fundamental decays at about $k$ times the fundamental's rate, because it grows with the $k$-th power of the amplitude.

That last point is the useful one. As a note decays, its amplitude sweeps from the strike's maximum down to zero, and at every moment the ratio of harmonics to fundamental tells where on the pickup curve the tine is moving. **A single long note scans the pickup curve**, from bark to round. Several velocities scan it from different starting points, and their overlap checks the fit.

## Step 2 — Smooth across the keyboard

As for the piano ([[piano-12-fitting-to-recordings|Piano 12]], step 2): bar frequencies, decays, tip weights, hammer parameters and pickup parameters as smooth curves over the keys, with breaks where the factory changed tine, reed or tonebar designs, and per-key deviations for voicing and replaced parts.

## Step 3 — Refine with a differentiable model

The full per-key model (hammer pulse → modal bar → pickup map → sum → derivative → linear network) is small and **deterministic**, so it can be fitted end to end in Julia with the piano's tools ([[t-036-differentiable-fit-on-real-notes|T-036]], [[t-037-keyboard-wide-differentiable-fit|T-037]]). Losses are a multi-resolution spectral loss plus envelope terms as for the piano. Early in a note a **time-domain** term also helps, because the bar's phase at the strike is fixed by the hammer, not random. Since one key's model has only some 10–20 parameters, a keyboard-wide fit is cheap.

**Identifiability.** Only $x/w$ enters the pickup map ($w$ its width), so the tine's amplitude and the pickup's width trade off exactly. The overall gain of the pickup and that of the circuit trade off too. To break these:

- fix the pickup width from geometry or a direct measurement, or fix the amplitude scale from a vibrometer measurement on a few keys;
- fix circuit gains from the stage-by-stage measurements (data item 2);
- otherwise, fix one by convention and report the fitted values as relative.

## Step 4 — Validate

Validate on held-out notes, chords (which show whether the per-key pickup and the shared amplifier are separated correctly: [[electric-piano-10-di-microphones-and-the-acoustic-sound|page 10]]), repeated notes (the coupled hammer) and performances, with the listening protocol of [[t-022-evaluation-protocol|T-022]].

## Questions the fit will answer

- How many bar modes per key are needed (is one upper mode enough for the ping)?
- Is a one-dimensional pickup map enough, or do the gap and a second polarisation show in the residuals?
- Is the tine–tonebar pair visible in every Rhodes key, or only in some?
- Does the hammer need the coupled form, or do fitted pulses suffice for single notes?
- Does a behavioural amplifier match the measured stages, or does one need the circuit?
- How large is the Wurlitzer's plate coupling between reeds?
