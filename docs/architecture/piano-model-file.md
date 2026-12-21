---
title: "Piano model file — the contract between the Julia fit and the Rust engine"
---
# Piano model file — the contract between the Julia fit and the Rust engine

The piano's instance of the general model file of [[model-pipeline|Model pipeline]] ([[adr-0003-julia-trains-rust-infers-via-safetensors|ADR-0003]]). Julia writes it ([[piano-12-fitting-to-recordings|Piano 12]]); Rust reads and validates it ([[piano-13-real-time-implementation|Piano 13]]). Anything not in this file is not part of the model. Versions 8 through 10 carry either `model = "measured-modal"` (v1–v6's stage-1 measured modal model: [[t-007-modal-reference-piano|T-007]], [[t-015-piano-model-file-v1|T-015]], [[t-042-hammer-contact-onset|T-042]], [[t-050-shaped-velocity-response|T-050]], [[t-035-velocity-timbre|T-035]], [[t-063-parametric-attack|T-063]], [[t-057-mechanical-noises|T-057]]) or `model = "physical"` ([[t-058-physical-strings|T-058]], [[t-067-rust-physical-engine|T-067]], [[t-060-phantom-partials|T-060]], [[t-070-model-variants-and-selector|T-070]], [[t-092-uncoupled-strings|T-092]]: coupled or uncoupled physical strings with two polarisations, nonlinear Hunt–Crossley hammer, passive modal/feed-forward/convolution soundboard, optional bass longitudinal phantom partials `[phantom]`, optional refitted parametric knock and mechanical noises).

**Code:** writer and validator `InstrumentsTraining.Piano.PianoModelFile` (`write_piano_model`, `validate_piano_model`; `training/src/piano/PianoModelFile.jl`, v8–v11); reader `instruments_piano::model_file` (`PianoModelV8`, `PianoGolden`; v8–v11). Both apply the checks under *Validation*; keep the two lists equal. The engine: `instruments_piano::PianoEngine` ([[t-008-rust-engine-stage-1|T-008]], [[t-042-hammer-contact-onset|T-042]], [[t-067-rust-physical-engine|T-067]], [[t-060-phantom-partials|T-060]], [[t-092-uncoupled-strings|T-092]]), checked against the golden vectors for all model kinds. Committed models: `models/piano/salamander-c5/2026-12-18/` (v8 `measured-modal`, compiled into the shipped CLAP plugin), `models/piano/salamander-c5-physical/2026-12-10/` (v8 `physical`, CC BY 4.0, with bass `[phantom]` longitudinal modes, D5 residual knock, and T-057 mechanical noises), `models/piano/salamander-c5-physical-conv/2026-12-13/` (v9, a fitted stereo convolution board and its residual knock), `models/piano/salamander-c5-physical-uncoupled/2026-12-13/` (v10 `physical`, `strings = "uncoupled"`, `max_strings = 1`, `Q = 2` fitted fast/slow decays, passive sympathetic bridge, feed-forward board, refitted bass phantoms and knock), the four MIT literature pianos (`german-classical-piano-1`, `japanese-jazz-piano-1`, `parlour-grand-piano-1`, `studio-upright-piano-1`, `2026-12-21-r2`, v8 `physical` with first-principles synthetic `[attack]` (`step_s = 0.005`) and `[noises]` (`step_s = 0.01`, silent `pedal_breath`), [[t-117-literature-pianos-synthetic-knock-and-noises|T-117]]), and `models/piano/salamander-c5-literature/2026-12-21/` (v8 `physical` hybrid, CC BY 4.0). Earlier directories are in Git history (deleted per T-039 H5); a committed model directory never changes in place, a new fit gets a new directory and supersedes the old one.

### Precomputed hammer pulses (v11)

`models/piano/salamander-c5-physical-pulse/2026-12-14/` uses the coupled v8 physical fields at 48 kHz. Both loaders reject measured models, `strings`, `board_response` and `attack.fitted_for_board` in v11. Only v11 requires and accepts `hammer.pulse`, a finite nonnegative F32 tensor with disk axes [88 keys, 17 velocities, 480 samples]. Each row gives force in newtons from the strike sample through 10 ms, with zeros after separation. Keys ascend from A0. The MIDI knots are 1, all multiples of 8 through 120, and 127.

