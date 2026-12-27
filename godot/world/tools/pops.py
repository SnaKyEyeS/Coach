#!/usr/bin/env python3
"""Bursts of change between consecutive film frames: pops. From the art review.
    ./run.sh --film DIR --from 1200 --frames 300 && python3 -I tools/pops.py DIR
Needs numpy and Pillow. Near foliage streaming past also scores; look at the
frames it names."""
import sys, glob, numpy as np
from PIL import Image
B = 40
def load(f):
    return np.asarray(Image.open(f).convert("L").resize((960, 540), Image.BILINEAR), dtype=np.float32)
def blocks(d):
    h, w = d.shape
    return d[:h // B * B, :w // B * B].reshape(h // B, B, w // B, B).mean(axis=(1, 3))
for seq in sys.argv[1:]:
    files = sorted(glob.glob(seq + "/*.jpg"))
    fr = [load(f) for f in files]
    d = [blocks(np.abs(fr[i + 1] - fr[i])) for i in range(len(fr) - 1)]
    ev = []
    for i in range(1, len(d) - 1):
        base = np.maximum(d[i - 1], d[i + 1]) + 3.0
        r = d[i] / base
        # ignore the bottom corners / edges where near foliage streams fast
        for (y, x) in zip(*np.where((r > 2.2) & (d[i] > 14))):
            ev.append((float(r[y, x]), i, x * B * 2, y * B * 2, float(d[i][y, x])))
    ev.sort(reverse=True)
    print(seq, "frames", len(fr), "events", len(ev), "mean diff", round(float(np.mean([x.mean() for x in d])), 1))
    for e in ev[:8]:
        print("   ratio %.1f between frame %d and %d at x=%d y=%d (diff %.0f)" % (e[0], e[1], e[1] + 1, e[2], e[3], e[4]))
