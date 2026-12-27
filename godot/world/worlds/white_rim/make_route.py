#!/usr/bin/env python3
"""Writes route.json and geo.json: White Rim Road. The road and the canyon it is cut into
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


# The cove under the brink: the rim set back, and a slope in place of the sheer
# wall above COVE_FOOT, so that a stack of short legs has something to stand on.
# Below it nothing moves.
COVE = (-630.0, -320.0)
COVE_FOOT = 232.0
COVE_RUN = 1.7  # m out per m down


def cove_w(x):
    return smooth(COVE[0] - 70.0, COVE[0] + 10.0, x) * (1.0 - smooth(COVE[1] - 10.0, COVE[1] + 80.0, x))


def fan(y):
    return 3.0 + (TOP - y) * COVE_RUN


def cove_bay():
    return fan(COVE_FOOT) - depth(COVE_FOOT)


def depth_at(x, y):
    w = cove_w(x)
    if y >= COVE_FOOT:
        return depth(y) + (fan(y) - depth(y)) * w
    return depth(y) + cove_bay() * w


def rim_z(x):
    """The rim line: bays, headlands and the cove."""
    near = 75.0 * math.sin(x / 430.0 + 0.4) + 38.0 * math.sin(x / 171.0 + 1.3) + 9.0 * math.sin(x / 67.0)
    far = smooth(2900.0, 3900.0, abs(x - 500.0))
    spur = (430.0 * math.exp(-((x - 640.0) / 260.0) ** 2) + 300.0 * math.exp(-((x - 1800.0) / 240.0) ** 2)
            + 150.0 * math.exp(-((x + 1150.0) / 230.0) ** 2))
    return near + spur + far * 420.0 * math.sin(x / 610.0 + 2.0) - cove_bay() * cove_w(x)


def depth(y):
    for (y1, d1), (y0, d0) in zip(PROFILE, PROFILE[1:]):
        if y >= y0:
            return d1 + (d0 - d1) * min(max((y1 - y) / (y1 - y0), 0.0), 1.0)
    return PROFILE[-1][1]


def shelf_z(x, y):
    return rim_z(x) + sum(depth_at(x, min(y + k * 3.0, TOP)) for k in range(-4, 5)) / 9.0


# The bench road along the White Rim.
def edge_road_z(x):
    wild = 48.0 * math.sin(x / 520.0 + 0.6) + 20.0 * math.sin(x / 173.0) + 9.0 * math.sin(x / 47.0)
    # The overlook: the road climbs out south-east onto a point of the White Rim.
    point = smooth(640.0, 1700.0, x) * (1.0 - smooth(1760.0, 2300.0, x))
    return 1150.0 + wild * (1.0 - point) + 330.0 * point


HOGBACK = 65.0  # m the point stands over the bench


def bench_y(x):
    """The bench rolls a little and has one hogback."""
    ease = smooth(-250.0, 50.0, x) * (1.0 - smooth(2300.0, 2500.0, x))
    roll = 3.5 * math.sin(x / 190.0) * (1.0 - smooth(300.0, 420.0, x) * (1.0 - smooth(2400.0, 2500.0, x)))
    ramp = min(max((x - 420.0) / 830.0, 0.0), 1.0) - min(max((x - 1480.0) / 940.0, 0.0), 1.0)
    return ease * (roll + HOGBACK * ramp)


# Headlands of the White Rim: (centre x, how far out, half width). Between them
# the edge comes back to a few metres from the road: the coves.
HEADLANDS = [(-760, 70, 80), (-470, 120, 90), (-150, 60, 60), (130, 140, 90), (430, 80, 70),
             (690, 25, 55), (900, 22, 110), (1060, 20, 120), (1330, 1, 170), (1600, 1, 140), (1790, 60, 90),
             (2080, 90, 80), (2400, 160, 110), (2900, 110, 100)]


def edge_z(x):
    out = 0.0
    for c, h, w in HEADLANDS:
        out = max(out, h * (1.0 - smooth(w * 0.45, w * 0.8, abs(x - c))))
    base = edge_road_z(x) + 6.0 + out * 1.3
    wild = 70.0 * math.sin(x / 140.0) * math.sin(x / 390.0 + 1.0)
    away = smooth(2300.0, 3000.0, abs(x - 700.0))
    # The climb to the overlook runs inland: a ridge stands between it and the
    # air, so the gorge appears at the top.
    ridge = 80.0 * smooth(380.0, 560.0, x) * (1.0 - smooth(1080.0, 1290.0, x))
    return base + away * wild + ridge


# The river: a gooseneck in front of the overlook, its foot towards the road
# and its neck away from it, along the bearing the point looks. Then on to the
# east and west, the same water from everywhere.
APEX = (1970.0, 1880.0)
AXIS = (0.57, 0.82)
# [m up the loop's axis from its foot, m across it; + is the south-west side]
LOOP = [(2000, 520), (1500, 260), (1180, 150), (900, 300), (640, 270), (420, 350), (130, 240), (0, 0),
        (160, -230), (380, -270), (620, -380), (850, -290), (1180, -150), (1500, -250), (2000, -520)]


WIDE = 0.78  # the loop across


def loop_point(u, n):
    n *= WIDE
    return [APEX[0] + AXIS[0] * u - AXIS[1] * n, APEX[1] + AXIS[1] * u + AXIS[0] * n]


def river():
    """The river's middle, west to east: a point about every 25 m."""
    ctrl = [[-12000, 2700], [-7000, 2900], [-4500, 2550], [-2900, 2900], [-1400, 2500], [-300, 2800], [600, 2650],
            [1300, 3200], [2200, 3700], [2900, 3950]]
    ctrl += [loop_point(u, n) for u, n in LOOP]
    ctrl += [[4500, 2300], [5500, 2900], [6500, 3050], [9500, 2800], [13000, 2900]]
    out = Road()
    spline(out, ctrl, 25.0)
    return [[round(p[0], 1), round(p[1], 1)] for p in out.pts]


