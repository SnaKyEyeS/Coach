#!/usr/bin/env python3
"""Writes route.json: a loop round a high basin, past three tarns."""
import json, math, os

# [x east, z south, height]; ridden clockwise seen from above, from the west side.
WAY = [(-1250, 450, 0), (-1280, -100, 3), (-1150, -650, 12), (-1300, -1100, 24), (-900, -1450, 34), (-300, -1300, 22),
       (150, -1550, 30), (800, -1400, 46), (1200, -950, 40), (1050, -400, 18), (1350, 150, 14), (1400, 750, 28),
       (900, 1150, 20), (350, 950, 6), (-150, 1250, 12), (-800, 1200, 10)]
# [share of the loop, side (+1 right, -1 left), road to shore, radius along, across]
LAKES = [(0.050, -1, 34, 150, 85), (0.27, 1, 40, 250, 170), (0.56, 1, 36, 170, 120), (0.80, -1, 40, 140, 90)]
# [share of the loop, side, road to foot, length of the fan, rise]
FANS = [(0.095, 1, 9, 180, 36), (0.40, -1, 12, 200, 44), (0.69, -1, 10, 140, 26)]


def cr(p0, p1, p2, p3, t):
    return 0.5 * (2 * p1 + (p2 - p0) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t * t + (3 * p1 - p0 - 3 * p2 + p3) * t ** 3)


dense = []
n = len(WAY)
for i in range(n):
    p = [WAY[(i + k - 1) % n] for k in range(4)]
    for k in range(80):
        t = k / 80
        dense.append(tuple(cr(*[q[a] for q in p], t) for a in range(3)))
S = [0.0]
for a, b in zip(dense, dense[1:]):
    S.append(S[-1] + math.dist(a[:2], b[:2]))
# Small windings on top of the big shape.
bent = []
for i, p in enumerate(dense):
    a, b = dense[i - 1], dense[(i + 1) % len(dense)]
    dx, dz = b[0] - a[0], b[1] - a[1]
    d = math.hypot(dx, dz) or 1.0
    off = 24 * math.sin(2 * math.pi * S[i] / 410.0)
    bent.append((p[0] - dz / d * off, p[1] + dx / d * off, p[2]))
S = [0.0]
for a, b in zip(bent, bent[1:]):
    S.append(S[-1] + math.dist(a[:2], b[:2]))
L = S[-1] + math.dist(bent[-1][:2], bent[0][:2])
points, s, j = [], 0.0, 0
while s < L - 45:
    while j < len(S) - 2 and S[j + 1] < s:
        j += 1
    t = (s - S[j]) / max(S[j + 1] - S[j], 1e-6)
    a, b = bent[j], bent[j + 1]
    points.append([round(a[k] + (b[k] - a[k]) * t, 1) for k in range(3)])
    s += 90.0


def rows(items):
    return "[\n    " + ",\n    ".join(json.dumps(i) for i in items) + "\n  ]"


def at(share):
    want = share * L
    i = min(range(len(S)), key=lambda k: abs(S[k] - want))
    a, b = bent[i - 1], bent[(i + 1) % len(bent)]
    d = math.dist(a[:2], b[:2])
    fwd = ((b[0] - a[0]) / d, (b[1] - a[1]) / d)
    return bent[i], fwd, (-fwd[1], fwd[0])


lakes = []
for share, side, off, along, across in LAKES:
    p, fwd, right = at(share)
    scale = 1.0
    while True:
        rx, rz = across * scale, along * scale
        cx = p[0] + right[0] * side * (off + rx)
        cz = p[1] + right[1] * side * (off + rx)
        # The long axis lies along the road; kept clear of every other stretch.
        ux, uz = right
        near = min(math.hypot(((q[0] - cx) * ux + (q[1] - cz) * uz) / (rx + 20), ((q[0] - cx) * -uz + (q[1] - cz) * ux) / (rz + 20))
                   for q in bent)
        if near >= 1.0 or scale < 0.4:
            break
        scale *= 0.92
    lakes.append([round(cx, 1), round(cz, 1), round(rx, 1), round(rz, 1), round(p[2] - 3.5, 1), round(math.atan2(uz, ux), 3)])
fans = []
for share, side, off, length, rise in FANS:
    p, fwd, right = at(share)
    foot = [p[0] + right[0] * side * off, p[1] + right[1] * side * off]
    fans.append([round(foot[0], 1), round(foot[1], 1), round(foot[0] + right[0] * side * length, 1),
                 round(foot[1] + right[1] * side * length, 1), rise])
L = round(L)
body = ['  "comment": "High Pasture, written by make_route.py. lakes: [x, z, radius across, radius along, level, turn]; '
        'fans: [foot x, foot z, apex x, apex z, rise] of scree."', '  "loop": true', '  "points": ' + rows(points),
        '  "surfaces": ' + rows([{"from": 0, "to": L + 50, "surface": "earth"}]),
        '  "scenery": ' + rows([{"from": 0, "to": L + 50, "kind": "pasture"}]),
        '  "lakes": ' + rows(lakes),
        '  "fans": ' + rows(fans),
        '  "places": ' + rows([{"kind": "hut", "x": -1600, "z": -440}, {"kind": "hut", "x": 930, "z": 420},
                               {"kind": "hut", "x": -380, "z": 1330}]),
        '  "capture": ' + rows([{"name": "1-tarn-and-peaks", "at": round(L * 0.045)}, {"name": "2-scree", "at": round(L * 0.09)},
                                {"name": "3-great-lake", "at": round(L * 0.27)}, {"name": "4-under-the-glacier", "at": round(L * 0.306)}])]
open(os.path.join(os.path.dirname(__file__), "route.json"), "w").write("{\n" + ",\n".join(body) + "\n}\n")
print("length %d m" % L)
