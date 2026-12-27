extends RefCounted
## The patterned manner: flat silhouettes carrying drawn, repeating marks. One
## surface each, "patterned", for kits/patterned/shaders/solid.gdshader, which
## draws the marks by the code in UV.x; colours in the vertices, passed in.

const S := "patterned"
const PLAIN := 0.0
const STITCHED := 1.0
const BEDDED := 2.0
const LIT := 3.0  ## a window: no light or air on it
const BLADE := 4.0
const BARK := 5.0  ## gold lines up a great trunk; model it in metres about the origin
const FRINGE := 6.0
const BEECH := 7.0  ## gold stitches down the hanging teeth of a bough


## A triangle looking towards `hint`, all of one normal.
static func face(kit: MeshKit, a: Vector3, b: Vector3, c: Vector3, hint: Vector3, col: Color, code := PLAIN) -> void:
	var n := (c - a).cross(b - a)
	if n.dot(hint) < 0.0:
		var t := b
		b = c
		c = t
		n = -n
	n = n.normalized()
	var i := kit.vertex(S, a, n, col, Vector2(code, 0))
	kit.vertex(S, b, n, col, Vector2(code, 0))
	kit.vertex(S, c, n, col, Vector2(code, 0))
	kit.index(S, i, i + 1, i + 2)


static func panel(kit: MeshKit, a: Vector3, b: Vector3, c: Vector3, d: Vector3, hint: Vector3, col: Color, code := PLAIN) -> void:
	face(kit, a, b, c, hint, col, code)
	face(kit, a, c, d, hint, col, code)


static func box(kit: MeshKit, centre: Vector3, ext: Vector3, col: Color, basis := Basis.IDENTITY, code := PLAIN) -> void:
	var p: Array[Vector3] = []
	for k in 8:
		var o := Vector3(ext.x if k & 1 else -ext.x, ext.y if k & 2 else -ext.y, ext.z if k & 4 else -ext.z)
		p.append(centre + basis * (o * 0.5))
	for q: Array in [[0, 1, 3, 2], [5, 4, 6, 7], [4, 0, 2, 6], [1, 5, 7, 3], [2, 3, 7, 6], [4, 5, 1, 0]]:
		var mid: Vector3 = (p[q[0]] + p[q[2]]) * 0.5
		panel(kit, p[q[0]], p[q[1]], p[q[2]], p[q[3]], mid - centre, col, code)


static func cone(kit: MeshKit, base: Vector3, radius: float, height: float, sides: int, col: Color,
		code := PLAIN, turn := 0.0) -> void:
	var tip := base + Vector3(0, height, 0)
	for i in sides:
		var a := turn + TAU * i / sides
		var b := turn + TAU * (i + 1) / sides
		var p := base + Vector3(cos(a), 0, sin(a)) * radius
		var q := base + Vector3(cos(b), 0, sin(b)) * radius
		face(kit, p, q, tip, (p + q) * 0.5 - base + Vector3.UP * 0.001, col, code)


