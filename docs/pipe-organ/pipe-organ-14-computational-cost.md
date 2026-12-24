---
title: "Pipe organ 14 — Computational cost: where the effort lies, where it can be saved, and quality levels"
---
# Pipe organ 14 — Computational cost: where the effort lies, where it can be saved, and quality levels

> [!important] What this page is for
> A first **cost model** of the physical organ, before anything is built or measured: which parts cost CPU, which savings cost little quality, and a draft of **quality levels**. The per-pipe costs are flop counts of the structures on [[pipe-organ-13-real-time-implementation|page 13]]; the times are scaled from the piano's measurements ([[piano-14-computational-cost|Piano 14]], [[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]]) and are **estimates** until a spike measures a pipe kernel. Whoever measures replaces the numbers here.

## First measurement

The first version takes about 0.1 % of a 2.1 GHz Xeon core per sounding pipe at 48 kHz, plus about 1 % for the room. Details: [[o-004-organ-engine|O-004]]. The estimates below stay until the Pi 3 is measured ([[o-010-timing-on-the-raspberry-pi-3|O-010]]); the quality levels are not built.

## The unit of cost: the pipe-sample

One physical pipe advanced by one sample, in flops (rough counts):

| Part | Flue pipe | Reed pipe | Measured pipe |
| --- | --- | --- | --- |
| bore: delay read/write, fractional delay, loop filter | ~15 | ~15 | — |
| exciter: jet delay, $\tanh$, drive, vortex loss / tongue, flow junction | ~25 | ~30 × oversampling (2–4) | — |
| noise source and shaping | ~8 | ~4 | ~8 |
| foot pressure from the channel | ~5 | ~5 | ~3 (attack envelope) |
| periodic waveform (interpolated wavetable read) | — | — | ~6 |
| radiation filters and virtual-mic taps (2 mics) | ~15 (two sources) | ~8 | ~8 |
| **total** | **~70** | **~120–190** | **~25** |

So one physical flue pipe costs about as much as **7 resonators** of the piano (10 flops each, [[piano-14-computational-cost|Piano 14]]), a reed 12–20, a measured pipe 2–3. The pipe kernel vectorises **across pipes** (all pipes of a rank share the structure, with different delay lengths), but delay lines of different lengths mean gathers, so a pipe-sample will not vectorise as well as the piano's resonator banks. The wind networks (a few states per division and per channel), the swell filters and the event handling are small beside the pipes.

## Where the effort lies: registration, not polyphony

The cost is **sounding pipes**: keys held × ranks drawn (a mixture counts as III–VI ranks) × coupled divisions, plus the pipes still ringing after release. Three passages:

| Passage | Registration | Sounding pipes | GFLOP/s (physical, ~70–100 per pipe-sample) |
| --- | --- | --- | --- |
| **Soft** | Gedackt 8′ + Flute 4′, three voices | ~6 | ~0.03 |
| **Plenum** | Great 16′ 8′ 4′ 2⅔′ 2′ Mixture IV + Trumpet 8′, Pedal 16′ 8′ 4′ + Posaune 16′; six notes in the hands, one in the pedal, ringing pipes included | ~90 | ~0.4 |
| **Tutti** | a large three-manual organ, all stops, all couplers, ten notes in the hands and two in the pedal | ~600 | ~2.5–3 |

The Tutti is the organ's worst realistic case, comparable to the piano's Ultra peak (~5.7 GFLOP/s, Piano 14). It is a **sustained** load, not an attack spike: a full chord can be held for seconds, so the average matters as much as the peak.

**Rough times** (to be measured): scaled from T-011's resonator timings with a penalty of ~2× for the pipe kernel's poorer vectorisation, a desktop core should handle the Tutti at a few percent of its time; a Raspberry Pi 3 core something like one to a few hundred physical pipes — the Plenum, not the Tutti.

## The savings, ranked by quality lost per CPU saved

1. **Activity (free).** Pipes whose pallet or slider is closed are skipped once their energy is below a cut-off (−90 dB or so); pipe decays are short ([[pipe-organ-03-losses-and-radiation|page 03]]), so this costs nothing audible.
2. **Measured pipes where the physics is masked (small loss).** In a dense registration, the upper ranks of a mixture, quiet flutes under a plenum and doubled ranks contribute colour and level, not their own wind response; running them as **measured** pipes ([[pipe-organ-13-real-time-implementation|page 13]]) costs ~3× less. The choice is made **at note-on** per rank (a pipe does not switch method while sounding: a self-oscillator cannot be cross-faded into a wavetable without a phase mismatch).
3. **Oversample only where it is heard.** Reeds in the treble alias audibly; reeds in the bass and all flues may not ([[pipe-organ-13-real-time-implementation|page 13]]). Measured per rank.
4. **Reduced rate for dark bass pipes.** A stopped 16′ or 32′ flute has almost nothing above 2–3 kHz; running it at ¼ rate with one interpolator to the output saves most of its cost. Not for bass reeds or principals.
5. **Coupling only where it matters.** Near-field coupling for neighbours of close pitch, celestes and doubled ranks only ([[pipe-organ-09-coupled-pipes|page 09]]); off on Low. The wind's slow part per block.
6. **Engine rate cap.** At 96 kHz host rate, run at 48 kHz and upsample once (as [[piano-14-computational-cost|Piano 14]], saving 6).
7. **Room.** Dry is free; early reflections are cheap; a full room is a multi-second, multichannel convolution (with zero latency, [[backlog-core-engine|T-017]]), comparable to a plenum of physical pipes. If the spec includes a room, it needs its own setting.
8. **Adaptive quality (safety net).** Under load, new notes start with more ranks as measured pipes; sounding pipes are not touched. With hysteresis, as on the piano.

**Not worth saving:** the per-pipe detuning, the pallet ramp and foot dynamics, the noise (cheap and audible when missing), the pipe positions (a few taps).

## Quality levels (draft)

| Setting | Ultra | High | Medium | Low |
| --- | --- | --- | --- | --- |
| Physical pipes | all | all but mixtures above their first two ranks | unison and octave principals (16′ 8′ 4′) and reeds; mutations, mixtures, flutes and strings measured | none: all measured |
| Reed oversampling | 4× | 2× | 2× treble only | — |
| Wind network | audio-rate channels, sag, tremulant | as Ultra | per block: sag, tremulant | per block: tremulant only |
| Near-field coupling | neighbours, all ranks | celestes and doubled ranks | celestes only | off |
| Reduced rate for dark bass pipes | off | on | on | — |
| Mics | 4 | 2 | 2 | 2 |
| Adaptive quality | off | on | on | on |

**Load** for the three passages (estimates, physical ~85 flops per pipe-sample averaged over flues and reeds, measured 25):

| Level | Soft | Plenum | Tutti |
| --- | --- | --- | --- |
| Ultra | ~0.03 GFLOP/s | ~0.4 | ~2.7 |
| High | ~0.03 | ~0.3 | ~2.2 |
| Medium | ~0.01 | ~0.2 | ~1.3 |
| Low | ~0.01 | ~0.1 | ~0.7 |

The Raspberry Pi 3 target ([[standalone-and-remote-control|Standalone and remote]]) is therefore **Medium to Low for a large organ, High for a small one** (one or two manuals, 10–15 stops) — if the per-pipe estimate holds. The first organ spike measures it.
