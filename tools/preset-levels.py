#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Loudness of each factory preset of a pedal re the bypass, to set a preset's level before a tag.

Renders every preset of presets/<crate>.json with gfx-bench on golem's DIs and prints its loudness re
the dry input (gfx-fuzz's proxy: RMS after a 100 Hz first-order high-pass). A preset is levelled when
the mean over the DIs is within about ±2 dB; correct it with the pedal's own level parameter (and move
`dry` with it where the preset mixes the dry). It also flags a preset that stores a footswitch
gesture on (`gesture: true` in descriptors.json), which must never be stored on.

  cargo build --release -p gfx-bench
  python3 tools/preset-levels.py gfx-organ                 # golem's clean and funk DIs
  python3 tools/preset-levels.py gfx-dist a.wav b.wav      # other DIs (.wav, or anything ffmpeg reads)
  python3 tools/preset-levels.py gfx-leveler --inst guitar,bass a.wav b.flac   # only these presets

**Absolute mode** (`--absolute`, the default for a pedal whose output level is absolute: gfx-leveler).
Its output loudness is its target, not its input plus a constant, so "loudness re the bypass" is the
target minus the DI's level, the same for every preset. Instead each preset renders the DI, measures
Δ = out − in, scales the DI by the sum of the Δ so far and renders again, up to four passes: the DI then
sits where the pedal puts it, and the last Δ must be within ±2 dB (a Δ that never settles is a preset
that pumps or creeps). The presets must also leave the level parameters at their defaults
(build-descriptors.py refuses one that sets them).

Needs numpy and scipy. Run it under a memory cap (systemd-run --user --scope -p MemoryMax=4G …).
"""
import json
import math
import os
import subprocess
import sys
import tempfile

# pedals whose output level is absolute (presets/README.md): absolute mode by default
ABSOLUTE = {"gfx-leveler"}
PASSES = 4

import numpy as np
from scipy.io import wavfile
from scipy.signal import lfilter

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DI_DIR = os.path.expanduser("~/golem/library/di-refs/guitar")


def read(path):
    sr, a = wavfile.read(path)
    kind = a.dtype.kind
    a = a.astype(np.float64)
    if a.ndim > 1:
        a = a[:, 0]
    if kind == "i":
        a = a / (2 ** 15 if np.abs(a).max() < 40000 else 2 ** 31)
    return a, sr


def as_wav(path, tmp):
    """A path gfx-bench can read: the file itself if .wav, else a 32-bit float conversion by ffmpeg."""
    if path.lower().endswith(".wav"):
        return path
    out = os.path.join(tmp, os.path.basename(path) + ".wav")
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", path, "-ac", "1", "-c:a", "pcm_f32le", out], check=True)
    return out


def loud(x, sr):
    k = math.tan(math.pi * 100 / sr)
    b0, a1 = 1 / (1 + k), (k - 1) / (1 + k)
    y = lfilter([b0, -b0], [1, a1], x)
    return 10 * math.log10((y * y).mean() + 1e-30)


def main():
    args = sys.argv[1:]
    if not args:
        sys.exit(__doc__)
    absolute = "--absolute" in args
    insts = None
    rest = []
    i = 0
    while i < len(args):
        if args[i] == "--absolute":
            pass
        elif args[i] == "--inst":
            insts = set(args[i + 1].split(","))
            i += 1
        else:
            rest.append(args[i])
        i += 1
    crate, dis = rest[0], rest[1:]
    absolute = absolute or crate in ABSOLUTE
    dis = dis or [os.path.join(DI_DIR, f) for f in ("clean.wav", "funk.wav")]
    desc = json.load(open(f"{REPO}/visuals/data/descriptors.json"))["descriptors"][crate]["params"]
    presets = json.load(open(f"{REPO}/presets/{crate}.json"))["presets"]
    if insts:
        presets = [p for p in presets if p.get("inst") in insts]
    bench = f"{REPO}/target/release/gfx-bench"

    def value(pid, v):
        d = desc[pid]
        if d["kind"] == "enum":
            return d["options"].index(v)
        if d["kind"] == "bool":
            return 1.0 if v in (True, 1, "on") else 0.0
        return float(v)

    for p in presets:
        for k, v in p["params"].items():
            if desc.get(k, {}).get("gesture") and value(k, v):
                print(f"GESTURE STORED ON: {p['id']} {k}")
    levels = {p["id"]: [] for p in presets}
    tmp = tempfile.mkdtemp()
    dis = [as_wav(d, tmp) for d in dis]

    def render(p, di):
        out = os.path.join(tmp, "out.wav")
        sets = sum((["--set", f"{k}={value(k, v)}"] for k, v in p["params"].items()), [])
        subprocess.run([bench, "render", crate, "--in", di, "--out", out, *sets], check=True, capture_output=True)
        return read(out)[0]

    trail = {}
    for di in dis:
        x, sr = read(di)
        base = loud(x, sr)
        for p in presets:
            if not absolute:
                levels[p["id"]].append(loud(render(p, di), sr) - base)
                continue
            # absolute: move the DI to where the pedal puts it, then check that it holds it there
            shift, deltas = 0.0, []
            for _ in range(PASSES):
                xi = x * 10 ** (shift / 20)
                src = os.path.join(tmp, "in.wav")
                wavfile.write(src, sr, xi.astype(np.float32))
                d = loud(render(p, src), sr) - loud(xi, sr)
                deltas.append(d)
                shift += d
            levels[p["id"]].append(deltas[-1])
            trail.setdefault(p["id"], []).append(deltas)
    if absolute:
        print("absolute mode: the last pass's out - in, the DI moved by the sum of the earlier ones (passes in brackets)")
    print(f"{'preset':30s} " + " ".join(f"{os.path.basename(d)[:10]:>10s}" for d in dis) + "      mean")
    for p in presets:
        v = levels[p["id"]]
        m = sum(v) / len(v)
        flag = "" if abs(m) <= 2 and (not absolute or all(abs(x) <= 2 for x in v)) else "   <- level it"
        print(f"{p['id']:30s} " + " ".join(f"{x:+10.1f}" for x in v) + f" {m:+9.1f}{flag}")
        if absolute:
            for di, ds in zip(dis, trail[p["id"]]):
                print(f"{'':32s}[{os.path.basename(di)[:16]}: " + " ".join(f"{d:+.1f}" for d in ds) + "]")


if __name__ == "__main__":
    main()