def neck():
    """The ground the loop holds."""
    return [[round(c) for c in loop_point(u, n)] for u, n in LOOP[1:-1]]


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


def leg(road, x0, y0, y1, way, grade, turn_in, turn_out, swung=TURN):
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
            z += (-1 if climbing > 0 else 1) * swung * max(0.0, 1.0 - run / SPREAD)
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
    y_end = y
    z1 = shelf_z(x, y_end) + out * TURN
    mid, half = (z0 + z1) / 2.0, abs(z1 - z0) / 2.0
    half = max(half, TURN)
    mid = z0 + out * half
    n = 24
    for i in range(1, n + 1):
        a = math.pi * i / n
        road.add(x + way * TURN * math.sin(a), mid - out * half * math.cos(a),
                 y)
    return x, mid + out * half, y_end


BOW = 13.0  # m the two legs of a short turn swing apart, each
BOW_OVER = 110.0  # over which they come back to the slope's own line


def stack(road, y, legs, x_lo, x_hi, grade, climbing, way):
    """`legs` short legs one above another between x_lo and x_hi, joined by
    level half circles; the first heads `way`. The last one is left to the
    caller, to carry on as a traverse: returns (height, way) at its start."""
    length = x_hi - x_lo
    turned = False
    for i in range(legs - 1):
        x0, x1 = (x_hi, x_lo) if way < 0 else (x_lo, x_hi)
        n = int(length / 4.0)
        for k in range(n + 1):
            x = x0 + (x1 - x0) * k / n
            height = y + climbing * grade * length * k / n
            gone = length * k / n
            # Towards its turn a leg swings away from the one it turns into,
            # which lies out (south) going down and in going up.
            bow = climbing * BOW * (1.0 - smooth(0.0, BOW_OVER, length - gone))
            if turned:
                bow -= climbing * BOW * (1.0 - smooth(0.0, BOW_OVER, gone))
            road.add(x, shelf_z(x, height) + bow, height)
        y += climbing * grade * length
        z0 = road.pts[-1][1]
        z1 = shelf_z(x1, y) - climbing * BOW
        half = (z1 - z0) / 2.0
        steps = 24
        for k in range(1, steps + 1):
            a = math.pi * k / steps
            road.add(x1 + way * abs(half) * math.sin(a), z0 + half * (1.0 - math.cos(a)), y)
        way = -way
        turned = True
    return y, way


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


