---
title: "Piano 13 — Real-time implementation: from equations to a CLAP plugin"
---
# Piano 13 — Real-time implementation: from equations to a CLAP plugin

> [!tip] Builds on
> all pages before. Cost and quality levels: [[piano-14-computational-cost|Piano 14]]. Code lives in `crates/piano` on `crates/dsp` ([[adr-0002-dsp-core-independent-of-the-plugin-framework|ADR-0002]]), the plugin on clack ([[adr-0001-clap-first-with-clack|ADR-0001]]), the GUI on egui ([[adr-0006-gui-with-egui|ADR-0006]]). Parameters come from the [[piano-model-file|piano model file]]; how it is tested: [[testing-and-evaluation|Testing and evaluation]].

## Three numerical methods for the strings

| Method | How | Strengths | Weaknesses |
| --- | --- | --- | --- |
| **Digital waveguide** ([[piano-02-digital-waveguide\|02]]) | delay lines + loop filters | cheapest per string; cost independent of partial count | inharmonicity needs dispersion filter cascades; per-partial decays need high-order filters; fitting data to filters is indirect |
| **Modal synthesis** | one damped oscillator per partial, coupled to hammer and bridge through mode shapes | fitted $f_n$, $\sigma_n$ plug in directly; exact inharmonicity; trivially parallel (SIMD); differentiable in Julia with the same structure | cost ∝ number of partials (bass notes have many) |
| **Finite differences** (Bilbao; Chabassier et al.) | discretise the PDEs in space and time | most physical: nonlinear string, full coupling | expensive; stability conditions; hard to fit |

**Choice: modal synthesis** for the strings, as in Bank, Zambon & Fontana (2010). It matches how we fit ([[piano-12-fitting-to-recordings|page 12]]): the Julia model and the Rust model are the same set of resonators, so golden vectors compare like with like.

## 88 key states, not a voice pool

A sample player allocates a *voice* per note-on and steals old ones. A piano has **88 fixed sets of strings**, and that difference is audible: striking a key whose strings still vibrate hits a *moving* string — the new excitation adds to (or partly cancels) the existing vibration, and with the coupled hammer the felt meets a string that is already moving. Repeated notes, trills and pedalled passages depend on it.

So the engine holds **one `KeyState` per key**, created at `activate` and never allocated again:

```text
KeyState
  strings[1..3]        per string: partials (complex states, coefficients) per polarisation
  hammer               position, velocity, in-contact flag (stage 2)
  damper               position 0..1 (key and pedals combined), current damping per partial
  active               false when every partial is below the cut-off → skipped entirely
```

"Voice management" becomes **activity tracking**: a key is computed only while it is audible; a key at rest costs nothing. The worst case is bounded (88 keys) and needs no stealing; the [[testing-and-evaluation|benchmark]] must show it fits the CPU budget in pedalled passages ([[problem-log|P-004]]).

The same key states serve **sympathetic resonance** ([[piano-09-dampers-pedals-sympathetic|page 09]]): when the pedal lifts the dampers, the bridge signal drives the low partials of *all* undamped keys — no separate resonator bank, and a key excited sympathetically and then struck continues from that state.

## Strings are represented separately

A note has one, two or three strings, each with two polarisations ([[piano-07-unisons-and-coupled-strings|page 07]]). Stage 1 could fold them into "mode pairs" per partial, but that loses what later stages need: **una corda** strikes only some strings; bridge coupling acts per string; unison detune is a per-string tuning. So the data and the engine keep the axis **key × string × polarisation × partial** from the start ([[piano-model-file|model file]]); stage 1 simply fills it from the fitted mode pairs.

## One partial as a resonator — and its precision

A damped mode with frequency $f_n$ and decay $\sigma_n$ is computed as a **complex one-pole** (equivalently the *coupled form*): the state is a complex number $z_n$ rotated and shrunk each sample,

$$
z_n[k] = p_n\, z_n[k-1] + g_n\,F[k],\qquad p_n = e^{(-\sigma_n + i\,2\pi f_n)/f_s},
$$

and the mode's displacement is $\operatorname{Re} z_n$. That is 4 multiplies and 4 adds per sample in real arithmetic, and it maps well onto SIMD (real and imaginary parts as separate arrays).

**Why not the textbook two-pole** $y[k] = 2r\cos\theta\,y[k-1] - r^2 y[k-2] + x[k]$? Its frequency hides in $\cos\theta$, which for low notes is extremely close to 1. For A0 (27.5 Hz) at 48 kHz, $\theta \approx 0.0036$, and $2r\cos\theta \approx 1.99998$; in `f32` the nearest representable values near 2 are about $1.2\cdot10^{-7}$ apart, which moves $\theta$ by about $3\cdot10^{-5}$ — **roughly 0.25 Hz, i.e. ~16 cents** at 27.5 Hz. The complex one-pole stores $r\sin\theta \approx 0.0036$ with full relative precision, so the frequency stays exact; the decay ($|p_n| \approx 0.99999$ for a 20 s T60) is accurate to well under 1 % in `f32`.