Julia simulates each strike from rest with the fitted hammer. Rust resamples linearly at coefficient preparation to the internal rate, preserving gaps between contacts and trimming trailing zeros. A strike restarts its key's pulse, interpolating linearly in MIDI velocity with endpoints held. The force drives the strings and bridge without a Newton solve. Level multiplies force, and soft travel changes the struck strings' weights. Felt stiffness, softening and the current string motion cannot change the recorded waveform. The residual knock and noises are unchanged. Julia regenerates the golden audio at 48 kHz using the same prescribed forces.

## Layout

```text
models/piano/<name>/<version>/
  manifest.toml         format, version, dimensions, rule parameters, sources, licence, provenance
  model.safetensors     all tables (below)
  golden.safetensors    test events and expected output (optional)
  LICENSE               per ADR-0007
  ATTRIBUTION.md        sources and credits
```

## Formats v8–v11: `measured-modal` and `physical`

v2 = v1 plus the hammer contact (`excitation.kind = "hann_contact"` and `key.contact_s`). v3 = v2 with `excitation.below_first_layer_db_per_velocity` (T-050 D1). v4 = v3 with the tilt below the first layer (T-035 D1 b, D3). v5 = v4 plus optional `[attack]` and `attack.*` (T-063). v6 = v5 plus optional `[noises]` and `noise.*` (T-057). v7 ([[t-067-rust-physical-engine|T-067]]) keeps `model = "measured-modal"` with v6's exact tables and semantics, adds `model = "physical"`, and extends `golden.safetensors` `events.kind` with continuous pedal and sostenuto events (kinds 5–7). **v8** ([[t-060-phantom-partials|T-060]]) keeps `measured-modal` unchanged and adds optional `[phantom]` + `phantom.*` bass longitudinal-resonator tables on `model = "physical"`. **v9** ([[t-070-model-variants-and-selector|T-070]]) adds the physical model's optional stereo `[board_response]` and `attack.fitted_for_board`. **v10** ([[t-092-uncoupled-strings|T-092]]) adds optional `strings = "coupled" | "uncoupled"` on `model = "physical"` (omitted means `"coupled"`). **v11** ([[t-091-precomputed-hammer-pulses|T-091]]) adds a prescribed force table to the v8 physical model.

### `model = "measured-modal"`

Each key has S "strings" that are the **fitted components** of each partial (T-007 H2: `prompt` at $f_n$, `slow` at $f_n$, `slow_partner` at $f_n + f_b$; since model 2026-12-07 also `fast` at $f_n$ for partials 1–2 only ([[t-062-fast-fourth-component|T-062]]): `string.n_partials` is 2 for it, and it is silent (excitation at the floor) at keys where it is not used), Q = 1 polarisation. A note-on adds a real **excitation** $10^{E/20}$ to each mode's complex state $z$; the mode rings at its frequency and decay; channel $c$ hears $\operatorname{Re}(G_c z)$. Hammer, mode shapes, bridge and radiation are all folded into $E$ and $G_c$ (T-007 H1).

**Mechanisms fixed by the format** (the manifest carries only their parameters):