RIVER_Y = -271.0  # the road beside the water
BESIDE = 78.0  # m from the river's middle, on the road's side


def bank_road(x_from, x_to):
    """The river road's level reach: beside the outer bank, from the west arm
    round the loop to the east arm."""
    water = river()
    near = lambda p: min(range(len(water)), key=lambda i: math.dist(water[i], p))
    i0, i1 = near(x_from), near(x_to)
    pts = []
    for i in range(i0, i1 + 1):
        tx, tz = (water[i + 3][j] - water[i - 3][j] for j in (0, 1))
        d = math.hypot(tx, tz)
        pts.append((water[i][0] + tz / d * BESIDE, water[i][1] - tx / d * BESIDE))
    for _ in range(12):  # offsets of a tight bend knot themselves
        pts = [pts[0]] + [tuple((a[j] + 2 * b[j] + c[j]) / 4 for j in (0, 1))
                          for a, b, c in zip(pts, pts[1:], pts[2:])] + [pts[-1]]
    out = [pts[0]]
    for p in pts[1:]:
        if math.dist(p, out[-1]) > 70.0:
            out.append(p)
    return [list(p) for p in out]


def excursion(y0):
    """Down the near wall and the side of the gorge to the water, along it
    round the loop, and out by the east. Returns [x, z, y] about every 6 m and
    the metres at which the river reach begins and ends."""
    # Clear of the lip however it wanders between two points.
    wall = lambda x, off: [x, max(edge_z(x + d) for d in range(-60, 61, 10)) + off - 18]
    down = [[2250, edge_road_z(2250)], [2305, 1160], [2300, 1205]]
    down += [wall(x, 26) for x in range(2200, 949, -90)]
    down += [[820, 1600], [850, 1900], [1100, 2350], [1500, 2750], [1950, 3150], [2350, 3380]]
    bank = bank_road((2600, 3300), (3300, 3150))
    up = [[3620, 2930], [4050, 2520], [4400, 2100], [4470, 1700], [4200, 1420]]
    up += [wall(x, 26) for x in range(3850, 3049, -90)]
    up += [[2900, edge_z(2900) - 6], [2800, edge_z(2800) - 60]]
    ctrl = down + bank + up
    line = Road()
    spline(line, [ctrl[0]] + [c + [0.0] for c in ctrl] + [ctrl[-1]], 6.0)
    pts = [p[:2] for p in line.pts]
    # Clear of the lip everywhere but where the road crosses it: push out what
    # the spline let back, over a stretch long enough to leave no kink.
    push = [max(edge_z(x) + 14.0 - z, 0.0) if 60 < i < len(pts) - 90 and z - edge_z(x) > -40.0 else 0.0
            for i, (x, z) in enumerate(pts)]
    wide = [max(push[max(i - 8, 0):i + 9]) for i in range(len(push))]
    pts = [[x, z + sum(wide[max(i - 8, 0):i + 9]) / len(wide[max(i - 8, 0):i + 9])] for i, (x, z) in enumerate(pts)]
    along = [0.0]
    for a, b in zip(pts, pts[1:]):
        along.append(along[-1] + math.dist(a, b))
    s_at = lambda q: along[min(range(len(pts)), key=lambda i: math.dist(pts[i], q))]
    reach = s_at(bank[0]), s_at(bank[-1])
    top = s_at(up[-3])

    def y_at(s):
        if s < reach[0]:
            return y0 + (RIVER_Y - y0) * s / reach[0]
        if s < reach[1]:
            return RIVER_Y
        return RIVER_Y * max(top - s, 0.0) / (top - reach[1])

    print("descent", round(reach[0]), "river", round(reach[1] - reach[0]), "climb", round(top - reach[1]))
    return [[p[0], p[1], y_at(s)] for p, s in zip(pts, along)], reach


