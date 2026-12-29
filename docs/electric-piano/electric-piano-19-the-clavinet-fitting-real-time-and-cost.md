---
title: "Electric piano 19 — The Clavinet: fitting, real time and cost, where they differ from the Rhodes and the Wurlitzer"
---
# Electric piano 19 — The Clavinet: fitting, real time and cost, where they differ from the Rhodes and the Wurlitzer

> [!tip] Builds on
> [[electric-piano-16-the-clavinet-string-tangent-and-anvil|16]]–[[electric-piano-18-the-clavinet-pickups-and-preamp|18]], and the pages this one only amends: [[electric-piano-12-fitting-to-recordings|12 Fitting]], [[electric-piano-13-real-time-implementation|13 Real time]], [[electric-piano-14-computational-cost|14 Cost]].

## Fitting

**Easier than the Rhodes in one way, harder in another.** The pickup is nearly linear, so the partials in a recording *are* the string's modes, and the piano's note analysis ([[t-006-per-note-analysis-of-salamander|T-006]]) applies almost as it is. But every partial passes the comb and the tone network first, and a partial in a notch cannot be measured. Remedies:

1. Record **both pickups at once, on two channels** (a tap before the switches): their notches differ, and the ratio of the two gives $z_p/L$ for each without knowing the strike, up to their relative gain. Two separate takes work only as far as the strikes repeat.
2. Record with one known tone setting, and take the network from its parts rather than from the recording.
3. Fit the ratio $L'/L$ and the released decays from the **release**, which therefore has to be in the recording.

There is no free recording to fit ([[electric-piano-12-fitting-to-recordings|page 12]]). The first model comes from the figures on pages 16–18, with the unknown ones chosen by ear and marked as such.

## Real time

Per key a small state machine: *resting → struck → held → released → resting*. New against [[electric-piano-13-real-time-implementation|page 13]]:

- **Two mode sets per key.** The change between them happens inside a block, at the event's sample, and costs a matrix product of the two mode counts if done by projection ([[electric-piano-17-the-clavinet-release-and-yarn|page 17]]). That is a **burst** in the audio thread: 85 by 100 modes are 8500 multiplications for position and as many for velocity, per release (*derived*). Chords release several keys at once. The matrix is concentrated around equal wavelengths, $m \approx n L'/L \approx 1.19\,n$ (**not** around $m = n$), so a band along that line might do; what it drops has to be bounded first.
- **A strike on a string that still moves** has to keep its state, as the piano's does.
- **Pickups** are weights per mode, and the tone network one linear filter for the whole instrument, exchanged without clicks when a tab moves.
- **Pressure** as a slow pitch change of a sounding key.

## Cost

Partials below 8 kHz per key: 85 at F1, 48 at D3, 11 at F5, 6 at E6 (*derived* from [G13]'s $B$); below 20 kHz 139, 97, 27 and 15. With one string per key that is far less than the piano's three strings, and without a pedal only the fingers' notes sound, some ten at most plus short releases. Ten notes with 50 modes each are 500 resonators; at the 2.25 ns per resonator and sample measured on a Raspberry Pi 3 ([[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]]) and 48 kHz that is 5 % of one core. This is an estimate for the resonators alone.

For comparison, [G13]'s waveguide needs 82 multiplications and 64 additions per string and sample, and ran ten voices on a BeagleBoard in Pure Data at 97 % load.

## Choices for the spec

These go to [[e-004-electric-piano-spec|E-004]]:

1. **Reference:** the D6, with the later switching or the earlier one? The four pickup sounds are the same.
2. **String model:** modal or waveguide, after [[e-007-spike-clavinet-string|E-007]].
3. **Sustain pedal:** ignored as on the instrument, or a non-physical *hold*?
4. **Aftertouch as pitch pressure:** on by default or not, and its range (unknown on the instrument).
5. **Mute:** a switch, as the manual advises, or continuous?
6. **Tone tabs all off:** silent, as on the instrument, or prevented by the interface?
7. **Hum and noise:** off by default?