**The decay needs one more step** (measured in [[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]]): $|p_n| \approx 1 - 7\cdot10^{-6}$ for that partial, and `f32` resolves numbers near 1 only to $6\cdot10^{-8}$, so storing $p_n$ moves the decay rate by up to 0.8 % (at 96 kHz) — 5 % of amplitude after 20 s. The **delta form** stores $c_n = p_n - 1$ instead (small, so with full relative precision) and updates

$$
z_n[k] = z_n[k-1] + c_n\, z_n[k-1] + g_n\,F[k],
$$

which is as accurate as `f64` (errors below 0.01 %) and costs the same with FMA ($r + c_r r - c_i\,i$ is two FMAs). $c_n$ is computed without cancellation as $e^{x}-1$ with `exp_m1`.

**Rule:** complex one-pole in `f32`, **delta form**; a unit test checks a 27.5 Hz partial with a 20 s T60 for frequency (≤ 0.1 cent) and decay (≤ 1 %) after 20 s at 44.1, 48 and 96 kHz (`crates/piano/src/dsp/resonator.rs`, from the spike). No `f64` octave is needed; it would cost 2× there.

**Sample-rate independence:** $p_n$ and $g_n$ are computed from the physical $f_n$, $\sigma_n$ at `activate` for the host's sample rate — the same principle as the continuous-time SSMs in the [[model-pipeline|Model pipeline]].

## Cost estimate

- Partials per string: everything below ~10 kHz and above the noise floor — a few in the top octave, up to a few hundred in the lowest bass.
- Typical load in pedalled music: tens of active keys, not 88; dead partials are culled as they fall 90+ dB below their peak.
- Order of magnitude without any savings: 50 active keys × 2 strings × 100 partials × 2 polarisations ≈ 20,000 complex one-poles × 48,000 samples × 8 flops ≈ **8 GFLOP/s** — an upper bound. With culling, merged high partials and a frequency cap the estimate for the *High* quality level is ~1 GFLOP/s average, ~2.4 GFLOP/s peak: see [[piano-14-computational-cost|Piano 14]] for the cost breakdown and the quality levels.
- **Measured** ([[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]]): the SIMD kernel below advances one resonator by one sample in **~0.07 ns** on an AVX-512 core (~0.1 ns with AVX2), about 300,000 resonators in real time per core. The 50-key case (8,840 resonators with realistic partial counts) takes **3–6 % of one core**, Ultra's worst case ~6–8 %. The CPU risk ([[problem-log|P-004]]) is retired for the desktop; on the **Raspberry Pi 3** ([[standalone-and-remote-control|Standalone and remote]]) the same kernel measures ~2.25 ns (~33× the AVX-512 core, not the old ~5× projection): High and below fit one core, Ultra needs threads ([[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]] §4).

## SIMD on stable Rust

`std::simd` is still nightly-only, and the toolchain is pinned to stable ([[toolchain|Toolchain]]). **Decided by [[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]]: `pulp`**, with its `x86-v4` feature (AVX-512 where present, AVX2+FMA otherwise, NEON on aarch64), and an explicit kernel that keeps **4 vectors of partials in flight** for the whole block (64 partials on AVX-512). It was 2.5–3× faster than plain loops or `wide` at the baseline target a plugin ships with, which cannot use AVX at all without runtime dispatch. The options that were compared:

| Option | For | Against |
| --- | --- | --- |
| auto-vectorisation of plain loops over SoA slices | no dependency; often enough for simple recurrences across partials | fragile: a small change can silently de-vectorise; verify in the benchmark |
| `wide` | simple portable `f32x8` types | fixed width; no runtime dispatch |
| `pulp` | runtime dispatch to AVX2/AVX-512/NEON from one source | more abstraction |

Layout regardless of option: **structure of arrays**, partials of a string contiguous, real/imag/coefficients in separate aligned arrays, active partials compacted so loops run over dense ranges.

Kernel shape (from the spike): the loop over samples runs *inside* the loop over partial groups, so a group's states stay in registers for the block, and the output is accumulated per sample as vectors (one horizontal sum per sample per block). Every sample depends on the previous one, so one vector alone is latency-bound; several independent vectors fill the FMA pipelines. Two traps: helper code inside pulp's `with_simd` must be generic `#[inline(always)]` functions, not closures, or it is not inlined into the `#[target_feature]` context and every SIMD op becomes a call (25× slower); and the audio thread must set **flush-to-zero / denormals-are-zero** — subnormal states made the kernel 130–220× slower.

