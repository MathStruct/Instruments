"""Plot the T-058 fit and measured comparison. Run after the fit and eval stages."""
import csv
from pathlib import Path
import tomllib

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

RESULTS = Path(__file__).resolve().parents[1] / "results" / "salamander"


def rows(name):
    with (RESULTS / name).open() as stream:
        return list(csv.DictReader(stream))


def column(table, field):
    return np.array([float(row[field]) for row in table])


def main():
    keys = rows("t058_keys.csv")
    board = rows("t058_soundboard.csv")
    scores = rows("t058_eval.csv")
    targets = rows("t012_hrad.csv")
    with (RESULTS / "t058_params.toml").open("rb") as stream:
        params = tomllib.load(stream)

    fig, axes = plt.subplots(2, 2, figsize=(12, 8), layout="constrained")
    felt, coupling, radiation, errors = axes.flat
    midi = column(keys, "midi")
    felt.plot(midi, column(keys, "felt_p"), label="Felt exponent")
    stiffness = column(keys, "felt_k") * 0.001 ** column(keys, "felt_p")
    right = felt.twinx()
    right.semilogy(midi, stiffness, color="tab:orange", label="Force at 1 mm")
    right.set_ylabel("Force (N)", color="tab:orange")
    felt.set(xlabel="MIDI key", ylabel="Felt exponent", title="Hammer contact")

    f = column(board, "f_hz")
    sigma = column(board, "sigma")
    mu = column(board, "bridge_mu")
    freq = np.geomspace(20, 16000, 3000)
    s = 2j * np.pi * freq[:, None]
    omega = 2 * np.pi * f
    denominator = s**2 + 2 * sigma * s + omega**2
    y = params["y0"] + (s * mu**2 / denominator).sum(axis=1)
    coupling.loglog(freq, y.real, label="Bridge with board")
    coupling.axhline(params["y0"], ls="--", color="0.5", label="Resistive bridge")
    coupling.set(xlim=(20, 600), xlabel="Frequency (Hz)", ylabel="Real admittance (m/N·s)",
                 title="Low-frequency bridge response")
    coupling.legend()

    bands = column(targets, "band_hz")
    for c, color in [(1, "tab:blue"), (2, "tab:orange")]:
        re, im = (column(board, f"out_{part}{c}") for part in ["re", "im"])
        h = params["direct_gain"][c-1] + (
            np.where(mu > 0, mu, 1) * (s * re + omega * im) / denominator
        ).sum(axis=1)
        level = 20 * np.log10(np.maximum(np.abs(h), 1e-16))
        band_level = np.array([np.median(level[np.abs(np.log2(freq/b)) <= 1/6]) for b in bands])
        band_level -= band_level[(bands >= 100) & (bands <= 1000)].mean()
        radiation.semilogx(bands, band_level, color=color, label=f"Mic {c}")
        for source, style in [("a", "--"), ("b", ":")]:
            target = column(targets, f"{source}_mic{c}_db")
            target[column(targets, f"{source}_points") == 0] = np.nan
            radiation.semilogx(bands, target, style, color=color, alpha=0.65)
    radiation.set(xlabel="Third-octave centre (Hz)", ylabel="Relative level (dB)",
                  title="Radiation vs targets A (dashed) and B (dotted)")
    radiation.legend()

    for i, (model, label) in enumerate([("v6", "v6"), ("physical", "Physical"),
                                        ("physical_knock", "Physical + knock")]):
        group = [r for r in scores if r["model"] == model]
        means = [np.nanmean(column(group, name)) for name in
                 ["attack_w", "attack_u", "tail_w", "tail_u", "partial_attack", "partial_tail"]]
        errors.bar(np.arange(6) + (i-1)*0.25, means, width=0.24, label=label)
    errors.set_xticks(range(6), ["Attack\nweighted", "Attack\nunweighted", "Tail\nweighted",
                                 "Tail\nunweighted", "Partial\nattack", "Partial\ntail"])
    errors.set(ylabel="Mean error (dB)", title="30 keys × six velocities × two microphones")
    errors.legend()
    fig.savefig(RESULTS / "t058_physical.png", dpi=160)


if __name__ == "__main__":
    main()
