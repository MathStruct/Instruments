"""T-012: plot what the residual holds and what a soundboard response would add (CC BY 4.0).

    python3 training/scripts/t012_plot.py   # needs matplotlib (a venv; nothing is installed globally)

Reads training/results/salamander/t012_split.csv, t012_hrad.csv, t012_lowfreq.csv, t012_p007.csv and
t012_candidates.csv (written by training/scripts/t012_analyse.jl) and writes t012_soundboard.png:
(a) knock, ring and the slow field between the partials in the first 0.3 s, relative to the note, per
register and band; (b) the radiation response times the hammer spectrum per mic from the residual
(a) and from the partials' gains (b), and L/R; (c) the low-frequency spectrum of the release noises
and the strikes' residual, with the fundamentals' measured early decay; (d) the attack error per key
for the reference piano alone and with each candidate added.
"""
import csv
import math
import pathlib
import statistics as st
from collections import defaultdict

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

RES = pathlib.Path(__file__).resolve().parents[1] / "results" / "salamander"
REGISTERS = (("A0–B1", 21, 35), ("C2–F#3", 36, 54), ("A3–F#5", 57, 78), ("G5–C8", 79, 108))
NAMES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]


def midi(note):
    name, octave = note[:-1], int(note[-1])
    return 12 * (octave + 1) + NAMES.index(name)


def fl(v):
    try:
        x = float(v)
    except ValueError:
        return math.nan
    return x if math.isfinite(x) else math.nan


def med(v):
    v = [x for x in v if math.isfinite(x)]
    return st.median(v) if v else math.nan


fig, ax = plt.subplots(2, 2, figsize=(13, 9.5))

# (a) the split
split = list(csv.DictReader(open(RES / "t012_split.csv")))
a = ax[0, 0]
colours = ["tab:blue", "tab:orange", "tab:green", "tab:red"]
for (rn, k1, k2), col in zip(REGISTERS, colours):
    rows = [r for r in split if k1 <= midi(r["note"]) <= k2]
    bands = sorted({float(r["band_hz"]) for r in rows})
    for what, ls in (("ring_db", "-"), ("knock_db", ":"), ("slow_db", "--")):
        y = [med([fl(r[what]) - fl(r["note_db"]) for r in rows if float(r["band_hz"]) == b]) for b in bands]
        a.semilogx(bands, y, ls, color=col, label=f"{rn} {what[:-3]}" if what == "ring_db" else None)
a.plot([], [], "k-", label="ring (to 0.3 s)")
a.plot([], [], "k:", label="knock (contact + 5 ms)")
a.plot([], [], "k--", label="slow field, in the ring window")
a.set_xlabel("third-octave band (Hz)")
a.set_ylabel("dB relative to the note (0–0.3 s)")
a.set_title("(a) the residual between the partials, first 0.3 s")
a.set_ylim(-90, -10)
a.legend(fontsize=7, ncol=2)
a.grid(alpha=0.3)

# (b) the two estimates
h = list(csv.DictReader(open(RES / "t012_hrad.csv")))
b = ax[0, 1]
f = [float(r["band_hz"]) for r in h]
for mic, col in ((1, "tab:blue"), (2, "tab:orange")):
    ya = [fl(r[f"a_mic{mic}_db"]) if int(r["a_points"]) >= 20 else math.nan for r in h]
    yb = [fl(r[f"b_mic{mic}_db"]) if int(r["b_points"]) >= 20 else math.nan for r in h]
    b.semilogx(f, ya, "-", color=col, label=f"(a) residual, mic {mic}")
    b.semilogx(f, yb, "--", color=col, label=f"(b) partials' gains, mic {mic}")
la = [fl(r["a_lr_db"]) if int(r["a_points"]) >= 20 else math.nan for r in h]
lb = [fl(r["b_lr_db"]) if int(r["b_points"]) >= 20 else math.nan for r in h]
b.semilogx(f, la, "-", color="grey", label="L/R (a)")
b.semilogx(f, lb, "--", color="grey", label="L/R (b)")
b.set_xlabel("frequency (Hz)")
b.set_ylabel("dB (each 0 on average over 100 Hz–1 kHz)")
b.set_title("(b) radiation response × hammer spectrum, per mic")
b.legend(fontsize=7)
b.grid(alpha=0.3)

# (c) low frequencies and P-007
lf = list(csv.DictReader(open(RES / "t012_lowfreq.csv")))
p7 = list(csv.DictReader(open(RES / "t012_p007.csv")))
c = ax[1, 0]
g = [float(r["f_hz"]) for r in lf]
rel = [fl(r["release_db"]) for r in lf]
res = [fl(r["residual_db"]) for r in lf]
m1 = med(rel)
m2 = med(res)
c.plot(g, [x - m1 for x in rel], color="tab:purple", label="release noises (no strings)")
c.plot(g, [x - m2 for x in res], color="tab:green", label="strikes' residual 0–0.3 s")
c.set_xlabel("frequency (Hz)")
c.set_ylabel("dB (each less its median)")
c.set_xlim(20, 500)
c.set_title("(c) low resonances and the fundamentals' early decay (P-007)")
c.grid(alpha=0.3)
c2 = c.twinx()
f1 = [float(r["f1_hz"]) for r in p7]
c2.plot(f1, [fl(r["measured_sigma_early"]) for r in p7], "ko-", ms=4, label="fundamental: measured σ 0.05–0.5 s")
c2.plot(f1, [fl(r["sigma_s"]) for r in p7], "k^:", ms=4, label="fundamental: model's slow σ")
for r in p7:
    c2.annotate(r["note"], (float(r["f1_hz"]), fl(r["measured_sigma_early"])), fontsize=7, xytext=(2, 4), textcoords="offset points")
c2.set_ylabel("σ (1/s)")
h1, l1 = c.get_legend_handles_labels()
h2, l2 = c2.get_legend_handles_labels()
c.legend(h1 + h2, l1 + l2, fontsize=7, loc="upper right")

# (d) candidates
cand = list(csv.DictReader(open(RES / "t012_candidates.csv")))
d = ax[1, 1]
for cn, col, lab in (("none", "k", "reference"), ("A", "tab:blue", "+ A (neighbour's residual)"), ("B", "tab:red", "+ B (modal design)")):
    per = defaultdict(list)
    for r in cand:
        if r["base"] == "reference" and r["candidate"] == cn:
            per[midi(r["note"])].append(fl(r["err_0_300ms_db"]))
    ks = sorted(per)
    d.plot(ks, [med(per[k]) for k in ks], "o-", color=col, ms=3, label=lab)
d.set_xlabel("MIDI key")
d.set_ylabel("dB (energy-weighted, median over layers and mics)")
d.set_title("(d) attack error 0–0.3 s: band envelopes against the recording")
d.legend(fontsize=7)
d.grid(alpha=0.3)

fig.tight_layout()
fig.savefig(RES / "t012_soundboard.png", dpi=110)
print("wrote", RES / "t012_soundboard.png")