def build():
    road = Road()
    marks = {}

    # The mesa, from the start to the brink.
    notch = -345.0
    lip = shelf_z(notch, TOP)
    start = [[560, rim_z(560) - 120, TOP], [430, rim_z(430) - 135, TOP], [250, rim_z(250) - 160, TOP],
             [40, rim_z(40) - 140, TOP], [-150, rim_z(-150) - 90, TOP], [-270, lip - 30, TOP],
             [notch, lip, TOP], [notch - 60, shelf_z(notch - 60, TOP - 5), TOP - 5]]
    spline(road, start)
    road.add(start[-2][0], start[-2][1], TOP)

    # The drop: the stack in the cove, then two long legs across the wall.
    y, way = stack(road, TOP, 5, -575.0, notch, 0.085, -1, -1)
    marks["stack_foot"] = road.length
    x = road.pts[-1][0]
    middle = y * 0.5 - 3.0
    x, z, y = leg(road, x, y, middle, way, 0.085, True, True, BOW)
    marks["turn0"] = [x, z]
    x, z, y = hairpin(road, x, z, y, way, -1, 0.085)
    x, z, y = leg(road, x, y, 0.0, -way, 0.085, True, False)

    # The White Rim: out to the edge, along it, and back to the wall.
    foot = road.pts[-1][:]
    bench_from = road.length
    pts = [road.pts[-2][:2], foot[:2], [foot[0] + 110, foot[1] + 110], [foot[0] + 220, foot[1] + 340],
           [foot[0] + 420, edge_road_z(foot[0] + 420) - 80]]
    x = foot[0] + 600
    while x < 2060:
        pts.append([x, edge_road_z(x)])
        x += 45.0
    climb_x = 2540.0
    at = shelf_z(climb_x, 0)
    pts += [[2180, edge_road_z(2180) - 10], [2250, edge_road_z(2250)], [2300, edge_road_z(2300)]]
    road.pts.pop()
    spline(road, pts)
    marks["river_from"] = road.length
    way_down, reach = excursion(road.pts[-1][2])
    marks["reach"] = [road.length + reach[0], road.length + reach[1]]
    for x, z, y in way_down[1:]:
        road.add(x, z, y)
    marks["river_to"] = road.length
    # Back north, straight at the stack, and a bend on the flat into its foot.
    pts = [way_down[-12][:2], way_down[-1][:2], [2700, 950], [2680, 760], [2630, at + 270],
           [2590, at + 110], [2565, at + 30], [climb_x, at], [climb_x - 40, shelf_z(climb_x - 40, 3)]]
    spline(road, pts)
    road.add(climb_x, at, 0.0)
    marks["bench_from"] = bench_from
    marks["climb_from"] = road.length

    # The climb out: the stack on the lower slopes, then three long legs.
    y, way = stack(road, 0.0, 5, 2310.0, climb_x, 0.0705, 1, -1)
    x = road.pts[-1][0]
    third = (TOP - y) / 3.0
    heights = [y + third, y + 2.0 * third, TOP]
    for i, y1 in enumerate(heights):
        x, z, y = leg(road, x, y, y1, way, 0.0705, True, i < 2, BOW if i == 0 else TURN)
        if i < 2:
            marks["climb_turn%d" % i] = [x, z]
            x, z, y = hairpin(road, x, z, y, way, 1, 0.0705)
            way = -way

    # Back over the mesa to the start.
    top = road.pts[-1][:]
    # The point before the top stands well back, for an even curve.
    tail = [road.pts[-30][:], [top[0], top[1], TOP],
            [top[0] - 110, rim_z(top[0] - 110) - 45, TOP], [top[0] - 260, rim_z(top[0] - 260) - 100, TOP],
            start[0], start[1], start[2]]
    road.pts.pop()
    spline(road, tail)
    return road, marks