## Changing parameters while playing

Some controls are cheap to apply per sample; others change thousands of coefficients.

| Class | Examples | How |
| --- | --- | --- |
| **smoothed, per sample** | output gain, mic blend, noise levels, sympathetic amount, pedal and damper positions | parameter smoothing on the audio thread |
| **cheap per key, at the next strike** | hammer hardness, strike position, velocity curve | read at note-on |
| **recompute** | tuning (A4, stretch, unison detune), inharmonicity scale, decay scale, model switch | compute a new coefficient set on a background thread, hand it to the audio thread through a lock-free single-slot exchange; the audio thread swaps pointers between blocks and **never frees** — the old set goes back to the background thread for deallocation |

Recomputing the full set (88 keys × ≤ 3 strings × 2 polarisations × up to a few hundred partials) is milliseconds of work, fast enough for interactive tuning without blocking the audio thread.

**Built ([[t-016-parameter-changes-and-coefficient-swap|T-016]], [[t-029-quality-levels-and-cost-settings|T-029]]):** the recompute path runs in `crates/piano` for tuning, voicing, edits, and quality levels: a worker thread per engine polls requests every 5 ms (and wakes immediately via a main-thread `Condvar` on CLAP offline mode changes) and builds `CoeffSet` / `PhysicalCoeffSet`; two wait-free `rtrb` rings carry new sets to the audio thread and retired sets back. In-place parameter changes swap between blocks without clicking; layout or internal-rate changes (T-016 D6, T-029) swap immediately when silent or offline, and otherwise fade out over 20 ms while preserving pedals/held keys and replaying strikes arriving during the fade, with smooth ramp-back if reverted mid-fade.

**Pedals ([[t-010-pedals|T-010]])** take the *smoothed* row: no recompute. Each chunk of at most 512 samples a key runs on its free or damped coefficients, or on a blend $(1-w)\,c_\text{free} + w\,c_\text{damped}$ written for that chunk (one multiply-add per mode), with $w$ from the key, the sustain travel and the sostenuto. The soft pedal reads a per-key strike-level table in the `CoeffSet` at the strike.

## Soundboard convolution without latency

The radiation responses ([[piano-06-bridge-and-soundboard|page 06]], two virtual mics) are a few hundred ms long. Plain FFT convolution adds one block of latency. **Non-uniformly partitioned convolution** (a short direct-form head, growing FFT partitions after it; Gardner 1995) gives zero added latency at modest CPU; it has to be written or adopted. Fallback: uniform partitions with the latency reported to the host through CLAP's latency extension.

## Velocity and tuning

The measured piano shapes velocity at each strike before interpolating its excitation layers. It defaults to the recording's tuning and can compute stretched octaves from the fitted B curve, with historical temperaments available on either base. Tuning edits use the coefficient worker and apply to ringing notes at a block boundary. [[t-018-velocity-and-tuning|T-018]]

The physical model design uses the following mapping and default tuning.

- **Velocity mapping:** MIDI velocity (or the high-resolution CLAP note velocity) → hammer speed in m/s by a curve $v_H = v_\text{min}\,(v_\text{max}/v_\text{min})^{\text{vel}}$ with user-adjustable range and shape. For validation on MAESTRO the curve is calibrated against the Disklavier's velocity-to-loudness behaviour ([[piano-12-fitting-to-recordings|page 12]]).
- **Tuning:** for the physical model the default is a **stretched equal temperament computed from the model's own $B$ values** (a measured model defaults to its recorded tuning, [[t-018-velocity-and-tuning|T-018]] D3) (octaves matched on the 2nd partial of the lower note, [[piano-04-stiffness-and-inharmonicity|page 04]]), so octaves don't beat. Options: A4 reference, stretch amount, historical temperaments, Scala `.scl`/`.kbm` and MTS-ESP for microtuning ([[t-049-mts-esp-and-scala|T-049]]: one ratio per key, so inharmonicity and unison beats stay as measured; an MTS-ESP master is polled by the coefficient worker every 5 ms). A tuning change is a *recompute* (table above).

## Threads

The engine runs on one thread by default; [[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]] measured Ultra's dense pedalled passage at 6–8 % of one desktop core. On the Raspberry Pi 3 it does not fit one core (Ultra's peak 1.4 cores, T-011 §4), so [[t-024-multithreading-across-keys|T-024]] splits the keys (`parallel.rs`): in the plugin through **CLAP's thread-pool extension** (the host runs our jobs on its audio worker threads), in the standalone app on `RealTimePool`'s own workers (`PianoEngine::set_threads`). In the measured core each key's independent modes and the compact sympathetic bridge are separate tasks per chunk, summed in fixed order, so the output does not depend on scheduling. The physical core's bridge couples all keys every sample; it needs a barrier per sample, which CLAP forbids, so it uses only `RealTimePool`.

