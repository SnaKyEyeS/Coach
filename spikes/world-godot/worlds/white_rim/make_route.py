#!/usr/bin/env python3
"""Writes route.json: White Rim Road. The road and the canyon it is cut into
come from the same numbers, written here and read by land.gd: the wall's rim
line, the layers' profile, the White Rim's edge and the river.

The wall faces south and runs east-west. Along the lap: the mesa, the drop by
a long shelf across the red wall and three legs on the slopes under it, the
White Rim bench with the hogback, the climb out the same way up.

x east, z south, y above the bench, metres."""
import json
import math
from pathlib import Path

TOP = 340.0
# (height, distance out from the rim): the canyon wall's cross-section. The
# layers are at these heights everywhere in the world.
PROFILE = [(340, 0), (337, 0.6), (322, 2), (320, 10), (316, 12), (312, 23), (292, 26), (290, 31), (188, 41),
           (184, 50), (160, 90), (112, 150), (108, 170), (70, 232), (66, 241), (52, 248),
           (50, 262), (30, 290), (28, 300), (12, 330), (0, 385)]


def smooth(a, b, v):
    t = min(max((v - a) / (b - a), 0.0), 1.0)
    return t * t * (3.0 - 2.0 * t)


def rim_z(x):
    """The rim line: bays and headlands."""
    near = 75.0 * math.sin(x / 430.0 + 0.4) + 38.0 * math.sin(x / 171.0 + 1.3) + 9.0 * math.sin(x / 67.0)
    far = smooth(2900.0, 3900.0, abs(x - 500.0))
    spur = (430.0 * math.exp(-((x - 640.0) / 260.0) ** 2) + 300.0 * math.exp(-((x - 1800.0) / 240.0) ** 2)
            + 330.0 * math.exp(-((x + 1050.0) / 230.0) ** 2))
    return near + spur + far * 420.0 * math.sin(x / 610.0 + 2.0)


def depth(y):
    for (y1, d1), (y0, d0) in zip(PROFILE, PROFILE[1:]):
        if y >= y0:
            return d1 + (d0 - d1) * min(max((y1 - y) / (y1 - y0), 0.0), 1.0)
    return PROFILE[-1][1]


def depth_smooth(y):
    return sum(depth(y + k * 3.0) for k in range(-4, 5)) / 9.0


def shelf_z(x, y):
    return rim_z(x) + depth_smooth(y)


# The bench road along the White Rim.
def edge_road_z(x):
    return 1150.0 + 48.0 * math.sin(x / 520.0 + 0.6) + 20.0 * math.sin(x / 173.0) + 9.0 * math.sin(x / 47.0)


def bench_y(x):
    """The bench rolls a little and has one hogback."""
    ease = smooth(-900.0, -600.0, x) * (1.0 - smooth(1900.0, 2150.0, x))
    roll = 3.5 * math.sin(x / 190.0) * (1.0 - smooth(380.0, 520.0, x) * (1.0 - smooth(1880.0, 2000.0, x)))
    ramp = min(max((x - 520.0) / 660.0, 0.0), 1.0) - min(max((x - 1220.0) / 660.0, 0.0), 1.0)
    return ease * (roll + 47.0 * ramp)


# Headlands of the White Rim: (centre x, how far out, half width). Between them
# the edge comes back to a few metres from the road: the coves.
HEADLANDS = [(-760, 70, 80), (-470, 120, 90), (-150, 60, 60), (130, 140, 90), (430, 80, 70),
             (690, 45, 55), (900, 14, 80), (1200, 10, 90), (1500, 55, 80), (1790, 130, 90),
             (2080, 90, 80), (2400, 160, 110), (2900, 110, 100)]


def edge_z(x):
    out = 0.0
    for c, h, w in HEADLANDS:
        out = max(out, h * (1.0 - smooth(w * 0.45, w * 0.8, abs(x - c))))
    base = edge_road_z(x) + 6.0 + out * 1.3
    wild = 70.0 * math.sin(x / 140.0) * math.sin(x / 390.0 + 1.0)
    away = smooth(2300.0, 3000.0, abs(x - 700.0))
    return base + away * wild


def river_z(x):
    return 2000.0 + 190.0 * math.sin(x / 640.0 + 2.0) + 70.0 * math.sin(x / 233.0)


