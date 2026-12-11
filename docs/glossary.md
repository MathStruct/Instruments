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
