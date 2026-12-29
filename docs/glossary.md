---
title: "Glossary — terms from block size to SSM"
---
# Glossary — terms from block size to SSM

| Term | Meaning |
| --- | --- |
| **Host / DAW** | The program that loads a plugin and calls its `process` function (Bitwig, Reaper, Ableton Live, Logic, …). |
| **CLAP** | CLever Audio Plugin: an open (MIT) plugin standard with a plain C ABI. See [[plugin-formats\|Plugin formats]]. |
| **VST3** | Steinberg's plugin standard; the SDK is MIT-licensed since 3.8 (Oct 2025). |
| **AU / AUv3** | Apple's Audio Unit formats; the only formats Logic Pro loads. |
| **Audio thread** | The host thread that calls `process`. No allocation, locks, I/O or unbounded work there. |
| **Block** | The buffer of samples one `process` call handles; its size varies from call to call. |
| **DSP core** | The crate holding the instrument's signal processing, independent of any plugin framework. |
| **SSM** | State-space model: `x' = A x + B u`, `y = C x + D u`, often stacked with nonlinearities (S4, S5, Mamba). Recurrent at inference: O(state) work per sample. |
| **Discretisation** | Turning continuous `(A, B)` into a per-sample update for a step `Δ = 1 / sample rate` (zero-order hold, bilinear). |
| **Model file** | The trained weights in safetensors plus a manifest (architecture, hyperparameters, version). The only thing Julia hands to Rust. |
| **Golden vectors** | Input/output pairs computed in Julia and stored with the model file; Rust tests reproduce them within a tolerance. |
| **Partial** | One sinusoidal component of a tone. On a piano, partial $n$ sits slightly above $n f_0$ (inharmonicity). |
| **Inharmonicity coefficient $B$** | How much a stiff string stretches its partials: $f_n = n f_0\sqrt{1+Bn^2}$. See [[piano-04-stiffness-and-inharmonicity\|Piano 04]]. |
| **Unison** | The 1–3 strings of one piano note, struck by one hammer. |
| **Two-stage decay** | Fast initial decay (prompt sound) followed by slow decay (aftersound), from coupled strings and polarisations. See [[piano-07-unisons-and-coupled-strings\|Piano 07]]. |
| **Mode pair** | Two damped sinusoids with slightly different frequency and decay standing for one partial; reproduces beating and two-stage decay. |
| **Admittance (mobility)** | Velocity per force at a point of a structure, $Y(\omega)$; at the bridge it decides how fast strings lose energy. |
| **Commuted synthesis** | Swapping linear stages (hammer, soundboard, string) so the costly ones are precomputed into the excitation. |
| **Phantom partials** | Spectral lines at sums and differences of partial frequencies, from the string's longitudinal nonlinearity. See [[piano-08-nonlinear-string\|Piano 08]]. |
| **Sympathetic resonance** | Undamped strings set vibrating through the bridge by other notes' partials. |
| **Modal synthesis** | Computing a vibrating object as a sum of independent damped oscillators, one per mode. |
| **Digital waveguide** | Computing travelling waves with delay lines; exact for the ideal string. |
| **Rank, stop, division** | Pipe organ: a rank is one pipe per key of one kind; a stop switches one rank (or several, for a mixture) on; a division is one keyboard's chest with its stops. See [[pipe-organ-07-ranks-stops-and-scaling\|Pipe organ 07]]. |
| **Footage** | The pitch of an organ rank, named by the length of its lowest open pipe: 8′ sounds as written, 4′ an octave up, 2⅔′ a twelfth up. |
| **Flue pipe, labium** | An organ pipe sounded by a jet of air blowing across the mouth onto a sharp edge, the labium (upper lip). See [[pipe-organ-04-the-flue-jet-and-labium\|Pipe organ 04]]. |
| **Reed pipe** | An organ pipe sounded by a brass tongue beating against a shallot, with a resonator. See [[pipe-organ-06-the-reed-pipe\|Pipe organ 06]]. |
| **Self-sustained oscillation (limit cycle)** | A steady oscillation kept up by a nonlinear feedback loop fed from a constant energy source (the wind), as in organ pipes; unlike a struck string, it does not decay. |
| **Pallet** | The valve under an organ key's channel; opened by the key through the action. |
| **Speech, chiff, voicing** | How an organ pipe starts its tone; the short precursor at the start; the builder's adjustment of each pipe's mouth, flue and toe. See [[pipe-organ-05-speech-attack-noise-voicing\|Pipe organ 05]]. |
| **Wind sag** | The dip and recovery of the organ's wind pressure when many pipes start at once. See [[pipe-organ-08-the-wind-system\|Pipe organ 08]]. |
| **Tonewheel** | Hammond organ: a steel disc with a wavy edge turning in front of a magnetic pickup; it induces a nearly sinusoidal voltage. 91 of them, always running, make all pitches. See [[hammond-organ-02-the-tonewheel-and-its-pickup\|Hammond organ 02]]. |
| **Drawbar, busbar** | Hammond organ: nine sliders setting the level (0–8) of nine footages; each key's contacts put one wheel per footage onto that footage's busbar. See [[hammond-organ-04-drawbars-busbars-and-the-mix\|Hammond organ 04]]. |
| **Foldback** | Hammond organ: a drawbar pitch beyond the highest (or lowest) wheel is taken an octave closer instead. |
| **Leakage (crosstalk)** | Hammond organ: faint signals of other wheels that couple into each wheel's wiring. See [[hammond-organ-03-leakage-crosstalk-and-noise\|Hammond organ 03]]. |
| **Key click** | Hammond organ: the transient of nine key contacts switching running wheel signals, a little apart and with bounce. See [[hammond-organ-05-key-contacts-and-key-click\|Hammond organ 05]]. |
| **Percussion (Hammond)** | A decaying second or third harmonic on the upper manual, single-triggered: only after all keys were released. See [[hammond-organ-06-percussion\|Hammond organ 06]]. |
| **Scanner vibrato / chorus** | Hammond organ: an LC delay line read by a rotating capacitive scanner (V1–V3), mixed with the dry signal for chorus (C1–C3). See [[hammond-organ-07-vibrato-and-chorus-scanner\|Hammond organ 07]]. |
| **Leslie** | A speaker cabinet with a rotating treble horn and a rotating bass drum; Doppler and rotating directivity, two speeds. See [[hammond-organ-09-the-leslie-rotors\|Hammond organ 09]]. |
| **Tine, tonebar** | Rhodes: the thin steel rod the hammer strikes and the pickup reads, and the heavier bar it is fixed to; together a lopsided tuning fork that gives the long sustain. See [[electric-piano-02-the-rhodes-tine-and-tonebar\|Electric piano 02]]. |
| **Reed (Wurlitzer)** | A flat steel bar clamped at one end, tuned with solder at its tip, struck by a felt hammer. See [[electric-piano-05-the-wurlitzer-reed\|Electric piano 05]]. |
| **Pickup map** | Electric piano: the flux (Rhodes, magnetic) or capacitance (Wurlitzer, electrostatic) as a bell-shaped function of the bar tip's position; the output is its time derivative. Nonlinear, one per key. See [[electric-piano-04-the-rhodes-pickup\|Electric piano 04]]. |
| **Voicing (electric piano)** | The rest position of a tine or reed relative to its pickup: centred gives a thin, second-harmonic tone, offset a round fundamental; it sets where bark begins. |
| **Bark, growl** | The harmonic-rich tone of a Rhodes (bark) or Wurlitzer (growl) played hard: the bar swings beyond the flank of its pickup map. |
| **Tangent, anvil** | Clavinet: the rubber tip under a key, and the metal stud it presses the string onto. The tangent excites the string and is its end while the key is down. See [[electric-piano-16-the-clavinet-string-tangent-and-anvil\|Electric piano 16]]. |
| **Yarn (Clavinet)** | Wool woven through the strings at the tuning-pin end; it damps the whole string once the tangent lifts. See [[electric-piano-17-the-clavinet-release-and-yarn\|Electric piano 17]]. |
| **Electric grand** | A piano with strings, hammers and a grand action but piezo pickups at the bridge instead of a soundboard (Yamaha CP-70/80); physically a piano. See [[electric-piano-00-overview\|Electric piano 00]]. |
| **ADAA** | Antiderivative anti-aliasing: evaluating a static nonlinearity through its antiderivative to reduce aliasing without (much) oversampling. |