## Structure in `crates/piano`

`PianoEngine` (`engine.rs`, a `Processor`) dispatches internally between the measured-modal core (built by [[t-008-rust-engine-stage-1|T-008]] through [[t-057-mechanical-noises|T-057]]) and the physical core (`physical/`, built by [[t-067-rust-physical-engine|T-067]]), both loaded from `PianoModelV8` (`model_file.rs`) and sharing `tuning.rs`, `edits.rs`, `attack.rs`, `noises.rs`, `exchange.rs` (generic `Worker<T>`), and `ftz.rs` (`DenormalGuard`).

```text
crates/piano/src/dsp/      (resonator.rs, resample.rs, parallel.rs, ftz.rs are in crates/dsp/src/)
  model.rs          measured-modal layout (SoA per key) from PianoModelV8
  coeffs.rs         measured CoeffSet: per-sample-rate coefficients; built off the audio thread
  key.rs            measured KeyState: damper, contact, activity
  resonator.rs      complex one-pole banks (pulp SIMD), precision tests
  sympathetic.rs    measured passive resistive bridge on compact sympathetic prefix (T-056)
  attack.rs         shared 28-band RBJ noise filterbank (T-063 attack + T-057 noises)
  noises.rs         continuous pedal noise tracker + hysteresis (T-057)
  tuning.rs         stretch from B, temperaments, Scala, MTS-ESP (T-018, T-049)
  edits.rs          per-note and per-string edits (T-047, T-068)
  quality.rs        QualityLevel, QualityProfile, QualitySettings, AdaptiveController (T-029)
  resample.rs       zero-alloc 32/16-tap Kaiser polyphase upsamplers for rate cap & ¼-rate symp (T-029)
  parallel.rs       ExternalPoolHandle (CLAP thread-pool), RealTimePool, LPT partition (T-024)
  measured_tasks.rs measured core's per-key and bridge tasks (T-024)
  exchange.rs       generic wait-free rtrb coefficient swap + background Worker<T> (T-016, T-029)
  engine.rs         PianoEngine facade: measured core + internal dispatch to physical/
  physical/         coupled physical piano engine (T-058, T-067):
    model.rs          PhysicalModelData from PianoModelV8 (15,930 string + 334 board modes)
    hammer.rs         velocity-to-speed law, real una corda weights, f64 Hunt–Crossley Newton solver
    coeffs.rs         PhysicalCoeffSet: exact f32 contractive trapezoidal coeffs + tuning/edits
    tasks.rs          per-sample string tasks on dedicated workers (T-024)
    kernel.rs         pulp SIMD f32 string/board kernels (single-dispatch per 64-sample chunk)
    engine.rs         PhysicalEngine: global passive bridge, coupled/FF board, pedals, noises
```

Real-time rules from [[plugin-formats|Plugin formats]] apply to both cores: everything preallocated at `prepare`/`activate`, nothing allocated, freed or locked in `process`, `#![deny(unsafe_code)]`.

**Measured desktop CPU ([[t-067-rust-physical-engine|T-067]], 8 demo pieces = 594.5 s stereo 48 kHz, 64-sample blocks, release build):** `measured-modal` takes **6.7 %** of one core (14.9× real-time); `physical` (15,930 string modes + 334 soundboard modes + coupled Newton hammer + full 88-key passive sympathetic bridge) takes **24.9 %** of one core (**4.0× real-time**).

## Stages

1. **Stage 1 — "it sounds like a piano":** (done: *measured modal* reference [[t-007-modal-reference-piano|T-007]] … [[t-065-attack-rises-with-the-contact|T-065]], still shipped in the CLAP plugin) 88 key states with fitted components, Hann-contact excitation, dampers, stereo complex gains, stretched tuning, parametric attack, mechanical noises.
2. **Stage 2 — "it plays like a piano":** (done in `crates/piano` for `physical`, [[t-058-physical-strings|T-058]] & [[t-067-rust-physical-engine|T-067]]) coupled nonlinear Hunt–Crossley hammer, passive resistive + modal bridge with two-way string coupling and full sympathetic resonance, continuous sustain/half-pedal and sostenuto, real una corda (string weights + felt softness), refitted D5 residual knock and T-057 mechanical noises. Phantom partials (T-060) and differentiable refinement before switching the shipped plugin (T-061) remain.
3. **Stage 3 — refinements:** phantom partials (T-060), differentiable refinement (T-061), inspector *String* scope (T-068), frequency-dependent half-pedalling, duplex, multithreading if needed on Pi.