TURN = 22.0  # half the hairpins' width along x, and their least across
SPREAD = 190.0  # over which a leg comes back onto the natural slope


class Road:
    def __init__(self):
        self.pts = []  # [x, z, y]
        self.length = 0.0

    def add(self, x, z, y):
        if self.pts:
            d = math.dist((x, z), self.pts[-1][:2])
            if d < 0.05:
                return
            self.length += d
        self.pts.append([x, z, y])


def leg(road, x0, y0, y1, way, grade, turn_in, turn_out):
    """A shelf leg from x0, heading `way` (+1 east), from height y0 to y1.
    Returns where it ends."""
    x, y = x0, y0
    step = 4.0
    climbing = 1.0 if y1 > y0 else -1.0
    # The side a leg is pushed to near a hairpin: inward for the upper leg,
    # outward for the lower one.
    upper_end = climbing < 0
    run = 0.0
    total = abs(y1 - y0) / grade

    def z_at(x, y, run):
        z = shelf_z(x, y)
        if turn_in:
            z += (-1 if climbing > 0 else 1) * TURN * max(0.0, 1.0 - run / SPREAD)
        if turn_out:
            z += (1 if climbing > 0 else -1) * TURN * max(0.0, 1.0 - (total - run) / SPREAD)
        return z

    z = z_at(x, y, 0.0)
    road.add(x, z, y)
    while (y1 - y) * climbing > 0.01:
        nx = x + way * step
        ny = y + climbing * grade * step
        nz = z_at(nx, ny, run + step)
        d = math.dist((x, z), (nx, nz))
        k = min(step / d, 1.0)
        nx = x + way * step * k
        ny = y + climbing * min(grade * d * k, abs(y1 - y))
        run += d * k
        x, y = nx, ny
        z = z_at(x, y, run)
        road.add(x, z, y)
    return x, z, y


def hairpin(road, x, z0, y, way, climbing, grade):
    """Half a turn from (x, z0), heading `way`, back the other way. On a
    descent it swings out (south), on a climb in (north)."""
    out = 1 if climbing < 0 else -1
    y_end = y + climbing * grade * math.pi * 30.0
    z1 = shelf_z(x, y_end) + out * TURN
    mid, half = (z0 + z1) / 2.0, abs(z1 - z0) / 2.0
    half = max(half, TURN)
    mid = z0 + out * half
    n = 24
    for i in range(1, n + 1):
        a = math.pi * i / n
        road.add(x + way * TURN * math.sin(a), mid - out * half * math.cos(a),
                 y + climbing * grade * math.pi * 30.0 * i / n)
    return x, mid + out * half, y_end


def spline(road, way_points, step=8.0):
    """Catmull-Rom through [x, z] points, heights from bench_y or given."""
    p = way_points
    for i in range(1, len(p) - 2):
        a, b, c, d = p[i - 1], p[i], p[i + 1], p[i + 2]
        n = max(int(math.dist(b[:2], c[:2]) / step), 1)
        for k in range(n):
            t = k / n
            out = []
            for j in (0, 1):
                out.append(0.5 * (2 * b[j] + (c[j] - a[j]) * t + (2 * a[j] - 5 * b[j] + 4 * c[j] - d[j]) * t * t
                                  + (3 * b[j] - a[j] - 3 * c[j] + d[j]) * t ** 3))
            if len(b) > 2:
                y = b[2] + (c[2] - b[2]) * t
            else:
                y = bench_y(out[0])
            road.add(out[0], out[1], y)