- **Resonator:** per sample, in delta form, $z \mathrel{+}= (e^{(-\sigma + 2\pi i f)/f_s} - 1)\,z$, with $\sigma$ = `partial.decay`, or `partial.damped_decay` while damped.
- **Excitation** (`[excitation] kind = "hann_contact"`, T-042): $E$ from `partial.excite_db`, linear in dB in MIDI velocity between `velocity.layers`, held above the last layer, $E_1 + r\,d + s(k)\,d\,(\log_2 p - c)$ below the first, with $d = \max(\text{vel}, 0) - v_1 \le 0$ and $p$ the mode's partial number (its index on the P axis + 1): $r$ = `below_first_layer_db_per_velocity` ≥ 0 (0.36 dB per MIDI step, the fit 0.3598 rounded, on Salamander's layers v1–v3 by T-050: RMS 1.9 dB over 21 keys, where v2's guessed 40 dB/decade missed by 6 dB); $s(k)$ the tilt's slope at MIDI key $k$ in dB per octave of partial number per velocity step, linear between `below_first_layer_tilt_knots` (MIDI) with the values `below_first_layer_tilt_db_per_octave_per_velocity` ≥ 0 and held outside them (Salamander: 0.115, 0.323, 0.298, 0.117, 0 at MIDI 36, 48, 66, 78, 90, fitted by T-035 on v1–v3, RMS 2.3 dB/octave); $c$ = `below_first_layer_tilt_pivot_octaves` ≥ 0, the partial $2^c$ that keeps its level (0.244: partial 1.18, chosen so the level of harmonics 1–6 stays T-050's in the least-squares sense over keys and velocities; per key it moves by −3.2…+1.4 dB at velocities 13–40, mean −0.1). From the first layer up, $d = 0$ and v3's excitation is unchanged. The amplitude $a = 10^{E/20}$ is added to a second, **pending** state $u$ of each mode, not to $z$; the note-on starts the key's **contact** of $L = T_c f_s$ samples, $T_c$ from `key.contact_s` (linear in MIDI velocity between the layers, held outside). Per sample, after the output and the update of $z$ and $u$ (both with the mode's current coefficient, free or damped): during contact step $k$ (0 after the note-on's own sample), $r_k = 1 - C(1 - \tfrac{k+1}{L}) / C(1 - \tfrac{k}{L})$ with $C(x) = x - \sin(2\pi x)/(2\pi)$ (the running integral of a Hann pulse; $r = 1$ at the last step, $k + 1 \ge L$), then $z \mathrel{+}= r_k u$, $u \mathrel{-}= r_k u$; after contact $u = 0$. A single strike's mode is therefore $a\,p^n\,C(n/L)$: it rises to exactly the amplitude and phase an impulse gives, and from the end of contact on the output equals v1's. A **re-strike** adds to $u$ and restarts the contact (what is still pending follows the new pulse); a struck mode keeps what $z$ holds.
- **Output** (`[output] kind = "re_complex_gain"`): channel $c$ = $\sum_\text{modes} \operatorname{Re}(G_c z)$, $G_c$ = `partial.out_gain[c, …, 0] + i·[…, 1]`.
- **Attack** (`[attack] kind = "noise_bands"`, v5, optional, T-063): per channel $c$ and band $b$ (centre $f_b$ from `attack.band_hz`) a noise source and a filter, shared by all keys. The source is xorshift32 (shifts 13, 17, 5) seeded with $((\texttt{0x9E3779B9}\cdot i + \texttt{0x7F4A7C15}) \bmod 2^{32}) \mathbin{|} 1$, $i = 64c + b + 1$ (0-based $c$, $b$), its state $x$ mapped to $(2x/2^{32} - 1)\sqrt 3$ (uniform, unit variance). The filter is two identical RBJ band-pass sections (constant 0 dB peak, $Q = \sqrt{2^{1/3}}/(2^{1/3} - 1)$) in transposed direct form II, in `f64`, scaled to unit output power by $1/\sqrt{\sum h^2}$ over its impulse response (summed in tenths of a second until one adds less than $10^{-15}$ of the sum, at most 20 s). A band whose upper edge $f_b 2^{1/6}$ reaches $0.45 f_s$ is not played. A note-on (re)starts its key's **voice**: the band powers $P_{c,b}(t_j)$ at $t_j = j \cdot$ `step_s`, $j = 0 … T-1$, from `attack.power_db` in dB — linear over the keys between `attack.keys` (held outside), then over the velocity as the excitation (between the layers, held above the last, $+ r\,d$ below the first with the excitation's $r$, without the tilt), plus the note's level edit — linear in power between the points, and times $C(n/L)^2$ over the strike's hammer contact ($n$ samples since the note-on, 0 at its own sample; $L$ the contact's length in samples as the modes use it, the editor's factor included; $C$ the Hann rise of *Excitation*; none for $L \le 0$; [[t-065-attack-rises-with-the-contact|T-065]]); the voice is silent from $t_{T-1}$ on. Per sample and band the output adds $\sqrt{\sum_\text{voices} P_{c,b}(t)}$ times the scaled filter output; a sample with no voice sounding advances neither source nor filter. A reset restarts the sources from their seeds and the filters at rest. The attack is added before the output gain and is not part of the modes' linearity (a re-strike restarts the voice, with the new strike's contact).
- **Mechanical noises** (`[noises] kind = "noise_bands"`, v6, optional, T-057): shares the attack's per-channel, per-band xorshift32 + 2× RBJ biquad filterbank (`noise.band_hz` must equal `attack.band_hz` when both are present). Three noise voice groups run on `noises.step_s`: (1) **key release** (one voice per key, started on `NoteOff` of a held key, including under sustain and on undamped treble keys): `noise.release_power_db` interpolated linearly in dB over `noise.release_keys` (held outside), scaled in amplitude by $(1 - v_t) + v_t (v/127)^2$ (`release_vel_track`, $v$ the post-soft-pedal strike MIDI velocity) and attenuated by $\min(r_{\text{hold}}\,t_{\text{hold}}, r_{\max})$ dB (`release_hold_decay_db_per_s`, `release_max_hold_decay_db`) plus any per-note level edit in the engine; (2) **pedal down** (`noise.pedal_down_power_db`) and **pedal up** (`noise.pedal_up_power_db`, which also stops any active pedal-down noise voice). On pedal-down, every damped, non-held, non-caught, non-in-contact key also receives physical **string breath** excitation $10^{E_b/20}$ from `noise.pedal_breath_excite_db` (values $> -199$ dB) into its pending state $u$ over a Hann rise of `pedal_breath_rise_s` seconds (or directly into $z$ if `pedal_breath_rise_s == 0`), so the breath honours tuning, sustain and damping naturally without lighting up keys on the editor keyboard. Continuous sustain travel hysteresis and speed scaling live in the Rust engine; the golden event format keeps binary pedal-down/pedal-up events (speed gain = 1.0).
- **Damper:** a key's modes decay at `partial.damped_decay` while the key has a damper (`has_damper = 1`), is not held and the sustain pedal is up, and at `partial.decay` otherwise; the state is re-evaluated at every event.

