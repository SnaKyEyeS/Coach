#!/usr/bin/env python3
"""Writes route.json: a closed loop through the polder. North along the canal to
the village under the church, round it, and home by the wooded dyke and the
mill. Lengths below are metres along the road."""
import json, math, os

# Waypoints [x east, z south] and the S-bend swing (m) on the leg that follows.
WAY = [
    (0, 0, 0), (0, -450, 22), (30, -1100, 32), (-20, -1650, 0), (-20, -1850, 34), (-60, -2500, 0),
    (0, -2800, 36), (130, -3500, 38), (140, -4300, 36), (30, -5100, 30), (-90, -5900, 30),
    (-30, -6600, 0), (30, -7000, 0), (40, -7350, 0), (110, -7750, 0), (135, -7950, 0), (125, -8100, 0),
    (165, -8230, 0), (290, -8290, 0), (460, -8230, 8), (640, -7900, 28), (850, -7300, 34),
    (1000, -6500, 36), (900, -5600, 36), (1050, -4700, 30), (1150, -3900, 0), (1120, -3300, 0),
    (1050, -2700, 0), (960, -2100, 30), (1080, -1300, 36), (900, -550, 30), (720, -50, 0),
    (520, 300, 0), (250, 400, 0), (60, 290, 0), (6, 130, 0),
]


K = 0.82  # the whole map, to hold the loop near 15 km


def cr(p0, p1, p2, p3, t):
    return 0.5 * (2 * p1 + (p2 - p0) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t * t + (3 * p1 - p0 - 3 * p2 + p3) * t ** 3)


WAY = [(x * K, z * K, w * K) for x, z, w in WAY]
dense, swing = [], []
n = len(WAY)
for i in range(n):
    p = [WAY[(i + k - 1) % n] for k in range(4)]
    for k in range(60):
        t = k / 60
        dense.append((cr(*[q[0] for q in p], t), cr(*[q[1] for q in p], t)))
        swing.append(p[1][2] + (p[2][2] - p[1][2]) * t)
S = [0.0]
for a, b in zip(dense, dense[1:]):
    S.append(S[-1] + math.dist(a, b))


def smooth(a, b, x):
    t = min(max((x - a) / (b - a), 0.0), 1.0)
    return t * t * (3 - 2 * t)


# The S-bends: each sample pushed sideways.
bent, phase = [], 0.0
for i, p in enumerate(dense):
    a, b = dense[i - 1], dense[(i + 1) % len(dense)]
    dx, dz = b[0] - a[0], b[1] - a[1]
    d = math.hypot(dx, dz) or 1.0
    if i:
        phase += (S[i] - S[i - 1]) / 430.0
    off = swing[i] * math.sin(2 * math.pi * phase)
    bent.append((p[0] - dz / d * off, p[1] + dx / d * off))
S = [0.0]
for a, b in zip(bent, bent[1:]):
    S.append(S[-1] + math.dist(a, b))
L = S[-1] + math.dist(bent[-1], bent[0])


def s_near(x, z):
    """Distance along the road of the sample nearest a waypoint."""
    return round(S[min(range(len(bent)), key=lambda i: math.dist(bent[i], (x, z)))] / 10) * 10


village = (s_near(40 * K, -7350 * K), s_near(165 * K, -8230 * K))
rise = (s_near(1150 * K, -3900 * K) - 150, s_near(1050 * K, -2700 * K) + 150)


def elevation(s):
    e = 2.4
    e += (0.2 - 2.4) * smooth(village[0] - 200, village[0], s) * (1 - smooth(village[1], village[1] + 200, s))
    e += 15.0 * smooth(rise[0], rise[0] + 620, s) * (1 - smooth(rise[1] - 620, rise[1], s))
    return e


points, s, j = [], 0.0, 0
while s < L - 45:
    while j < len(S) - 2 and S[j + 1] < s:
        j += 1
    t = (s - S[j]) / max(S[j + 1] - S[j], 1e-6)
    a, b = bent[j], bent[j + 1]
    points.append([round(a[0] + (b[0] - a[0]) * t, 1), round(a[1] + (b[1] - a[1]) * t, 1), round(elevation(s), 2)])
    s += 90.0