def main():
    road, marks = build()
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

    brink = s_of(-345, shelf_z(-345, TOP))
    foot = marks["bench_from"]
    off_mesa = next(along[i] for i in range(len(out)) if along[i] > brink - 80 and out[i][2] < TOP - 0.1)
    climb_foot = marks["climb_from"]
    climb_top = next(along[i] for i in range(len(out)) if along[i] > climb_foot and out[i][2] > TOP - 0.5)
    stack_foot = s_of(*out[min(range(len(out)), key=lambda i: abs(along[i] - marks["stack_foot"]))][:2], brink)
    turn0 = s_of(*marks["turn0"], brink + 500)
    hog_up = s_of(440, edge_road_z(440), foot)
    hog_top = s_of(1250, edge_road_z(1250), foot)
    hog_down = s_of(2270, edge_road_z(2270), foot)
    at_point = lambda s: s_of(*road_at(s), brink + 2000)

    def road_at(s):
        d = 0.0
        for a, b in zip(road.pts, road.pts[1:]):
            d += math.dist(a[:2], b[:2])
            if d >= s:
                return b[:2]
        return road.pts[-1][:2]

    river_from, river_to = at_point(marks["river_from"]), at_point(marks["river_to"])
    reach = [at_point(s) for s in marks["reach"]]
    # The side the void is on: left going west along a south-facing wall.
    stretches = [("mesa", 0, brink - 90, 0), ("brink", brink - 90, brink + 60, -1),
                 ("drop", brink + 60, brink + 520, 0), ("drop", brink + 520, turn0, -1),
                 ("drop", turn0, foot, 1), ("foot", foot, foot + 500, 1), ("rim", foot + 500, hog_up, 1),
                 ("hogback", hog_up, hog_down, 1), ("rim", hog_down, river_from, 1),
                 ("descent", river_from, reach[0], -1), ("river", reach[0], reach[1], 0),
                 ("ascent", reach[1], river_to, -1), ("rim", river_to, climb_foot - 700, 1),
                 ("return", climb_foot - 700, climb_foot, 0), ("climb", climb_foot, climb_foot + 1300, 0)]
    c0 = s_of(*marks["climb_turn0"], climb_foot + 1500)
    c1 = s_of(*marks["climb_turn1"], c0 + 500)
    stretches += [("climb", climb_foot + 1300, c0, -1), ("climb", c0, c1, 1), ("climb", c1, climb_top, -1),
                  ("top", climb_top, 99999, -1)]
    scenery = [{"kind": k, "from": round(a), "to": round(b), "view": v} for k, a, b, v in stretches]

    xs = [-7000 + 16 * i for i in range(1001)]
    geo = {"x0": xs[0], "dx": 16, "rim": [round(rim_z(x), 1) for x in xs],
           "edge": [round(edge_z(x), 1) for x in xs], "river": river(), "neck": neck(),
           "cove": [COVE[0], COVE[1], COVE_FOOT, COVE_RUN, round(cove_bay(), 1)],
           "overlook": [430, 1180, 1500, 2150],
           "profile": PROFILE,
           # Where the camera rises and turns towards the gorge: in from, full
           # from, full to, out by (m along the lap).
           # [in from, full from, full to, out by (m along the lap), m up,
           # radians of lean at most, x and z looked towards]
           "lift": [[round(hog_top - 350), round(hog_top - 120), round(hog_top + 350), round(hog_top + 650),
                     3.4, 0.35] + [round(c) for c in loop_point(350, 0)],
                    [round(brink - 200), round(brink - 60), round(brink + 120), round(brink + 320),
                     2.4, 0.22, -480, round(shelf_z(-480, 270))]],
           # A little of the flat at each foot is cut too, or the wall's toe
           # stands on the road.
           "drop_s": [off_mesa - 36, foot + 80], "climb_s": [climb_foot - 72, climb_top + 20],
           "river_s": [round(river_from), round(river_to)],
           "river_road": [[round(p[0], 1), round(p[1], 1), round(p[2], 2)] for p in excursion(bench_y(2300))[0]]}

    def view_cost(x):
        lead = (edge_road_z(x + 40) - edge_road_z(x - 10)) / 50.0
        near = max(edge_z(x + d) - edge_road_z(x + d) for d in (-5, 10, 25))
        ahead = max(edge_z(x + d) - edge_road_z(x + d) for d in (70, 110, 150))
        return abs(lead + 0.1) * 120.0 + max(near - 12.0, 0.0) + max(70.0 - ahead, 0.0) * 0.5

    bench_x = min(range(0, 420, 5), key=view_cost)
    print("bench view at x", bench_x)
    capture = [("1-brink", brink - 1), ("2-mid-drop", brink + 1500), ("3-bench", s_of(bench_x, edge_road_z(bench_x), foot)),
               ("4-climb-foot", climb_foot - 380), ("5-overlook", hog_top), ("6-cove", s_of(-100, edge_road_z(-100), foot)),
               ("7-mid-climb", c0 - 400), ("8-mesa", 250), ("9-red-wall", turn0 - 200),
               ("o1-foot", hog_top - 450), ("o2-up", hog_top - 250), ("o3-near", hog_top - 100),
               ("o4-lip", hog_top + 100), ("o5-lip", hog_top + 250), ("o6-down", hog_top + 420),
               ("s1-stack", brink + 90), ("s2-stack", brink + 320), ("s3-climb", climb_foot - 80),
               ("d-drop-foot", foot - 150),
               ("r1-leave", river_from + 60), ("r2-under-lip", river_from + 700),
               ("r3-down", (river_from + reach[0]) / 2 + 300), ("r4-arrive", reach[0] - 350),
               ("r5-water", reach[0] + 250), ("r6-neck", (reach[0] + reach[1]) / 2),
               ("r7-east", reach[1] - 200), ("r8-up", reach[1] + 900), ("r9-wall", river_to - 700)]
    # The second half of the climb: over the bench and up the wall.
    capture += [("k%d" % (i + 1), river_to + (climb_top - river_to) * (i + 0.5) / 8) for i in range(8)]
    capture += [("v%d" % i, climb_foot + (climb_top - climb_foot) * f - 35.0) for i, f in enumerate((0.07, 0.27, 0.46, 0.65, 0.83))]
    capture += [("v6", reach[1] + 2865)]
    capture += [("t1", brink + 4470), ("t2", brink + 4890)]
    capture += [("b1", climb_foot - 620), ("b2", climb_foot - 160)]
    capture += [("c%d" % i, climb_foot + (climb_top - climb_foot) * f - 45.0) for i, f in enumerate((0.17, 0.36, 0.55, 0.74, 0.91))]
    print("river road", round(river_from), "reach", [round(r) for r in reach], "to", round(river_to))
    print("overlook", round(hog_up), round(hog_top), round(hog_down), "stack foot", round(stack_foot))
    data = {
        "comment": "Generated by make_route.py; edit that.",
        "loop": True,
        "points": out,
        "surfaces": [{"from": 0, "to": 99999, "surface": "earth"}],
        "scenery": scenery,
        "water": [],
        # The named places of the lap, in the order they are ridden.
        "landmarks": [{"name": n, "at_m": round(a)} for n, a in sorted([
            ("The rim", 0), ("The brink", brink), ("The drop", brink + 520), ("The cove", s_of(-100, edge_road_z(-100), foot)),
            ("Spire bench", s_of(bench_x, edge_road_z(bench_x), foot)), ("Gooseneck overlook", hog_top),
            ("The wash", river_from), ("The river road", reach[0]), ("The climb", reach[1])]
            + [(n, climb_foot + (climb_top - climb_foot) * f) for n, f in
               [("The fallen block", 0.17), ("The needles", 0.36), ("The arch", 0.55), ("Second needles", 0.74),
                ("The gate", 0.91),
                ("Varnish wall", 0.65), ("The alcove", 0.27), ("Talus fan", 0.46), ("The white band", 0.07),
                ("Hanging garden", 0.83), ]]
            + [("Lone butte", climb_foot - 450), ("The spring", climb_foot - 80), ("Toadstools", brink + 4550), ("The dry wash", brink + 4950),
               ("The domes", 320), ("Standing rocks", 700),
               ("Black streaks", reach[1] + 2900)], key=lambda e: e[1])],
        "capture": [{"name": n, "at": round(a)} for n, a in capture],
    }
    Path(__file__).with_name("route.json").write_text(json.dumps(data) + "\n")
    # What the land is made of, for land.gd: nothing the kit reads of a route.
    Path(__file__).with_name("geo.json").write_text(json.dumps(geo) + "\n")
    climbed = sum(max(b[2] - a[2], 0) for a, b in zip(out, out[1:] + out[:1]))
    print("points", len(out), "length", round(total), "climb", round(climbed))
    print("brink", round(brink), "drop foot", round(foot), "hogback", round(hog_up), round(hog_down),
          "climb", round(climb_foot), round(climb_top))
    print(capture)


if __name__ == "__main__":
    main()