### `manifest.toml`

Unknown fields are refused, so a typo cannot pass silently. Values of the Salamander model:

```toml
format = "piano-modal"
format_version = 8                  # bump on any change that alters meaning or shapes
model = "measured-modal"            # or "physical" (below)
name = "salamander-c5"
model_version = "2026-12-16"        # date of the fit, -rN for a revision of that date
units = "SI"                        # Hz, 1/s, s
reference_rate_hz = 48000           # all frequencies are below its Nyquist
keys = { first_midi = 21, count = 88 }
max_strings = 4                     # S
polarisations = 1                   # Q
max_partials = 60                   # P: the most partials any key has
velocity_layers = 6                 # V
channels = 2                        # C
channel_names = ["Salamander mic 1", "Salamander mic 2"]
components = ["prompt", "slow", "slow_partner", "fast"]   # one name per S
license = "CC-BY-4.0"               # ADR-0007: most restrictive source

[excitation]
kind = "hann_contact"               # v1: "impulse"
below_first_layer_db_per_velocity = 0.36
below_first_layer_tilt_knots = [36.0, 48.0, 66.0, 78.0, 90.0]                  # MIDI
below_first_layer_tilt_db_per_octave_per_velocity = [0.115, 0.323, 0.298, 0.117, 0.0]
below_first_layer_tilt_pivot_octaves = 0.244

[output]
kind = "re_complex_gain"

[damper]
placeholder = false                 # fitted (T-039); T-007's model had true …
                                    # … and damped_t60_s = 0.3, the placeholder's T60 (optional)

[[sources]]                         # name, license; optional author, url, sha256, attribution
name = "Salamander Grand Piano V3"
license = "CC-BY-3.0"

[fit]                               # commit, julia_manifest_sha256, tasks; optional loss
commit = "3b1c161…"
tasks = ["T-006", "T-037", "T-038", "T-007"]

[golden]                            # present exactly when golden.safetensors is
rate_hz = 48000
seconds = 2.0
max_abs_error_rel_peak = 1e-4       # tolerance relative to the output's peak
block_sizes = [1, 64, 513]

[attack]                            # v5, optional: present exactly when the attack.* tensors are
kind = "noise_bands"
step_s = 0.01                       # time between the envelope's points, in (0, 0.1]

[noises]                            # v6, optional: present exactly when the 6 noise.* tensors are
kind = "noise_bands"
step_s = 0.01                       # time between envelope points, in (0, 0.1]
release_vel_track = 0.82            # in [0, 1]
release_hold_decay_db_per_s = 2.0   # in [0, 20]
release_max_hold_decay_db = 12.0    # in [0, 60]
pedal_breath_rise_s = 0.03          # in [0, 0.2]

[tensors]                           # generated by the writer: dtype and shape of every tensor
```

### Tables in `model.safetensors`

Row-major, little-endian, with the Julia shape ([[model-pipeline|Model pipeline]]); indices below are 0-based in Rust, key $k$ is MIDI $21 + k$. K = 88.