def build():
    road = Road()
    marks = {}

    # The mesa, from the start to the brink.
    brink_x = -330.0
    start = [[560, rim_z(560) - 120, TOP], [430, rim_z(430) - 135, TOP], [250, rim_z(250) - 150, TOP],
             [40, rim_z(40) - 118, TOP], [-140, rim_z(-140) - 70, TOP], [-260, rim_z(-260) - 26, TOP],
             [brink_x, shelf_z(brink_x, TOP), TOP], [brink_x - 60, shelf_z(brink_x - 60, TOP - 5), TOP - 5]]
    spline(road, start)
    road.add(start[-2][0], start[-2][1], TOP)

    # The drop: the shelf across the red wall, then three legs on the slopes.
    drop = []
    x, y = road.pts[-1][0], road.pts[-1][2]
    heights = [168.0, 112.0, 56.0, 0.0]
    way = -1
    z = road.pts[-1][1]
    for i, y1 in enumerate(heights):
        first = [x, z]
        x, z, y = leg(road, x, y, y1, way, 0.085, i > 0, i < len(heights) - 1)
        if i < len(heights) - 1:
            turn_from = [x, z]
            x, z, y = hairpin(road, x, z, y, way, -1, 0.085)
            marks["turn%d" % len(drop)] = turn_from
        drop.append([first[0], x])
        way = -way

    # The White Rim: out to the edge, along it, and back to the wall.
    foot = road.pts[-1][:]
    bench_from = road.length
    pts = [road.pts[-2][:2], foot[:2], [foot[0] + 190, foot[1] + 120], [foot[0] + 300, foot[1] + 420],
           [foot[0] + 460, edge_road_z(foot[0] + 460) - 60]]
    x = foot[0] + 640
    while x < 2060:
        pts.append([x, edge_road_z(x)])
        x += 45.0
    climb_x = 2320.0
    # Back north, straight at the wall the climb goes up, and a bend on the
    # flat into its first leg.
    pts += [[2200, edge_road_z(2200) - 50], [2520, 1010], [2660, 830], [2650, rim_z(2650) + 560],
            [2500, rim_z(2500) + 455], [2330, shelf_z(2330, 0) + 58], [2290, shelf_z(2290, 0) + 50],
            [2274, shelf_z(2274, 0) + 29], [2288, shelf_z(2288, 0) + 7], [climb_x, shelf_z(climb_x, 0)], [climb_x + 40, shelf_z(climb_x + 40, 3)]]
    road.pts.pop()
    spline(road, [pts[0]] + pts[1:])
    road.add(climb_x, shelf_z(climb_x, 0), 0.0)
    marks["bench_from"] = bench_from

    # The climb out: three legs on the slopes, then one across the red wall.
    climb = []
    x, y, z = climb_x, 0.0, road.pts[-1][1]
    heights = [62.0, 124.0, 180.0, TOP]
    way = 1
    for i, y1 in enumerate(heights):
        first = [x, z]
        x, z, y = leg(road, x, y, y1, way, 0.0705, i > 0, i < len(heights) - 1)
        if i < len(heights) - 1:
            x, z, y = hairpin(road, x, z, y, way, 1, 0.0705)
        climb.append([first[0], x])
        way = -way

    # Back over the mesa to the start.
    top = road.pts[-1][:]
    # The point before the top stands well back, for an even curve.
    tail = [road.pts[-30][:], [top[0], top[1], TOP],
            [top[0] - 110, rim_z(top[0] - 110) - 45, TOP], [top[0] - 260, rim_z(top[0] - 260) - 100, TOP],
            start[0], start[1], start[2]]
    road.pts.pop()
    spline(road, tail)
    return road, drop, climb, marks


