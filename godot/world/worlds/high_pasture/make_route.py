#!/usr/bin/env python3
"""Writes route.json: a loop round a high basin, past three tarns."""
import json, math, os


# [x east, z south, height]; ridden clockwise seen from above, from the west side.
WAY = [(-1250, 450, 8), (-1280, -100, 6), (-1150, -650, 22), (-1300, -1100, 68), (-900, -1450, 122), (-300, -1300, 176),
       (150, -1550, 232), (800, -1400, 168), (1200, -950, 112), (1050, -400, 138), (1350, 150, 212), (1400, 750, 142),
       (900, 1150, 74), (350, 950, 32), (-150, 1250, 16), (-800, 1200, 10)]
# The ride's stretches and landmarks, in waypoints (2.5 is half way from the third to the fourth).
STRETCHES = {"lake": (15.9, 1.9), "wall": (2.9, 5.7), "col": (5.7, 6.4), "scree": (6.4, 7.7), "tarn": (7.7, 9.0),
             "climb": (9.0, 10.3), "pines": (10.6, 12.6), "torrent": (12.6, 13.6), "cattle": (13.6, 15.0),
             "hamlet": (15.0, 15.9)}
# [waypoint, side (+1 right, -1 left), road to shore, radius along, across]
LAKES = [(0.75, -1, 13, 280, 170), (8.05, 1, 30, 150, 100), (14.4, 1, 46, 90, 70)]
# [waypoint, side of the apex, road to apex, road to foot on the far side, rise]
FANS = [(6.85, -1, 150, 45, 70), (7.35, -1, 120, 30, 50), (2.45, 1, 170, -12, 40)]
# Where a torrent comes under the road, and from which side it falls.
TORRENTS = [(13.05, -1), (8.75, -1)]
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
# Heights by road distance, not by spline parameter, then eased: even gradients.
knot = [S[i * 80] for i in range(n)] + [L]
high = [w[2] for w in WAY] + [WAY[0][2]]


def straight(x):
    x %= L
    i = next(i for i in range(n) if knot[i + 1] >= x)
    return high[i] + (high[i + 1] - high[i]) * (x - knot[i]) / (knot[i + 1] - knot[i])


bent = [(p[0], p[1], sum(straight(S[i] + d) for d in range(-160, 161, 20)) / 17) for i, p in enumerate(bent)]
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


def along(w):
    """Road distance of a place given in waypoints."""
    return S[int(round((w % n) * 80)) % len(bent)]


def at(w):
    i = int(round((w % n) * 80)) % len(bent)
    a, b = bent[i - 1], bent[(i + 1) % len(bent)]
    d = math.dist(a[:2], b[:2])
    fwd = ((b[0] - a[0]) / d, (b[1] - a[1]) / d)
    return bent[i], fwd, (-fwd[1], fwd[0])


def ridden():
    """The road as the game rides it (core/route.gd): a cubic curve through
    `points`, in plan, sampled every 2 m. It cuts the small windings' corners,
    so a distance along it is not one of `along`."""
    fine = []
    for i in range(len(points)):
        p = [points[(i + k - 1) % len(points)] for k in range(4)]
        fine += [tuple(cr(*[q[a] for q in p], k / 80) for a in (0, 1)) for k in range(80)]
    out, carried = [fine[0]], 0.0
    for a, b in zip(fine, fine[1:]):
        seg = math.dist(a, b)
        while carried + seg >= 2.0:
            t = (2.0 - carried) / seg
            a = (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)
            out.append(a)
            seg -= 2.0 - carried
            carried = 0.0
        carried += seg
    return out