v0, v1 = village
r0, r1 = rise
wood = v1 + 1300
B1, B2, B3 = 1420, 2250, 4220  # bridges; the canal changes side at the last two
north = lambda metres: round(metres * K)  # a length on the way out
w = wood
scenery = [(0, 780, "canal"), (780, 1320, "polder"), (1320, 1500, "bridge"), (1500, 2050, "lock"),
           (2050, 2750, "farm"), (2750, 3530, "marsh"), (3530, 4270, "meadow"), (4270, 5100, "canal"),
           (5100, v0, "avenue"), (v0, v1, "village"), (v1, w, "wood"), (w, r0, "polder"),
           (r0, r1, "mill"), (r1, r1 + 900, "farm"), (r1 + 900, round(L) + 50, "canal")]
surfaces = [(0, 820, "earth"), (820, 2050, "tarmac"), (2050, 3530, "earth"), (3530, 4270, "cobbles"),
            (4270, 5100, "earth"), (5100, v0, "tarmac"), (v0, v1 + 60, "cobbles"), (v1 + 60, w, "earth"),
            (w, r0 + 200, "tarmac"), (r0 + 200, r1 - 250, "cobbles"), (r1 - 250, round(L) + 50, "earth")]
# [s, near bank from the road centre, width]; first and last the same.
canal = [(0, 6, 12), (740, 6, 12), (900, 7.5, 13), (1480, 6, 12), (1640, 6, 9), (1800, 6, 9), (1970, 6, 13),
         (2380, 7, 12), (2540, 26, 10), (2700, 7, 26), (2950, 7, 56), (3400, 8, 40), (3690, 24, 11),
         (4100, 7, 12), (5100, 6, 12), (5330, 10, 11), (v0 - 100, 10, 11), (v0 + 100, 24, 9), (v1, 24, 9),
         (v1 + 150, 6, 9), (wood, 6, 10), (wood + 500, 7, 24), (r0, 7, 12), (r0 + 400, 46, 12),
         (r1 - 400, 46, 12), (r1, 7, 12), (r1 + 500, 16, 10), (r1 + 1200, 6, 12), (round(L), 6, 12)]


def rows(items):
    return "[\n    " + ",\n    ".join(json.dumps(i) for i in items) + "\n  ]"


farm = lambda s, side, d: {"kind": "farm", "s": s, "side": side, "d": d}
places = [farm(510, -1, 95), farm(1130, -1, 42), {"kind": "lockhouse", "s": 1725, "side": 1, "d": 23},
          farm(2050, -1, 27), farm(2500, 1, 40), farm(3030, 1, 190), farm(3850, -1, 70), farm(4600, -1, 80),
          farm(5535, 1, 55), farm(1560, 1, 170), farm(370, 1, 260), farm(wood + 500, -1, 60),
          {"kind": "mill", "s": (r0 + r1) / 2 + 60, "side": -1, "d": 20.5},
          farm(w + 650, -1, 34), farm(r0 - 500, 1, 30), farm(r1 + 1550, -1, 36), farm(r1 + 350, -1, 32), farm(r1 + 620, 1, 34), farm(r1 + 900, -1, 75), farm(round(L) - 700, -1, 120)]
text = {
    "comment": "Flemish Sky, written by make_route.py. points: [x east, z south, elevation] m. canal: [s, near bank, width]; "
               "it lies right of the road except inside canal_left.",
    "loop": True,
}
body = ["  \"comment\": %s" % json.dumps(text["comment"]), "  \"loop\": true", "  \"points\": " + rows(points),
        "  \"surfaces\": " + rows([{"from": a, "to": b, "surface": k} for a, b, k in surfaces]),
        "  \"scenery\": " + rows([{"from": a, "to": b, "kind": k} for a, b, k in scenery]),
        "  \"canal\": " + rows(canal), "  \"canal_left\": [[%d, %d]]" % (B2, B3),
        "  \"bridges\": [%d, %d, %d]" % (B1, B2, B3), "  \"locks\": [1690, 1760]",
        "  \"barges\": " + json.dumps([300, 740, 1880, 3030, 4500, 4950, wood + 800, round(L) - 500]),
        "  \"church\": [172, -6660]", "  \"tower\": [330, 1150]", "  \"places\": " + rows(places),
        "  \"capture\": " + rows([{"name": "1-willows-and-canal", "at": 232}, {"name": "2-lock", "at": 1620},
                                  {"name": "3-mill-climb", "at": r0 + 430}, {"name": "4-village", "at": v0 - 120}])]
open(os.path.join(os.path.dirname(__file__), "route.json"), "w").write("{\n" + ",\n".join(body) + "\n}\n")
print("length %.0f m, village %s, rise %s" % (L, village, rise))