def main():
    road, drop, climb, marks = build()
    pts = [[round(p[0], 1), round(p[1], 1), round(p[2], 2)] for p in road.pts]
    # Thin to a point every 8 m at most, closer in the bends.
    out = [pts[0]]
    for i in range(1, len(pts) - 1):
        a, b, c = out[-1], pts[i], pts[i + 1]
        d = math.dist(a[:2], b[:2])
        turn = abs(math.remainder(math.atan2(c[1] - b[1], c[0] - b[0]) - math.atan2(b[1] - a[1], b[0] - a[0]), math.tau))
        if d > 10.0 or (turn > 0.1 and d > 4.0):
            out.append(b)
    along = [0.0]
    for a, b in zip(out, out[1:] + out[:1]):
        along.append(along[-1] + math.dist(a[:2], b[:2]))
    total = along[-1]

    def s_of(x, z, after=0.0):
        best = min((i for i in range(len(out)) if along[i] >= after), key=lambda i: math.dist(out[i][:2], (x, z)))
        return along[best]

    brink = s_of(-330, shelf_z(-330, TOP))
    foot = marks["bench_from"]
    off_mesa = next(along[i] for i in range(len(out)) if along[i] > brink - 80 and out[i][2] < TOP - 3.0)
    climb_foot = s_of(2320, shelf_z(2320, 0), foot + 1000)
    climb_top = s_of(climb[-1][1], shelf_z(climb[-1][1], TOP), climb_foot + 1000)
    hog_up = s_of(560, edge_road_z(560), foot)
    hog_top = s_of(1200, edge_road_z(1200), foot)
    hog_down = s_of(1840, edge_road_z(1840), foot)
    stretches = [("mesa", 0, brink - 60, 0), ("brink", brink - 60, brink + 250, -1)]
    # The void is on the left going west along the south-facing wall, on the
    # right going east.
    turns = [s_of(*marks["turn%d" % i]) for i in range(3)]
    cuts = [brink + 250] + turns + [foot]
    for i in range(4):
        stretches.append(("drop", cuts[i], cuts[i + 1], -1 if i % 2 == 0 else 1))
    stretches += [("foot", foot, foot + 600, 1), ("rim", foot + 600, hog_up, 1), ("hogback", hog_up, hog_down, 1),
                  ("rim", hog_down, climb_foot - 700, 1), ("return", climb_foot - 700, climb_foot, -1)]
    ups = [climb_foot]
    for i, (x0, x1) in enumerate(climb[:-1]):
        ups.append(s_of(x1, shelf_z(x1, [62, 124, 180][i]), ups[-1] + 200))
    ups.append(climb_top)
    for i in range(4):
        stretches.append(("climb", ups[i], ups[i + 1], 1 if i % 2 == 0 else -1))
    stretches.append(("top", climb_top, 99999, -1))
    scenery = [{"kind": k, "from": round(a), "to": round(b), "view": v} for k, a, b, v in stretches]

    xs = [-7000 + 16 * i for i in range(1001)]
    geo = {"x0": xs[0], "dx": 16, "rim": [round(rim_z(x), 1) for x in xs],
           "edge": [round(edge_z(x), 1) for x in xs], "river": [round(river_z(x), 1) for x in xs],
           "profile": PROFILE, "drop": drop, "climb": climb,
           "drop_s": [off_mesa, foot], "climb_s": [climb_foot, climb_top + 20]}
    def view_cost(x):
        lead = (edge_road_z(x + 40) - edge_road_z(x - 10)) / 50.0
        near = max(edge_z(x + d) - edge_road_z(x + d) for d in (-5, 10, 25))
        ahead = max(edge_z(x + d) - edge_road_z(x + d) for d in (70, 110, 150))
        return abs(lead + 0.1) * 120.0 + max(near - 12.0, 0.0) + max(70.0 - ahead, 0.0) * 0.5

    bench_x = min(range(-700, 420, 5), key=view_cost)
    print("bench view at x", bench_x)
    capture = [("1-brink", brink - 45), ("2-mid-drop", turns[1] - 260), ("3-bench", s_of(bench_x, edge_road_z(bench_x), foot)),
               ("4-climb-foot", s_of(2660, 830, foot)), ("5-hogback", hog_top - 40), ("6-cove", s_of(-300, edge_road_z(-300), foot)),
               ("7-mid-climb", (ups[2] + ups[3]) / 2), ("8-mesa", 250), ("9-red-wall", brink + 1350)]
    data = {
        "comment": "Generated by make_route.py; edit that.",
        "loop": True,
        "points": out,
        "surfaces": [{"from": 0, "to": 99999, "surface": "earth"}],
        "scenery": scenery,
        "water": [],
        "geo": geo,
        "capture": [{"name": n, "at": round(a)} for n, a in capture],
    }
    Path(__file__).with_name("route.json").write_text(json.dumps(data) + "\n")
    climbed = sum(max(b[2] - a[2], 0) for a, b in zip(out, out[1:] + out[:1]))
    print("points", len(out), "length", round(total), "climb", round(climbed))
    print("brink", round(brink), "drop foot", round(foot), "hogback", round(hog_up), round(hog_down),
          "climb", round(climb_foot), round(climb_top))
    print("drop legs x", [[round(a), round(b)] for a, b in drop])
    print("climb legs x", [[round(a), round(b)] for a, b in climb])
    print(capture)


if __name__ == "__main__":
    main()