def crossing(line, near):
    """Metres along the ridden road to where it crosses `line`, the crossing
    nearest to the place `near`."""
    road, found = ridden(), []
    for i, (a, b) in enumerate(zip(road, road[1:])):
        for c, d in zip(line, line[1:]):
            r, q = (b[0] - a[0], b[1] - a[1]), (d[0] - c[0], d[1] - c[1])
            den = r[0] * q[1] - r[1] * q[0]
            if not den:
                continue
            t = ((c[0] - a[0]) * q[1] - (c[1] - a[1]) * q[0]) / den
            u = ((c[0] - a[0]) * r[1] - (c[1] - a[1]) * r[0]) / den
            if 0 <= t < 1 and 0 <= u <= 1:
                x = (a[0] + r[0] * t, a[1] + r[1] * t)
                found.append((math.dist(x, near), (i + t) * 2.0))
    return min(found)[1]


lakes = []
for w, side, off, long_, across in LAKES:
    p, fwd, right = at(w)
    scale = 1.0
    while True:
        rx, rz = across * scale, long_ * scale
        cx = p[0] + right[0] * side * (off + rx)
        cz = p[1] + right[1] * side * (off + rx)
        # The long axis lies along the road; kept clear of every other stretch.
        ux, uz = right
        near = min(math.hypot(((q[0] - cx) * ux + (q[1] - cz) * uz) / (rx + 16), ((q[0] - cx) * -uz + (q[1] - cz) * ux) / (rz + 16))
                   for q in bent)
        if near >= 1.0 or scale < 0.45:
            break
        scale *= 0.94
    lakes.append([round(cx, 1), round(cz, 1), round(rx, 1), round(rz, 1), round(p[2] - 2.2, 1), round(math.atan2(uz, ux), 3)])
fans = []
for w, side, apex, foot, rise in FANS:
    p, fwd, right = at(w)
    # A negative foot lies across the road from the apex: the road goes over the fan.
    fx, fz = p[0] + right[0] * side * -foot, p[1] + right[1] * side * -foot
    ax, az = p[0] + right[0] * side * apex, p[1] + right[1] * side * apex
    if side * 0 == 0 and w != 2.45:
        fx, fz = p[0] - right[0] * side * foot, p[1] - right[1] * side * foot
    else:
        fx, fz = p[0] + right[0] * side * abs(foot), p[1] + right[1] * side * abs(foot)
    fans.append([round(fx, 1), round(fz, 1), round(ax, 1), round(az, 1), rise])
torrents = []
for w, side in TORRENTS:
    p, fwd, right = at(w)
    line = []
    for k in range(-14, 15):
        d = k * 16.0
        wig = math.sin(k * 0.8) * 9.0 * min(abs(k) / 3.0, 1.0)
        line.append([round(p[0] + right[0] * side * d + fwd[0] * wig, 1), round(p[1] + right[1] * side * d + fwd[1] * wig, 1)])
    torrents.append({"at": round(crossing(line, p[:2]), 1), "line": line})
story = {k: [round(along(a)), round(along(b))] for k, (a, b) in STRETCHES.items()}
L = round(L)
body = ['  "comment": "High Pasture, written by make_route.py. lakes: [x, z, radius across, radius along, level, turn]; '
        'fans: [foot x, foot z, apex x, apex z, rise] of scree."', '  "loop": true', '  "points": ' + rows(points),
        '  "surfaces": ' + rows([{"from": 0, "to": L + 50, "surface": "earth"}]),
        '  "scenery": ' + rows([{"from": 0, "to": L + 50, "kind": "pasture"}]),
        '  "lakes": ' + rows(lakes),
        '  "fans": ' + rows(fans),
        '  "torrents": ' + rows(torrents),
        '  "story": ' + json.dumps(story),
        '  "capture": ' + rows([{"name": "1-tarn-and-peaks", "at": 330}, {"name": "2-under-the-glacier", "at": 1900},
                                {"name": "3-col", "at": round(along(5.93))}, {"name": "4-hamlet", "at": 9350}])]
open(os.path.join(os.path.dirname(__file__), "route.json"), "w").write("{\n" + ",\n".join(body) + "\n}\n")
print("length %d m" % L)
