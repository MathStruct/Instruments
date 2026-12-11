"""Reproduce the T-075 score tables and blinded stereo listening pack from the repo root."""
import csv
import hashlib
import io
import math
import json
import random
import re
import struct
import subprocess
import zipfile
from pathlib import Path

import numpy as np
from scipy.io import wavfile
from scipy.signal import find_peaks, resample_poly

RATE = 48000
NFFT = 65536
KEYS = (60, *range(95, 109))
VELOCITIES = (13.5, 30.5, 35.5, 40, 45, 48.5, 53.5, 60.5,
              68.5, 76.5, 84.5, 92.5, 100.5, 108.5, 116.5, 124)
HELD_OUT = (3, 6, 10, 14)
MODELS = {"measured": Path("models/piano/salamander-c5/2026-12-09"),
          "physical": Path("models/piano/salamander-c5-physical/2026-12-10")}
SAMPLES = Path("data/salamander/samples/SalamanderGrandPianoV3_48khz24bit/48khz24bit")
OUT = Path("data/t075")
RESULTS = Path("training/results/salamander")
BIN = Path("target/release/instruments-demos")
FREQ = np.fft.rfftfreq(NFFT, 1 / RATE)


def sample_path(key, layer):
    name = ("C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B")[key % 12]
    return SAMPLES / f"{name}{key // 12 - 1}v{layer}.wav"


def read(path):
    rate, x = wavfile.read(path)
    if rate != RATE or x.ndim != 2 or x.shape[1] != 2:
        raise ValueError(f"expected stereo at {RATE} Hz in {path}")
    if x.dtype.kind == "i":
        return x.astype(float) / (1 << (x.dtype.itemsize * 8 - 1))
    return x.astype(float)


def power(x):
    return np.mean(np.square(x))


def db(value):
    return 10 * np.log10(max(value, 1e-30))


def stereo_db(x):
    return db(power(x[:, 0])) - db(power(x[:, 1]))


def aligned(x):
    amplitude = np.abs(x)
    envelope = amplitude if x.ndim == 1 else amplitude.max(axis=1)
    hits = np.flatnonzero(envelope > .05 * envelope.max())
    if not len(hits):
        raise ValueError("silent note")
    return x[hits[0]:]


def channel_metrics(x, key):
    x = aligned(x)
    if len(x) < RATE // 4:
        raise ValueError("need 250 ms following onset")
    nominal = 440 * 2 ** ((key - 69) / 12)
    def spectrum(start):
        window = x[start:start + 4800] * np.hanning(4800)
        return abs(np.fft.rfft(window, NFFT))

    band = np.flatnonzero((FREQ >= .89 * nominal) & (FREQ <= 1.12 * nominal))
    attack = spectrum(0)
    ring = spectrum(2400)
    pitch = FREQ[band[np.argmax(attack[band])]]
    stable = FREQ[band[np.argmax(ring[band])]]
    # Restrict the count to resolved peaks in six low-partial bands. Report their
    # indices as well as counts so a weak or absent partial cannot improve the mean.
    peaks, _ = find_peaks(ring, height=ring.max() * .01, prominence=ring.max() * .008)
    partials = {}
    for n in range(1, 7):
        near = peaks[abs(FREQ[peaks] / stable - n) < min(.4, .10 * n)]
        if len(near):
            partials[n] = FREQ[near[np.argmax(ring[near])]]
    early, mid, late = (db(power(w)) for w in (x[:480], x[480:1440], x[1440:4800]))
    return dict(pitch_hz=pitch, ring_hz=stable, pitch_peak_db=db((attack[band].max()/attack.max())**2),
                early_db=early, mid_db=mid, late_db=late, attack_to_ring_db=early-late,
                decay_db_s=(db(power(x[9600:12000])) - db(power(x[2400:4800]))) / .15,
                partials=partials)


def compare_partials(reference, estimate):
    a, b = reference["partials"], estimate["partials"]
    matched = {n for n in a.keys() & b.keys() if abs(1200*np.log2(a[n]/b[n])) <= 85}
    def indices(ns):
        return " ".join(map(str, sorted(ns)))
    return indices(matched), indices(a.keys() - matched), indices(b.keys() - matched)


def match_levels(clips):
    rms = [np.sqrt(power(x)) for x in clips]
    target = min(.1, *(.95 * r / abs(x).max() for x, r in zip(clips, rms)))
    return [x * (target / r) for x, r in zip(clips, rms)]