| Tensor | Shape, dtype | Meaning |
| --- | --- | --- |
| `key.has_damper` | [K] `u8` | 1 if the key has a damper (Yamaha C5: none from F#6 up) |
| `string.n_partials` | [K, S] `u16` | valid partials per string, 1…P |
| `partial.freq_hz` | [K, S, Q, P] `f32` | $f_n$ per component (includes inharmonicity and the beat offset) |
| `partial.decay` | [K, S, Q, P] `f32` | free decay rate $\sigma_n$ (1/s) |
| `partial.damped_decay` | [K, S, P] `f32` | decay with the damper down; ≥ `decay`. Salamander: T-039's damper law at $f_n$, the same for the three components of a partial |
| `partial.excite_db` | [V, K, S, Q, P] `f32` | excitation $E$ (dB) per velocity layer |
| `partial.out_gain` | [C, K, S, Q, P, 2] `f32` | complex response $G_c$ (re, im) per channel; velocity-independent |
| `velocity.layers` | [V] `f32` | MIDI velocity of each layer, strictly increasing in (0, 127] |
| `key.contact_s` | [V, K] `f32` | hammer contact time $T_c$ (s) per layer and key, in (0, 0.01]. Salamander: T-042's law, 4 ms at A0 to 1 ms at C8, ×1.3 (quietest layer) to ×0.8 (loudest) |
| `attack.keys` | [K'] `u8` | v5, with `[attack]`: the sampled keys of the attack (MIDI, strictly increasing). Salamander: its 30 sampled keys |
| `attack.band_hz` | [B] `f32` | band centres (Hz), strictly increasing below the reference Nyquist. Salamander: 28 third octaves, 25 Hz–16 kHz |
| `attack.power_db` | [V, K', C, B, T] `f32` | band power (dB re unit-power noise) per layer, sampled key, channel, band and time point; finite, ≤ 60 dB, T ≥ 2. Salamander: T = 51 (0–0.5 s in 10 ms steps, the last point silent), fitted on the residual of the samples (T-012) by T-063, refitted from between the partials by T-108 |
| `noise.band_hz` | [B] `f32` | v6, with `[noises]`: band centres (Hz), strictly increasing in (0, `reference_rate_hz`/2); must equal `attack.band_hz` when `[attack]` is present |
| `noise.release_keys` | [Kr] `u8` | sampled MIDI keys of the key-release noise, strictly increasing in 21–108. Salamander: 30 keys (`21:3:108`) |
| `noise.release_power_db` | [Kr, C, B, Tr] `f32` | key-release band power (dB re unit-power noise) at velocity 127, hold 0 s; finite, ≤ 60 dB, Tr ≥ 2. Salamander: Tr = 26 (0–0.25 s, SFZ −37 dB) |
| `noise.pedal_down_power_db` | [C, B, Tpd] `f32` | pedal-down thump band power (dB); finite, ≤ 60 dB, Tpd ≥ 2. Salamander: Tpd = 51 (0–0.5 s, SFZ −20 dB, breath subtracted) |
| `noise.pedal_up_power_db` | [C, B, Tpu] `f32` | pedal-up thump band power (dB); finite, ≤ 60 dB, Tpu ≥ 2. Salamander: Tpu = 51 (0–0.5 s, SFZ −19 dB) |
| `noise.pedal_breath_excite_db` | [K, S, Q, P] `f32` | pedal-down physical string-breath excitation (dB); valid partials finite ≤ 60 dB (≤ −199 dB silent), invalid partials exact 0.0 |
| `curve.<name>.knots`, `curve.<name>.values` | [J] `f32` | smooth per-key curves the tables came from (tuning, $\log_{10} B$, decay laws, the damper law's `damper_a`, `damper_b`: $\log\sigma_d = a + b \log f$); documentation and editing, the engine uses the tables |

**Invalid partials** (index ≥ `n_partials`) are exactly zero in every table and never computed. Size of the Salamander model: 3.45 MB with six layers, attack and noises (T-057; 3.2 MB in v5, 2.3 MB with four layers), golden 0.8 MB.

### Golden vectors (`golden.safetensors`)

An event stream and the expected output of the Julia reference ([[t-007-modal-reference-piano|T-007]] H7: 25 events over 2 s at 48 kHz — notes across the keyboard at several velocities, a chord, a re-strike, releases with and without pedal, a key without damper, a velocity below the first layer; T-042: a re-strike and a release inside the hammer contact; T-035: two soft notes, A3 at velocity 15 and E1 at 8, both below the first layer until T-064, now only E1). Rust must match within `max_abs_error_rel_peak` at each of `block_sizes` (T-008).

| Tensor | Shape, dtype | Meaning |
| --- | --- | --- |
| `events.sample` | [E] `u32` | sample index (0-based), non-decreasing; events at a sample apply before its output |
| `events.kind` | [E] `u8` | 1 note-on, 2 note-off, 3 sustain pedal down, 4 pedal up, 5 sustain travel (`[0, 1]` in `velocity`), 6 soft travel (`[0, 1]`), 7 sostenuto (`[0, 1]`, `≥ 0.5` down) |
| `events.key` | [E] `u8` | MIDI key (21–108) for notes, 0 for pedal events |
| `events.velocity` | [E] `f32` | MIDI velocity in (0, 127] for kind 1; travel/state in [0, 1] for kinds 5–7; 0 for kinds 2–4 |
| `output` | [N, C] `f32` | expected output, N = `round(rate_hz · seconds)` (round-half-away in both Julia and Rust) |

### Validation

A model that fails any check is refused with an error, never half-loaded:

- **Structure (common):** `format = "piano-modal"`, `format_version` is 8, 9, 10 or 11 (checked before the other fields), `model ∈ {"measured-modal", "physical"}`; all manifest fields present with the right types, no unknown ones (strict per model kind); K = 88 from MIDI 21; dimensions positive; `channel_names` one per channel; `license` and `sources` (ADR-0007); every required table present with its dtype and shape, no other tensor than `curve.*` pairs (equal length ≥ 2, knots strictly increasing, finite); the manifest's `[tensors]` equal to the file's header; `[golden]` present exactly when `golden.safetensors` is; `[noises]` (optional) as above (`step_s` ∈ (0, 0.1], `release_vel_track` ∈ [0, 1], `release_hold_decay_db_per_s` ∈ [0, 20], `release_max_hold_decay_db` ∈ [0, 60], `pedal_breath_rise_s` ∈ [0, 0.2]).
- **Structure & values (`measured-modal`):** `components` one per string; `excitation.kind = "hann_contact"`, `output.kind = "re_complex_gain"`; `below_first_layer_db_per_velocity` finite in [0, 10]; `below_first_layer_tilt_knots` non-empty, strictly increasing in 21–108, `below_first_layer_tilt_db_per_octave_per_velocity` finite in [0, 10], `below_first_layer_tilt_pivot_octaves` finite in [0, log2 `max_partials`]; `[attack]` present iff the 3 `attack.*` tensors (`keys`, `band_hz`, `power_db` [V, K', C, B, T ≥ 2]) are present; `strings`, `[phantom]`, `phantom.*`, `[board_response]`, and `board_response.ir` forbidden. `has_damper` ∈ {0, 1}; 1 ≤ `n_partials` ≤ P; valid partials: 0 < `freq_hz` < `reference_rate_hz`/2, `decay` > 0, `damped_decay` ≥ `decay`, `excite_db` and `out_gain` finite and within `f32` amplitude bounds at layers and velocity 0; invalid partials exact 0; `velocity.layers` strictly increasing in (0, 127]; `key.contact_s` in (0, 0.01].
- **Structure & values (`physical`):** `max_strings` ∈ 1..=3, `polarisations = 2`, `channels = 2`, `soundboard_modes` > 0, `coupled_soundboard_modes` ≤ `soundboard_modes`; optional `strings ∈ {"coupled", "uncoupled"}` (v10 only; forbidden on v8/v9; `"uncoupled"` requires `coupled_soundboard_modes = 0`); `[velocity]` `0 < v_min < v_max`, `gamma > 0`; `[bridge]` `y0 ≥ 0`, `direct_gain` length `C` finite; `[attack]` present iff the 4 `attack.*` tensors (`velocities` [Va], `keys`, `band_hz`, `power_db` [Va, K', C, B, T ≥ 2]) are present, with `below_first_db_per_velocity` finite in [0, 10] and `attack.velocities` non-empty strictly increasing in (0, 127]; `[phantom]` (optional, v8) present iff the 5 `phantom.*` tensors (`n_modes` [K] `u8`, `freq_hz`/`sigma`/`gain` [K, R] `f32`, `parity` [K, R] `u8`) are present, with `kind = "longitudinal_modes"`, `max_modes` $R \in 1..=8$, `max_partial_hz ∈ (0, reference_rate_hz/2)`, `dc_block_hz ∈ (0, 100]`, per-key `n_modes[k] ≤ R`, active slots `0 < freq_hz < reference_rate_hz/2`, `sigma > 0`, `gain ≥ 0`, `parity ∈ {0, 1}`, and inactive slots exact 0. Per key: `has_damper` ∈ {0, 1}, `1 ≤ n_strings ≤ max_strings`, `modal_mass_kg > 0`, `strike_pos ∈ (0, 1)`, `width_ratio ∈ (0, 1)`, `pol_angle ∈ [0, π/2]`, `hammer_mass_kg > 0`, `felt_k > 0`, `felt_p > 1`, `felt_alpha ≥ 0`, `uc_felt_scale > 0`. Per string: `1 ≤ n_partials ≤ P` for `s < n_strings` and `0` for `s ≥ n_strings`. Valid partials: `0 < freq_hz < reference_rate_hz/2`, `sigma_int ≥ 0`, `sigma_damped ≥ sigma_int`, `bridge_gamma ≥ 0`; invalid partials exact 0. Soundboard: `0 < freq_hz < reference_rate_hz/2`, `sigma > 0`, `bridge_mu ≥ 0` for `m < coupled_soundboard_modes` and exact 0 beyond, `out_gain` finite.
- **Board response (physical v9+):** `[board_response]` and `board_response.ir` must appear together (forbidden on v8). The rate is a positive integer in Hz. Duration is positive and finite. The tensor has N rows and exactly two channels, with N ≥ 1 and N = `round(rate_hz · seconds)` (ties away from zero). Every tap is finite F32. An optional `attack.fitted_for_board` is `"modal"` or `"convolution"`; omission means `"modal"`.
- **Noises & attack values (both kinds):** `attack.keys` / `noise.release_keys` strictly increasing in 21–108, `attack.band_hz` / `noise.band_hz` strictly increasing in (0, `reference_rate_hz`/2) and equal when both exist, all `*_power_db` finite ≤ 60 dB, `noise.pedal_breath_excite_db` finite ≤ 60 dB on valid partials (≤ −199 dB silent; silent on `physical`) and exact 0 beyond `n_partials`.
- **Golden:** the five tensors with their dtypes and no others, equal event counts, events in time order and inside the output, kinds 1–7, note keys in 21–108 (0 for pedal events), note-on velocities in (0, 127] and kinds 5–7 travel in [0, 1], output finite with shape [N, C].

A partial or soundboard mode above a lower host rate's Nyquist is not an error: the engine culls it at `prepare` / `activate` (T-008, T-067). The modal coefficients are computed from continuous-time parameters. The optional board impulse response is resampled off the audio thread to the physical engine’s internal rate when it differs from the stored rate.

### `model = "physical"` (T-058 / T-067 / T-060 / T-070 / T-092)

Each key has `key.n_strings` ∈ {1, 2, 3} real strings and Q = 2 polarisations (vertical $q = 0$, horizontal $q = 1$), struck by a Hunt–Crossley nonlinear hammer ([[piano-05-the-hammer|05]], [[piano-06-bridge-and-soundboard|06]], [[t-058-physical-strings|T-058]]). With `strings = "coupled"` (default), strings couple via a passive resistive + modal bridge with real una corda; with `strings = "uncoupled"` (v10, [[t-092-uncoupled-strings|T-092]]), strings advance independently with fitted two-stage fast/slow decays, `coupled_soundboard_modes = 0`, and the resistive bridge runs only a self-term-subtracted passive sympathetic coupling on the low vertical modes when ≥ 2 keys are undamped. Bass keys optionally carry longitudinal resonators driven quadratically by per-string parity-split transverse slopes ([[piano-08-nonlinear-string|08]], [[t-060-phantom-partials|T-060]]).

**Manifest additions** (replacing `velocity_layers`, `components`, `[excitation]`, `[output]`):
- `strings` (optional, v10): `"coupled"` (default) or `"uncoupled"` (requires `coupled_soundboard_modes = 0`).
- `soundboard_modes` ($M$, e.g. 334), `coupled_soundboard_modes` ($M_c \le M$, e.g. 11; 0 when `strings = "uncoupled"`).
- `[velocity]`: `v_min`, `v_max`, `gamma` — hammer strike speed $v_H = v_{\min}(v_{\max}/v_{\min})^{(\text{vel}/127)^\gamma}$ (m/s).
- `[bridge]`: `y0` (flat resistive bridge admittance $Y_0$, s/kg), `direct_gain` ($[C]$, broadband bridge velocity to mic channels).
- `[phantom]` (optional, v8): `kind = "longitudinal_modes"`, `max_modes` ($R \in 1..=8$), `max_partial_hz` (transverse slope cutoff, further capped at $0.24 f_s$ in the engine for alias-freedom), `dc_block_hz` (1-pole DC blocker cutoff on the even channel, in `(0, 100]`).
- `[board_response]` (optional, v9): `rate_hz` and `seconds` describe the taps used by `board-conv`. The fitted Salamander response is stored at 48 kHz. The convolution runs at the string engine’s rate with no added latency and replaces the modal radiation and the direct path. The resistive bridge admittance remains `y0`.
- `[attack]` (optional): adds `below_first_db_per_velocity` (dB per MIDI step below `attack.velocities[0]`); played with $L = 0$ (no Hann rise, since the physical hammer already ramps the string onset). In v9, `fitted_for_board = "convolution"` selects the convolution board for `fitted` and requires `[board_response]` and `board_response.ir` at load time. The modal and feed-forward boards share the `"modal"` designation. A different board requires disabling the fitted attack or selecting an explicit replacement table. The T-070 Salamander knock refit uses only training keys, with dB interpolation between neighbouring training keys for the five frozen keys and constant extension from the highest training key to C8.

**Tables in `model.safetensors`** (K = 88, S = `max_strings` ≤ 3, Q = 2, P = `max_partials`, M = `soundboard_modes`, R = `phantom.max_modes` ≤ 8, C = 2):

| Tensor | Shape, dtype | Meaning |
| --- | --- | --- |
| `key.has_damper`, `key.n_strings` | [K] `u8` | damper presence {0, 1}; real strings per key (1–3) |
| `key.modal_mass_kg` | [K] `f32` | string modal mass $M_s$ (kg) |
| `key.strike_pos`, `key.width_ratio`, `key.pol_angle` | [K] `f32` | $x_0/L$, hammer width $w/L$, polarisation strike angle $\theta$ (rad) |
| `key.hammer_mass_kg`, `key.felt_k`, `key.felt_p`, `key.felt_alpha`, `key.uc_felt_scale` | [K] `f32` | Hunt–Crossley hammer ($m_H$, $K_H$, $p_H$, $\alpha_H$) and una corda felt softness scale |
| `string.n_partials` | [K, S] `u16` | valid partials per string (1…P for $s < n_s$, 0 beyond) |
| `partial.freq_hz`, `partial.sigma_int`, `partial.sigma_damped` | [K, S, Q, P] `f32` | mode frequency $f$ (Hz), intrinsic free decay $\sigma_{\text{int}}$ (1/s), damped decay $\sigma_d \ge \sigma_{\text{int}}$ (1/s) |
| `partial.bridge_gamma` | [K, S, Q, P] `f32` | mode-to-bridge coupling $\gamma = 2/(M_s Z_b)$ scaled by radiation share (1/(kg·s)) |
| `soundboard.freq_hz`, `soundboard.sigma`, `soundboard.bridge_mu` | [M] `f32` | soundboard modal frequency (Hz), decay (1/s), bridge coupling $\mu_m$ (0 for $m \ge M_c$) |
| `soundboard.out_gain` | [C, M, 2] `f32` | complex radiation gain `(re, im)` per channel and board mode |
| `board_response.ir` | [N, 2] `f32` | optional (v9): causal stereo force-to-mic response, sample-major, with channel order from the manifest |
| `phantom.n_modes` | [K] `u8` | optional (v8): longitudinal modes per key (`0..=R`; 0 on non-bass keys) |
| `phantom.freq_hz`, `phantom.sigma`, `phantom.gain` | [K, R] `f32` | optional (v8): longitudinal mode frequency (Hz), decay (1/s), coupling gain (0 beyond `n_modes`) |
| `phantom.parity` | [K, R] `u8` | optional (v8): `0` even ($S_+^2 + S_-^2$), `1` odd ($2S_+S_-$) (0 beyond `n_modes`) |
| `attack.velocities`, `attack.keys`, `attack.band_hz`, `attack.power_db` | [Va], [K'], [B], [Va, K', C, B, T] | optional D5 residual parametric knock (`Va` velocity knots) |
| `noise.*` | same 6 tensors as `measured-modal` | optional T-057 key-release and pedal noises (`pedal_breath_excite_db` silent `≤ −199` dB) |
| `curve.log10_B.*`, `curve.cents_et.*` | [J] `f32` | per-key inharmonicity and recorded tuning curves (used by `tuning.rs`) |

Size of `models/piano/salamander-c5-physical/2026-12-10/`: 2.8 MB `model.safetensors` (15,930 string modes, 334 soundboard modes, 96 bass longitudinal phantom modes across `A0–G#2`, D5 knock, T-057 noises), 751 KB `golden.safetensors` (27 events over 2 s including bass *ff* phantom notes, una corda, half-pedal, sostenuto, sympathetic resonance, and releases).