## A fir, 1 high: skirts of drooping teeth, many and fine near to, the same
## outline in fewer strokes far off (`tiers` and `teeth`).
static func fir(col: Color, tiers: int, teeth: int, variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 200 + variant
	if tiers > 6:
		cone(kit, Vector3.ZERO, 0.03, 0.3, 5, col.darkened(0.3))
	for i in tiers:
		var t := float(i) / tiers
		var y := 0.07 + 0.83 * t
		var r := (0.2 * pow(1.0 - t, 0.8) + 0.025) * rng.randf_range(0.88, 1.1)
		var h := 0.86 / tiers * 2.1
		if i == tiers - 1:
			h = 1.0 - y
		var apex := Vector3(0, y + h, 0)
		var turn := rng.randf() * TAU
		for k in teeth:
			var a := turn + TAU * k / teeth
			var b := turn + TAU * (k + 0.5) / teeth
			var c := turn + TAU * (k + 1) / teeth
			var long := r * rng.randf_range(0.9, 1.18)
			var p0 := Vector3(cos(a) * r * 0.55, y + h * 0.16, sin(a) * r * 0.55)
			var tip := Vector3(cos(b) * long, y - h * 0.12, sin(b) * long)
			var p1 := Vector3(cos(c) * r * 0.55, y + h * 0.16, sin(c) * r * 0.55)
			var out := Vector3(cos(b), 0.6, sin(b))
			face(kit, p0, tip, apex, out, col, STITCHED)
			face(kit, tip, p1, apex, out, col, STITCHED)
	return kit


## A fountain of fine arching blades with a bead at the end of each, about 1
## high and 1.6 across.
static func tuft(col: Color, bead: Color, blades: int, segments: int, width: float, variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 300 + variant
	for i in blades:
		var a := TAU * i / blades + rng.randf_range(-0.25, 0.25)
		var out := Vector3(cos(a), 0, sin(a))
		var side := Vector3(-sin(a), 0, cos(a))
		var reach := rng.randf_range(0.3, 0.85)
		var height := rng.randf_range(0.6, 1.0)
		var bend := rng.randf_range(0.55, 0.85)
		var at := func(t: float) -> Vector3:
			return out * reach * t + Vector3(0, height * (2.0 * t - bend * 2.0 * t * t) / (2.0 - 2.0 * bend + 0.35), 0)
		for k in segments:
			var t0 := float(k) / segments
			var t1 := float(k + 1) / segments
			var w0 := width * (1.0 - 0.65 * t0)
			var w1 := width * (1.0 - 0.65 * t1)
			var p0: Vector3 = at.call(t0)
			var p1: Vector3 = at.call(t1)
			var c0 := Color(col.r, col.g, col.b, t0 * t0)
			var c1 := Color(col.r, col.g, col.b, t1 * t1)
			var n := kit.vertex(S, p0 - side * w0, Vector3.UP, c0, Vector2(BLADE, 0))
			kit.vertex(S, p0 + side * w0, Vector3.UP, c0, Vector2(BLADE, 0))
			kit.vertex(S, p1 + side * w1, Vector3.UP, c1, Vector2(BLADE, 0))
			kit.vertex(S, p1 - side * w1, Vector3.UP, c1, Vector2(BLADE, 0))
			kit.index(S, n, n + 1, n + 2)
			kit.index(S, n, n + 2, n + 3)
		var tip: Vector3 = at.call(1.0)
		var r := width * 1.9
		var c := Color(bead.r, bead.g, bead.b, 1.0)
		for dir: Vector3 in [side, out]:
			var u := dir * r
			var up := Vector3(0, r, 0)
			face(kit, tip - u, tip + up, tip + u, dir.cross(Vector3.UP), c, BLADE)
			face(kit, tip - u, tip + u, tip - up, dir.cross(Vector3.UP), c, BLADE)
	return kit


## A crooked five-sided column of bedded rock with a broken, sloping head.
static func prism(kit: MeshKit, base: Vector3, radius: float, height: float, rng: RandomNumberGenerator,
		col: Color, taper := 0.8, point := 0.45) -> void:
	var lean := Vector3(rng.randf_range(-0.12, 0.12), 0, rng.randf_range(-0.12, 0.12)) * height
	var turn := rng.randf() * TAU
	var tilt := Vector2(rng.randf_range(-0.9, 0.9), rng.randf_range(-0.9, 0.9))
	var low: Array[Vector3] = []
	var head: Array[Vector3] = []
	for i in 5:
		var a := turn + TAU * i / 5.0 + rng.randf_range(-0.3, 0.3)
		var out := Vector3(cos(a), 0, sin(a)) * radius * rng.randf_range(0.75, 1.3)
		low.append(base + out * 1.2)
		var y := height + (out.x * tilt.x + out.z * tilt.y)
		head.append(base + lean + out * taper + Vector3(0, y, 0))
	var centre := base + lean * 0.5 + Vector3(0, height * 0.5, 0)
	var crown := base + lean + Vector3(0, height + radius * rng.randf_range(0.1, 0.8) * point / 0.45, 0)
	for i in 5:
		var j := (i + 1) % 5
		var mid := (low[i] + low[j] + head[i] + head[j]) * 0.25
		panel(kit, low[i], low[j], head[j], head[i], mid - centre, col, BEDDED)
		face(kit, head[i], head[j], crown, mid - centre + Vector3(0, height, 0), col.lightened(0.12))


## A block of bedded rock, about 1 across and 0.7 high.
static func rock(col: Color, variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 400 + variant
	var v: Array[Vector3] = []
	for p: Vector3 in MeshKit._ICO_V:
		v.append(p * 0.55 * rng.randf_range(0.65, 1.25) * Vector3(1.0, 0.8, 1.0) + Vector3(0, 0.2, 0))
	for f in range(0, MeshKit._ICO_I.size(), 3):
		var a := v[MeshKit._ICO_I[f]]
		var b := v[MeshKit._ICO_I[f + 1]]
		var c := v[MeshKit._ICO_I[f + 2]]
		face(kit, a, b, c, (a + b + c) / 3.0 - Vector3(0, 0.2, 0), col, BEDDED)
	return kit


## A stone house with a steep roof and lit windows, added to `kit`; its front
## (the long side with the door) looks to +z.
static func house(kit: MeshKit, at: Vector3, yaw: float, w: float, d: float, h: float,
		wall: Color, roof: Color, glow: Color) -> void:
	var b := Basis(Vector3.UP, yaw)
	var p := func(x: float, y: float, z: float) -> Vector3: return at + b * Vector3(x, y, z)
	var hw := w * 0.5
	var hd := d * 0.5
	var ridge := h + d * 0.62
	for f: float in [-1.0, 1.0]:
		panel(kit, p.call(-hw, -1.5, hd * f), p.call(hw, -1.5, hd * f), p.call(hw, h, hd * f), p.call(-hw, h, hd * f), b * Vector3(0, 0, f), wall, BEDDED)
		panel(kit, p.call(hw * f, -1.5, -hd), p.call(hw * f, -1.5, hd), p.call(hw * f, h, hd), p.call(hw * f, h, -hd), b * Vector3(f, 0, 0), wall, BEDDED)
		face(kit, p.call(hw * f, h, -hd), p.call(hw * f, h, hd), p.call(hw * f, ridge, 0), b * Vector3(f, 0, 0), wall)
		panel(kit, p.call(-hw - 0.4, ridge + 0.15, 0), p.call(hw + 0.4, ridge + 0.15, 0),
			p.call(hw + 0.4, h - 0.3, (hd + 0.6) * f), p.call(-hw - 0.4, h - 0.3, (hd + 0.6) * f), b * Vector3(0, 1, f), roof)
		var count := maxi(int(w / 2.4), 1)
		for i in count:
			var x := (i + 0.5) * w / count - hw
			var z := (hd + 0.05) * f
			panel(kit, p.call(x - 0.32, h * 0.32, z), p.call(x + 0.32, h * 0.32, z),
				p.call(x + 0.32, h * 0.72, z), p.call(x - 0.32, h * 0.72, z), b * Vector3(0, 0, f), glow, LIT)


## A tapered trunk with a flared foot, about the y axis, in metres.
static func trunk(kit: MeshKit, radius: float, height: float, sides: int, col: Color, code: float,
		rng: RandomNumberGenerator, rings := 5) -> void:
	var levels := [[-0.6, 2.0], [0.5, 1.4], [1.8, 1.08]]
	for k in range(1, rings + 1):
		var t := float(k) / rings
		levels.append([lerpf(1.8, height, t), 1.0 - 0.45 * t])
	var root: Array[float] = []
	for i in sides:
		root.append(rng.randf_range(0.8, 1.35))
	for l in levels.size() - 1:
		var a: Array = levels[l]
		var b: Array = levels[l + 1]
		for i in sides:
			var u := TAU * i / sides
			var v := TAU * (i + 1) / sides
			var at := func(angle: float, level: Array, k: int) -> Vector3:
				var r: float = radius * level[1] * (root[k % sides] if level[1] > 1.2 else 1.0)
				return Vector3(cos(angle) * r, level[0], sin(angle) * r)
			panel(kit, at.call(u, a, i), at.call(v, a, i + 1), at.call(v, b, i + 1), at.call(u, b, i),
				Vector3(cos((u + v) * 0.5), 0, sin((u + v) * 0.5)), col, code)


## A bough reaching out from `from` towards `dir` (flat), arching and then
## hanging, fringed with `teeth` long points.
static func bough(kit: MeshKit, from: Vector3, dir: Vector3, length: float, teeth: int, col: Color,
		rng: RandomNumberGenerator) -> void:
	var side := dir.cross(Vector3.UP)
	var spine := func(t: float) -> Vector3:
		return from + dir * length * t + Vector3(0, length * (0.3 * sin(PI * t * 0.85) - 0.16 * t * t), 0)
	for i in teeth:
		var t0 := float(i) / teeth
		var t1 := float(i + 1) / teeth
		var a: Vector3 = spine.call(t0)
		var b: Vector3 = spine.call(t1)
		var hang := length * (0.3 - 0.14 * t0) * rng.randf_range(0.75, 1.2)
		var thick := Vector3(0, length * 0.05 * (1.0 - t0 * 0.7), 0)
		panel(kit, a + thick, b + thick * 0.8, b - thick, a - thick, side, col, FRINGE)
		for f: float in [-1.0, 1.0]:
			var tip := (a + b) * 0.5 + side * f * length * 0.14 * (1.0 - t0 * 0.6) + Vector3(0, -hang * (0.7 if f > 0.0 else 1.0), 0)
			face(kit, a, b, tip, side * f + Vector3.UP * 0.3, col.lightened(0.04) if f > 0.0 else col, FRINGE)