def table(path, rows):
    with path.open("w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=rows[0], lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


def model_trial(name, tensor, edit):
    """Edit one tensor of a local throwaway model for the listening experiment."""
    src = MODELS["measured"]
    dest = OUT / name / "model"
    dest.mkdir(parents=True, exist_ok=True)
    manifest = (src / "manifest.toml").read_text()
    # The published goldens apply only to the baseline.
    manifest = re.sub(r"(?ms)^\[golden\]\n.*?(?=^\[)", "", manifest)
    (dest / "manifest.toml").write_text(manifest)
    blob = bytearray((src / "model.safetensors").read_bytes())
    header_end = 8 + int.from_bytes(blob[:8], "little")
    meta = json.loads(blob[8:header_end])[tensor]
    assert meta["dtype"] == "F32"
    arr = np.frombuffer(blob, "<f4", count=np.prod(meta["shape"]),
                        offset=header_end + meta["data_offsets"][0]).reshape(meta["shape"])
    edit(arr)
    (dest / "model.safetensors").write_bytes(blob)
    return dest


def phrase():
    # 100 ticks per quarter at 120 BPM. Separate key-up then key-down events
    # preserve the first strike's ringing state through a real engine restrike.
    track = bytearray()
    for key in (60, 105, 107, 108):
        for velocity in (36, 76, 108):
            track.extend([0, 0x90, key, velocity, 30, 0x80, key, 0,
                          8, 0x90, key, velocity, 100, 0x80, key, 0])
    track.extend([0, 0xff, 0x2f, 0])
    path = OUT / "restrikes.mid"
    path.write_bytes(b"MThd" + struct.pack(">IHHH", 6, 0, 1, 100)
                     + b"MTrk" + struct.pack(">I", len(track)) + track)
    return path


def independent_scales():
    """Local validation-only recordings of a second piano, in ascending key order."""
    archive = Path("data/maps/MAPS_ENSTDkCl_1.zip")
    if not archive.exists():
        return
    dest = OUT / "independent"
    dest.mkdir(exist_ok=True)
    records = []
    with zipfile.ZipFile(archive) as z:
        for dynamic in ("P", "M", "F"):
            clips = []
            for key in range(95, 109):
                suffix = re.compile(rf"/MAPS_ISOL_NO_{dynamic}_S[01]_M{key}_ENSTDkCl\.wav$")
                member, = [name for name in z.namelist() if suffix.search(name)]
                rate, x = wavfile.read(io.BytesIO(z.read(member)))
                x = x.astype(float) / (1 << (x.dtype.itemsize * 8 - 1))
                divisor = math.gcd(RATE, rate)
                x = aligned(resample_poly(x, RATE // divisor, rate // divisor, axis=0))
                clips.append(x[:33600])
                records.append(dict(key=key, dynamic=dynamic, member=member, rate=rate))
            wavfile.write(dest / f"{dynamic}.wav", RATE, np.concatenate(clips).astype("float32"))
    table(dest / "sources.csv", records)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    independent_scales()
    rng = random.Random(7508)
    anchors = [key for key in KEYS if key % 3 == 0]
    references = {}
    for key in anchors:
        for layer in range(1, 17):
            x = read(sample_path(key, layer))
            references[key, layer] = [channel_metrics(ch, key) for ch in x.T]
    train = (1, 2, 4, 8, 12, 16)
    target = np.median([ch["ring_hz"] for v in train for ch in references[108, v]])
    def pitch_edit(freq):
        freq[-1] *= target / float(freq[-1, 0, 0, 0])
    def interpolation_edit(freq):
        # Compare with pitch-only: the same A7 and C8 endpoints, with the C8
        # correction distributed over the two intervening keys in log frequency.
        ratio = target / float(freq[-1, 0, 0, 0])
        for distance in (1, 2, 3):
            freq[105 + distance - 21] *= ratio ** (distance / 3)
    def attack_edit(bands):
        bands[:, -1, :, :, :3] += 6
    models = dict(MODELS, pitch=model_trial("pitch", "partial.freq_hz", pitch_edit),
                  attack=model_trial("attack", "attack.power_db", attack_edit),
                  interpolation=model_trial("interpolation", "partial.freq_hz", interpolation_edit))
    notes = [dict(id=f"k{k}v{v}", key=k, velocity=velocity, duration_s=.7)
             for k in KEYS for v, velocity in enumerate(VELOCITIES, 1)]
    spec = OUT / "notes.csv"
    table(spec, notes)
    midi = phrase()
    provenance = {}
    for name, model in models.items():
        dest = OUT / name
        subprocess.run([BIN, "eval-notes", spec, dest, "--model", model], check=True)
        if name in MODELS:
            subprocess.run([BIN, "measure", midi, dest / "phrase", "--model", model], check=True)
        provenance[name] = hashlib.sha256((model / "model.safetensors").read_bytes()).hexdigest()

    rows, decode = [], []
    def listen(trial, clips):
        names = list(clips)
        order = random.Random(trial) if trial.startswith("a7-c8-interpolation") else rng
        order.shuffle(names)
        audio = [clips[n] for n in names]
        for mode, versions in (("original", audio), ("matched", match_levels(audio))):
            dest = OUT / "listen" / trial / mode
            dest.mkdir(parents=True, exist_ok=True)
            for letter, x in zip("ABCD", versions):
                wavfile.write(dest / f"{letter}.wav", RATE, x.astype("float32"))
        decode.extend(dict(trial=trial, letter=l, source=n) for l, n in zip("ABCD", names))

    for v in range(1, 17):
        scales = {name: [] for name in MODELS}
        transitions = {"pitch": [], "interpolation": []}
        for key in KEYS:
            ref = references.get((key, v))
            sources = list(MODELS)
            if key >= 105:
                sources += list(transitions)
            if key == 108:
                sources.append("attack")
            clips = {name: read(OUT / name / f"k{key}v{v}.wav") for name in sources}
            if ref:
                clips["reference"] = read(sample_path(key, v))
            for name, x in clips.items():
                stereo = stereo_db(aligned(x)[:4800])
                for i, ch in enumerate(x.T):
                    m = ref[i].copy() if name == "reference" else channel_metrics(ch, key)
                    matched, missing, extra = compare_partials(ref[i], m) if ref else ("", "", "")
                    cents = 1200*np.log2(m["ring_hz"]/ref[i]["ring_hz"]) if ref else None
                    partials = " ".join(f"{n}={hz:.1f}" for n, hz in m.pop("partials").items())
                    rows.append(dict(key=key, layer=v, source=name, mic=i+1,
                                     reference="raw" if ref else "unvalidated",
                                     held_out_layer=int(v in HELD_OUT),
                                     **{k: round(z, 3) for k, z in m.items()},
                                     ring_error_cents="" if cents is None else round(cents, 3),
                                     stereo_lr_db=round(stereo, 3), partial_hz=partials,
                                     matched=matched, missing=missing, extra=extra))
            if v in (3, 10, 14):
                if key >= 105:
                    for name in transitions:
                        transitions[name].append(clips[name])
                for name in MODELS:
                    scales[name].append(clips[name])
                if ref:
                    original = aligned(clips["reference"])[:33600]
                    listen(f"k{key}v{v}", dict(reference=original, **{n: clips[n] for n in MODELS}))
                if key == 108:
                    wavfile.write(OUT / "listen" / f"k108v{v}" / "raw-reference.wav", RATE, original.astype("float32"))
                    for name in ("pitch", "attack"):
                        listen(f"c8-{name}-v{v}", dict(baseline=clips["measured"], candidate=clips[name]))
        if v in (3, 10, 14):
            listen(f"a7-c8-interpolation-v{v}", {n: np.concatenate(xs) for n, xs in transitions.items()})
            listen(f"control-then-scale-v{v}", {n: np.concatenate(xs) for n, xs in scales.items()})
    # measure writes each phrase with its own peak normalization. Its printed gain
    # is rounded to 0.1 dB. Recover relative playback levels using the first isolated C4 onset (same engine, exact MIDI velocity)
    # as a calibration strike rendered via eval-notes in raw float.
    calibration = OUT / "calibration.csv"
    table(calibration, [dict(id="cal", key=60, velocity=36, duration_s=.1)])
    phrases = {}
    for name, model in MODELS.items():
        subprocess.run([BIN, "eval-notes", calibration, OUT/name, "--model", model], check=True)
        x = read(OUT/name/"phrase/render.wav")
        calibration_note = read(OUT/name/"cal.wav")
        a = aligned(calibration_note)[:2400]
        b = aligned(x[:7200])[:2400]
        phrases[name] = x * np.sqrt(power(a)/power(b))
    listen("released-and-repeated", phrases)
    table(RESULTS / "t075_treble.csv", rows)
    table(OUT / "decode.csv", decode)
    table(RESULTS / "t075_models.csv", [dict(model=k, sha256=v) for k, v in provenance.items()])
    print(f"C8 pitch trial target {target:.2f} Hz")


if __name__ == "__main__":
    main()
