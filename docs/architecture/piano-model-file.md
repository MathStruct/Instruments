---
title: "Piano model file — the contract between the Julia fit and the Rust engine"
---
# Piano model file — the contract between the Julia fit and the Rust engine

The piano's instance of the general model file of [[model-pipeline|Model pipeline]] ([[adr-0003-julia-trains-rust-infers-via-safetensors|ADR-0003]]). Julia writes it ([[piano-12-fitting-to-recordings|Piano 12]]); Rust reads and validates it ([[piano-13-real-time-implementation|Piano 13]]). Anything not in this file is not part of the model. The current format is **v6**: the stage-1 *measured modal* model of [[t-007-modal-reference-piano|T-007]] in the layout of v1 ([[t-015-piano-model-file-v1|T-015]]), with the hammer contact of [[t-042-hammer-contact-onset|T-042]] replacing v1's impulse excitation (v1 made every note click), and since [[t-050-shaped-velocity-response|T-050]] a level below the first layer that is linear in velocity, fitted on Salamander's soft layers (v2 had a guessed 40 dB per decade), and since [[t-035-velocity-timbre|T-035]] a spectral tilt there too: softer than the first layer, a note gets darker, as Salamander's v1–v3 are (v3 played the first layer's spectrum, only quieter); v5 added an optional **parametric attack** ([[t-063-parametric-attack|T-063]]): after each strike, the knock and ring as noise in third-octave bands per mic, following measured envelopes; **v6** adds optional **mechanical noises** ([[t-057-mechanical-noises|T-057]]): key-release, pedal-down and pedal-up band-noise envelopes sharing the attack's filterbank, plus physical pedal-down string "breath" excitation on damped low partials.

**Code:** writer and validator `InstrumentsTraining.PianoModelFile` (`write_piano_model`, `validate_piano_model`; `training/src/PianoModelFile.jl`, v6 only); reader `instruments-model-format` (`crates/model-format`: `piano::PianoModelV6`, `piano::PianoGolden`; v6 only). Both apply the checks under *Validation*; keep the two lists equal. The engine: `instruments_dsp::PianoEngine` ([[t-008-rust-engine-stage-1|T-008]], the contact: [[t-042-hammer-contact-onset|T-042]]), checked against the golden vectors. The model: `models/piano/salamander-c5/2026-12-08/` (v6 with T-057's mechanical noises on top of T-065's attack onset, T-064's six layers at MIDI 13.5 and 30.5 below v4–v16, and S = 4 with T-062's fast component; earlier directories `2026-12-07-r4/` … `2026-12-04/` are in Git history, deleted from the tree per T-039 H5 so only the active model is tracked). The engine's shared noise filterbank: `instruments_dsp::piano::attack`; a committed model directory never changes in place, a new fit gets a new directory and supersedes the old one.

## Layout

```text
models/piano/<name>/<version>/
  manifest.toml         format, version, dimensions, rule parameters, sources, licence, provenance
  model.safetensors     all tables (below)
  golden.safetensors    test events and expected output (optional)
  LICENSE               per ADR-0007
  ATTRIBUTION.md        sources and credits
```

## Format v6: the measured modal model with hammer contact, attack and mechanical noises

v2 = v1 plus the hammer contact: `excitation.kind = "hann_contact"` and the table `key.contact_s`. v3 = v2 with `excitation.below_first_layer_db_per_velocity` in place of `below_first_layer_db_per_decade` (T-050 D1). v4 = v3 with the tilt below the first layer: `excitation.below_first_layer_tilt_knots`, `below_first_layer_tilt_db_per_octave_per_velocity` and `below_first_layer_tilt_pivot_octaves` (T-035 D1 b, D3). v5 = v4 plus the optional `[attack]` table and `attack.*` tensors (T-063). v6 = v5 plus the optional `[noises]` table and `noise.*` tensors (T-057; *Mechanical noises* below). Everything else means what it meant in v1.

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
format_version = 6                  # bump on any change that alters meaning or shapes
model = "measured-modal"            # a later version adds "physical"
name = "salamander-c5"
model_version = "2026-12-08"        # date of the fit, -rN for a revision of that date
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
| `attack.power_db` | [V, K', C, B, T] `f32` | band power (dB re unit-power noise) per layer, sampled key, channel, band and time point; finite, ≤ 60 dB, T ≥ 2. Salamander: T = 51 (0–0.5 s in 10 ms steps, the last point silent), fitted by T-063 on the residual of the samples (T-012) |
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
| `events.kind` | [E] `u8` | 1 note-on, 2 note-off, 3 sustain pedal down, 4 pedal up |
| `events.key` | [E] `u8` | MIDI key (21–108) for notes, 0 for pedal events |
| `events.velocity` | [E] `f32` | MIDI velocity of a note-on, fractional allowed (CLAP), in (0, 127] |
| `output` | [N, C] `f32` | expected output, N = `rate_hz · seconds` |

### Validation

A model that fails any check is refused with an error, never half-loaded:

- **Structure:** `format`, `format_version = 6` (v1–v5 are refused, naming the version), `model`; all manifest fields present with the right types, no unknown ones; K = 88 from MIDI 21; dimensions positive; `channel_names` and `components` one per channel and string; `excitation.kind`, `output.kind` as above; `format_version` an integer and checked before the other fields (an older manifest is refused for its version); `below_first_layer_db_per_velocity` finite and in [0, 10]; `below_first_layer_tilt_knots` a non-empty, strictly increasing list of MIDI keys 21–108, `below_first_layer_tilt_db_per_octave_per_velocity` one finite value in [0, 10] per knot (the bounds keep the engine's `f32` tables finite), `below_first_layer_tilt_pivot_octaves` finite and in [0, log2 `max_partials`]; `license` and `sources` (ADR-0007); every table present with its dtype and the shape the dimensions give, no other tensor than `curve.*` pairs (equal length ≥ 2, knots strictly increasing, finite); the manifest's `[tensors]` equal to the file's header; `[golden]` present exactly when the golden file is; `[attack]` present exactly when the three `attack.*` tensors are, with `kind = "noise_bands"` and `step_s` in (0, 0.1], `attack.keys` `u8` and `attack.band_hz` `f32` non-empty vectors, `attack.power_db` `f32` of shape [V, K', C, B, T ≥ 2]; `[noises]` present exactly when the six `noise.*` tensors are, with `kind = "noise_bands"`, `step_s` in (0, 0.1], `release_vel_track` in [0, 1], `release_hold_decay_db_per_s` in [0, 20], `release_max_hold_decay_db` in [0, 60], `pedal_breath_rise_s` in [0, 0.2], and exact tensor shapes/dtypes as above.
- **Values:** `has_damper` ∈ {0, 1}; 1 ≤ `n_partials` ≤ P; for valid partials 0 < `freq_hz` < `reference_rate_hz`/2, `decay` > 0 and finite, `damped_decay` ≥ `decay` and finite, `excite_db` and `out_gain` finite; each mode’s excitation amplitude is within the `f32` limit at the stored layers and at the velocity-zero endpoint of the extrapolation; invalid partials zero; `velocity.layers` as above; every `key.contact_s` finite and in (0, 0.01] s; `attack.keys` strictly increasing within 21–108, `attack.band_hz` strictly increasing within (0, `reference_rate_hz`/2), `attack.power_db` finite and at most 60 dB; `noise.band_hz` strictly increasing within (0, `reference_rate_hz`/2) and equal to `attack.band_hz` when both exist, `noise.release_keys` strictly increasing within 21–108, `noise.release_power_db`/`pedal_down_power_db`/`pedal_up_power_db` finite and at most 60 dB, `noise.pedal_breath_excite_db` finite and at most 60 dB on valid partials and exact 0.0 beyond `n_partials`.
- **Golden:** the five tensors with their dtypes and no others, equal event counts, events in time order and inside the output, kinds 1–4, note keys on the keyboard, note-on velocities in (0, 127], output finite with shape [N, C].

A partial above a lower host rate's Nyquist is not an error: the engine culls it at `activate` (T-008). Partial tables are rate-independent; the format has no sampled tables, so nothing is resampled ($T_c$ is a time, converted at the engine's rate).

The physical model below becomes format v7 (v5 is the parametric attack, T-063; v6 is mechanical noises, T-057).

## Planned: the physical model

When [[piano-13-real-time-implementation|Piano 13]]'s physical stage 1 replaces the measured excitation and gains (T-035 hammer felt and strike position, T-012 soundboard responses, T-010), `model = "physical"` adds real strings and polarisations on the S and Q axes and these tables; until then they are not part of any format:

| Tensor | Shape | Meaning |
| --- | --- | --- |
| `key.n_strings` | [K] `u8` | strings per key (1–3) |
| `key.strike_pos` | [K] | $x_0/L$ |
| `key.hammer_mass`, `key.felt_k`, `key.felt_p`, `key.felt_alpha` | [K] | hammer ([[piano-05-the-hammer\|05]]); stage 2 |
| `partial.gain` | [K, S, Q, P] | coupling of the hammer force into the mode (mode shape at $x_0$, polarisation share) |
| `partial.bridge_gain` | [K, S, Q, P] | contribution of the mode to the bridge force |
| `hammer.velocities`, `hammer.pulse` | [V], [V, K', N] | precomputed force pulses (stage 1) for K' key regions, at `reference_rate_hz` |
| `soundboard.ir` | [C, M] | radiation responses per virtual mic channel ([[piano-06-bridge-and-soundboard\|06]]) |
| `noise.<kind>` | [N] | key, knock, damper, pedal excitations ([[piano-10-mechanical-noises\|10]]) |

Sampled tables (pulses, IRs, noises) will be **resampled at `activate`** when the host rate differs from `reference_rate_hz`. Sizes: a partial table at P = 400, S = 3, Q = 2 is 0.8 MB; Git LFS if a model exceeds a few MB. Rust supports the current `format_version` only and states which one it needs.
