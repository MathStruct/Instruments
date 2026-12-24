---
title: "Hammond organ 14 — Computational cost: a flat cost that hardly depends on the notes, and quality levels"
---
# Hammond organ 14 — Computational cost: a flat cost that hardly depends on the notes, and quality levels

> [!important] What this page is for
> A first **cost model** of the Hammond, before anything is built or measured: which parts cost CPU, which savings cost little quality, and a draft of **quality levels**. The numbers are flop counts of the structures on [[hammond-organ-13-real-time-implementation|page 13]], scaled to time with the piano's measurements ([[piano-14-computational-cost|Piano 14]], [[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]]); they are **estimates** until a spike measures the engine. Whoever measures replaces the numbers here. First measurement of the whole engine, on a cloud x86-64 core only: 3–4 % while playing, 11 % with every key down ([[h-002-engine-stage-1|H-002]]).

## The cost does not follow the notes

The piano's cost is sounding partials, the pipe organ's sounding pipes ([[pipe-organ-14-computational-cost|Pipe organ 14]]). The Hammond's is mostly **fixed**: the 91 wheels run whether keys are down or not, leakage is per wheel, and every stage after the keys processes one signal however many notes it carries. Only the busbar mix grows with the number of closed contacts, and it is cheap.

| Part | Cost driver | Flops per sample (rough) |
| --- | --- | --- |
| Wheel bank: phases and waveforms | 91 wheels, fixed | ~0.8k |
| Leakage | 91 wheels × ~6 leaks | ~1.1k |
| Busbar mix | closed contacts: 10 keys per manual + 2 pedals ≈ 200 contacts | ~0.4k (≈ 2 per contact) |
| Contact events, band-limited steps | only around key events | small on average; short peaks in fast chords |
| Percussion | one envelope, one busbar | ~0.02k |
| Vibrato, behavioural / circuit (2×) | one line per manual | ~0.05k / ~0.5k |
| Preamp and expression, 4× oversampled | fixed | ~0.3k |
| Leslie amplifier, 4× oversampled | fixed | ~0.2k |
| Leslie rotors, parametric: 2 rotors × 3 mics × 4 paths × ~25 | fixed | ~0.6k |
| Leslie rotors, measured IRs: 2 rotors × 3 mics × 256 taps × 2 angles | fixed (FIR, vectorises well) | ~3k |
| **Total** (parametric Leslie, circuit scanner) | | **~3.9k** → **~0.19 GFLOP/s** at 48 kHz |
| **Total** (measured Leslie, circuit scanner) | | **~6.3k** → **~0.30 GFLOP/s** |

For comparison: the piano's Ultra peak is ~5.7 GFLOP/s, the pipe organ's Tutti ~2.5–3 GFLOP/s. The Hammond is an order of magnitude cheaper in flops. But its flops are of a worse kind: the wheel bank and the FIRs vectorise, while the valve stages, the delay interpolations and the per-contact sums are serial, branchy and latency-bound — exactly what the in-order Cortex-A53 runs poorly ([[t-011-spike-cpu-benchmark-of-the-modal-strings|T-011]]: the Pi is latency-bound even on the resonator kernel).

**Rough times** (to be measured): on a desktop core, a few percent at most. On a Raspberry Pi 3 core, assuming the serial parts run at a quarter to a tenth of the resonator kernel's throughput there (~4 GFLOP/s), **roughly 15–45 %** of one core for the whole instrument with the parametric Leslie. The Hammond is the instrument most likely to run on the Pi at its highest quality, Leslie included.

## The savings, ranked by quality lost per CPU saved

1. **Leakage truncated (small loss).** Keep only each wheel's strongest few leaks, and only for wheels that are on a closed contact (most wheels are silent most of the time; their leakage only matters where a key uses them). Saves most of the leakage's ~1.1k flops.
2. **Parametric Leslie instead of measured IRs (small, measurable loss).** ~5× cheaper; fewer reflection paths and two mics instead of three on lower levels.
3. **ADAA instead of oversampling** for the valve stages, if listening tests allow (page 13).
4. **Behavioural scanner** instead of the circuit (~10×; probably inaudible, page 07).
5. **Engine rate cap.** At 96 kHz host rate, run at 48 kHz and upsample once (as [[piano-14-computational-cost|Piano 14]], saving 6).
6. **Wheel waveforms from tables** rather than harmonic sums — a micro-optimisation, but on 91 wheels per sample it counts on the Pi.

**Not worth saving**: the 91 wheels themselves, the busbar network, contact bounce (it is the click), the rotors' speed dynamics.

## Quality levels (draft)

Since the cost is flat, the levels are less about polyphony than about which form of each stage runs:

| Setting | Ultra | High | Medium | Low |
| --- | --- | --- | --- | --- |
| Leakage | all fitted leaks | 4 strongest per wheel | 2 strongest, active wheels only | 1 strongest, active wheels only |
| Contact click | busbar network, bounce, band-limited steps | as Ultra | gain ramps + band-limited steps | gain ramps |
| Vibrato | circuit, 2× | behavioural | behavioural | behavioural |
| Valve stages | circuit or behavioural, 4× | behavioural, 2× + ADAA | behavioural, ADAA | behavioural, ADAA |
| Leslie | measured IRs, 3 mics | parametric, 4 paths, 3 mics | parametric, 2 paths, 2 mics | parametric, 1 path, 2 mics |

**Load** (estimates): Ultra ~0.3 GFLOP/s, High ~0.18, Medium ~0.1, Low ~0.07. The Raspberry Pi 3 target ([[standalone-and-remote-control|Standalone and remote]]) is probably **High** on one core, **Ultra** with the Leslie on a second ([[hammond-organ-13-real-time-implementation|page 13]], *Threads*) — if the serial-code estimate holds. The first Hammond spike measures it.
