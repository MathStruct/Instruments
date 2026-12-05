#!/usr/bin/env python3
"""Rough cost model of the modal piano (docs/piano/piano-14-computational-cost.md).

Counts complex one-pole resonators for a worst-case scenario and converts them to GFLOP/s and
to the share of one CPU core, using the time per resonator-sample measured by the CPU spike
T-011 (`spikes/modal-bench`, `cargo run --release -p modal-bench --bin scenario`). The partial
counts and decays are still assumptions; replace them with fitted parameters (T-006).

    python3 tools/piano_cost_model.py
"""
import math

RATE = 48_000          # engine sample rate (Hz)
FLOPS_PER_RES = 10     # complex one-pole: 4 mul + 4 add, plus output accumulation (2)
# Measured ns per resonator-sample in the per-key engine of T-011 (pulp kernel, 4 vectors in
# flight, f32 delta form, block 64, 48 kHz), at the peak of the dense passage (large loads);
# small loads cost up to ~2x more per resonator (padding, per-key overhead), but are small.
NS_PER_RES_SAMPLE = {
    "server AVX-512 (Xeon Emerald Rapids, 2.1 GHz, cloud VM)": 0.11,
    "same CPU, AVX2 path (as a desktop without AVX-512)": 0.14,
    # Measured on the Pi 3 Model B (4 x Cortex-A53 @ 1.2 GHz, NEON; T-011, 2026-12-05):
    # pulp K=4 kernel in the dense passage at Ultra's peak (per-key overhead included;
    # large synthetic banks reach 2.25, small loads cost up to ~2x more per resonator).
    "Raspberry Pi 3 Model B (Cortex-A53 @ 1.2 GHz, NEON) - measured": 2.5,
    # Whole PianoEngine (committed salamander-c5 model) on the same Pi (T-055 part A,
    # 2026-12-05): per-key block overhead, two output channels, contact and activity
    # tracking included -- ~2x the bare banks. The engine's own dense passage (40 keys
    # struck together, 3,453 real resonators) measured RTF 0.887 on one core; the slowest
    # block at that peak attack was 208 % of the 64-frame budget.
    "Raspberry Pi 3 - whole engine (measured)": 5.35,
}
KEYS = range(21, 109)  # A0..C8

def f0(key):
    return 440.0 * 2 ** ((key - 69) / 12)

def inharmonicity(key):
    """log-linear B curve through typical values: A0 3e-4, A2 1e-4, C4 4e-4, C8 1.5e-2."""
    pts = [(21, 3e-4), (45, 1e-4), (60, 4e-4), (108, 1.5e-2)]
    for (k0, b0), (k1, b1) in zip(pts, pts[1:]):
        if k0 <= key <= k1:
            t = (key - k0) / (k1 - k0)
            return math.exp(math.log(b0) + t * (math.log(b1) - math.log(b0)))
    return pts[-1][1]

def strings(key):
    return 1 if key < 31 else 2 if key < 49 else 3

def partials_below(key, fmax):
    b, f = inharmonicity(key), f0(key)
    n = 0
    while (n + 1) * f * math.sqrt(1 + b * (n + 1) ** 2) < fmax:
        n += 1
    return n

def resonators_per_key(key, lvl):
    """Resonators of one sounding key at its attack (all partials still above the cull level)."""
    n = partials_below(key, lvl["fmax"])
    s = strings(key)
    full = min(n, lvl["separate_partials"])       # strings and polarisations kept separately
    pol = lambda i: 2 if i < lvl["second_pol_partials"] else 1
    sep = sum(s * pol(i) for i in range(full))
    merged = n - full                             # above that: one resonator per partial
    return sep + merged

def sympathetic_resonators(key, lvl):
    if lvl["symp_partials"] == 0:
        return 0
    n = min(partials_below(key, lvl["symp_fmax"]), lvl["symp_partials"])
    return n * strings(key) / lvl["symp_rate_div"]   # cost-equivalent (decimated banks)

LEVELS = {
    "Ultra":  dict(fmax=16000, separate_partials=10**6, second_pol_partials=10**6,
                   symp_fmax=4000, symp_partials=16, symp_rate_div=1, sustain_factor=0.5),
    "High":   dict(fmax=10000, separate_partials=24, second_pol_partials=16,
                   symp_fmax=2000, symp_partials=8, symp_rate_div=1, sustain_factor=0.4),
    "Medium": dict(fmax=6000, separate_partials=12, second_pol_partials=8,
                   symp_fmax=1000, symp_partials=4, symp_rate_div=4, sustain_factor=0.35),
    "Low":    dict(fmax=4000, separate_partials=4, second_pol_partials=0,
                   symp_fmax=1000, symp_partials=0, symp_rate_div=1, sustain_factor=0.3),
}

def scenario(lvl, sounding=40):
    """Dense pedalled passage: `sounding` keys spread over C2..C6 at their attack, sustain pedal
    down so every other key resonates sympathetically. `sustain_factor` = average fraction of a
    note's partials still above the cull level over its life (high partials die first)."""
    lo, hi = 36, 84
    played = [round(lo + i * (hi - lo) / (sounding - 1)) for i in range(sounding)]
    attack = sum(resonators_per_key(k, lvl) for k in played)
    symp = sum(sympathetic_resonators(k, lvl) for k in KEYS if k not in played)
    return attack, attack * lvl["sustain_factor"], symp

if __name__ == "__main__":
    print(f"{'key':>4} {'f0':>8} {'B':>8} {'strings':>7} {'partials<10k':>12}")
    for k in (21, 33, 45, 60, 72, 84, 96, 108):
        print(f"{k:>4} {f0(k):8.1f} {inharmonicity(k):8.1e} {strings(k):>7} {partials_below(k, 10000):>12}")
    print()
    print(f"{'level':<7} {'res@attack':>10} {'res avg':>8} {'symp':>6} {'GFLOP/s peak':>12} {'GFLOP/s avg':>11}")
    for name, lvl in LEVELS.items():
        a, avg, s = scenario(lvl)
        g = lambda r: r * RATE * FLOPS_PER_RES / 1e9
        print(f"{name:<7} {a:>10.0f} {avg:>8.0f} {s:>6.0f} {g(a + s):>12.2f} {g(avg + s):>11.2f}")
    print()
    print("share of one core, peak / average (strings and sympathetic resonance only):")
    for cpu, ns in NS_PER_RES_SAMPLE.items():
        cells = []
        for name, lvl in LEVELS.items():
            a, avg, s = scenario(lvl)
            load = lambda r: r * RATE * ns * 1e-9
            cells.append(f"{name} {100 * load(a + s):.0f}% / {100 * load(avg + s):.0f}%")
        print(f"  {cpu}: " + ", ".join(cells))
