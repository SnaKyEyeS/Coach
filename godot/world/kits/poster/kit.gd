extends RefCounted
## The flat-poster manner: designed shapes in flat colour, no texture. Every
## mesh has one surface, "poster", for kits/poster/shaders/solid.gdshader; the
## tones come from the faces' directions, the colours from the vertices.
##
## Plants are about one unit of their nominal size (see each) and stand on y = 0.

const S := "poster"


## A triangle whose face looks towards `hint`.
## `code` is ROCK for faces that the shader draws joints and beds on.
static func face(kit: MeshKit, a: Vector3, b: Vector3, c: Vector3, hint: Vector3, col: Color, code := 0.0) -> void:
	var n := (c - a).cross(b - a)
	if n.dot(hint) < 0.0:
		var t := b
		b = c
		c = t
		n = -n
	if code == 0.0:
		kit.tri(S, a, b, c, col)
		return
	n = n.normalized()
	var i := kit.vertex(S, a, n, col, Vector2(code, 0))
	kit.vertex(S, b, n, col, Vector2(code, 0))
	kit.vertex(S, c, n, col, Vector2(code, 0))
	kit.index(S, i, i + 1, i + 2)


static func panel(kit: MeshKit, a: Vector3, b: Vector3, c: Vector3, d: Vector3, hint: Vector3, col: Color, code := 0.0) -> void:
	face(kit, a, b, c, hint, col, code)
	face(kit, a, c, d, hint, col, code)


## A cone of flat facets, open below except for a shallow underside.
static func cone(kit: MeshKit, base: Vector3, radius: float, height: float, sides: int,
		col: Color, sway := 0.0, turn := 0.0) -> void:
	var tip := base + Vector3(0, height, 0)
	var c := Color(col.r, col.g, col.b, sway)
	for i in sides:
		var a := turn + TAU * i / sides
		var b := turn + TAU * (i + 1) / sides
		var p := base + Vector3(cos(a) * radius, 0, sin(a) * radius)
		var q := base + Vector3(cos(b) * radius, 0, sin(b) * radius)
		var out := (p + q) * 0.5 - base
		face(kit, p, q, tip, out + Vector3.UP * radius * radius / height, c)
		face(kit, p, q, base + Vector3(0, height * 0.12, 0), Vector3.DOWN, c.darkened(0.2))


## A fir, 1 high: stacked skirts.
static func fir(col: Color, trunk: Color, tiers: int, sides: int, variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var turn := variant * 0.4
	if tiers > 2:
		cone(kit, Vector3.ZERO, 0.035, 0.3, 5, trunk)
	for i in tiers:
		var t := float(i) / tiers
		var r := (0.24 - 0.17 * t) * (1.0 + 0.06 * ((i + variant) % 2))
		var h := (1.0 - (0.1 + 0.8 * t)) if i == tiers - 1 else 0.86 / tiers * 1.75
		cone(kit, Vector3(0, 0.1 + 0.8 * t, 0), r, h, sides, col, 0.4 * t, turn + i * 0.7)
	return kit


## Flat shapes that turn to the eye: the shader places each vertex `off`
## across and above its `at`, so that a leaf mass keeps its drawn outline from
## every side. A front shape lies a little nearer the eye than a back one.
static func flat(kit: MeshKit, at: Vector3, outline: PackedVector2Array, col: Color, front: bool) -> void:
	var code := 40.0 if front else 10.0
	var mid := Vector2.ZERO
	var reach := 0.0
	for p in outline:
		mid += p / outline.size()
		reach = maxf(reach, p.length())
	var first := kit.vertex(S, at, Vector3.UP, col, Vector2(code + mid.x, mid.y))
	for p in outline:
		kit.vertex(S, at, Vector3.UP, col, Vector2(code + p.x, p.y))
	for i in outline.size():
		kit.index(S, first, first + 1 + i, first + 1 + (i + 1) % outline.size())
	# Slivers of no size at the shape's reach, so that the mesh's bounds hold it.
	for o: Vector3 in [Vector3(-reach, -reach, -reach), Vector3(reach, reach, reach)]:
		var v := kit.vertex(S, at + o, Vector3.UP, col)
		kit.index(S, v, v, v)


## A scalloped disc: the outline of a clump of leaves.
static func _scallop(centre: Vector2, radius: float, points: int, bumps: int, phase: float, squash := 0.9) -> PackedVector2Array:
	var out := PackedVector2Array()
	for i in points:
		var a := TAU * i / points
		var r := radius * (0.9 + 0.2 * absf(sin(a * bumps * 0.5 + phase)))
		out.append(centre + Vector2(cos(a), sin(a) * squash) * r)
	return out


## A poplar, 1 high: a flat flame, its sunny half lighter.
static func poplar(col: Color, trunk: Color, variant: int) -> MeshKit:
	var kit := MeshKit.new()
	cone(kit, Vector3.ZERO, 0.02, 0.2, 5, trunk)
	var rng := RandomNumberGenerator.new()
	rng.seed = 30 + variant
	var half := [0.03, 0.095, 0.125, 0.13, 0.12, 0.1, 0.072, 0.04, 0.0]
	var right := PackedVector2Array()
	var left := PackedVector2Array()
	for i in half.size():
		var y := lerpf(0.1, 1.0, float(i) / (half.size() - 1))
		var w: float = half[i] * rng.randf_range(0.88, 1.12)
		right.append(Vector2(w, y - 0.5))
		left.append(Vector2(-w * rng.randf_range(0.9, 1.1), y - 0.5 + 0.02))
	var whole := right.duplicate()
	for i in range(left.size() - 2, -1, -1):
		whole.append(left[i])
	flat(kit, Vector3(0, 0.5, 0), whole, col, false)
	var lit := PackedVector2Array()
	for p in left:
		lit.append(Vector2(p.x * 0.82, p.y * 0.96 + 0.01))
	lit.append(Vector2(0.012, 0.3))
	lit.append(Vector2(-0.005, -0.36))
	flat(kit, Vector3(0, 0.5, 0), lit, col.lightened(0.16), true)
	return kit


## A rounded leaf mass as a poster draws it: a dark scalloped disc and a
## lighter one up and towards the sun, leaving a dark crescent underneath.
static func puff(kit: MeshKit, centre: Vector3, size: float, dark: Color, light: Color,
		rng: RandomNumberGenerator, sway := 0.12, detail := 1) -> void:
	var dk := Color(dark.r, dark.g, dark.b, sway)
	var lt := Color(light.r, light.g, light.b, sway)
	var points := 22 if detail > 1 else 9
	var phase := rng.randf() * TAU
	flat(kit, centre, _scallop(Vector2.ZERO, size * 1.05, points, 9, phase), dk, false)
	flat(kit, centre, _scallop(Vector2(-0.14, 0.2) * size, size * 0.76, points, 7, phase + 1.0), lt, true)
	if detail > 1:
		# A few leaves of light below the mass's lit part.
		for n in 3:
			var at := Vector2(rng.randf_range(-0.6, 0.55), rng.randf_range(-0.55, -0.15)) * size
			flat(kit, centre, _scallop(at, size * rng.randf_range(0.1, 0.17), 8, 4, phase), lt, true)


static func _up(kit: MeshKit, a: Vector3, b: Vector3, c: Vector3, col: Color) -> void:
	var i := kit.vertex(S, a, Vector3.UP, col)
	kit.vertex(S, b, Vector3.UP, col)
	kit.vertex(S, c, Vector3.UP, col)
	kit.index(S, i, i + 1, i + 2)


## A clump of rounded leaf masses, about 1 across and 0.6 high.
static func shrub(dark: Color, light: Color, lumps: int, variant: int, detail := 1) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 40 + variant
	for i in lumps:
		var a := TAU * i / lumps + rng.randf()
		var r := 0.0 if i == 0 else rng.randf_range(0.24, 0.4)
		var size := rng.randf_range(0.2, 0.28) * (1.35 if i == 0 else 1.0)
		puff(kit, Vector3(cos(a) * r, size * 0.7, sin(a) * r), size, dark, light, rng, 0.12, detail)
	return kit


## A tuft of broad pointed blades fanning from one root, dark and light by
## turns, 1 high.
static func tuft(col: Color, light: Color, blades: int, variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 60 + variant
	for i in blades:
		var a := TAU * i / blades + rng.randf_range(-0.3, 0.3)
		var out := Vector3(cos(a), 0, sin(a))
		var side := Vector3(-sin(a), 0, cos(a))
		var root := out * rng.randf_range(0.02, 0.2)
		var height := rng.randf_range(0.55, 1.0)
		var lean := rng.randf_range(0.15, 0.65)
		var mid := root + out * lean * 0.3 + Vector3(0, height * 0.6, 0)
		var tip := root + out * lean + Vector3(0, height, 0)
		var c := light if i % 3 == 0 else col
		var low := Color(c.r, c.g, c.b, 0.0)
		var high := Color(c.r, c.g, c.b, 0.5)
		var base := kit.vertex(S, root - side * 0.05, Vector3.UP, low)
		kit.vertex(S, root + side * 0.05, Vector3.UP, low)
		kit.vertex(S, mid + side * 0.11, Vector3.UP, high)
		kit.vertex(S, mid - side * 0.11, Vector3.UP, high)
		kit.vertex(S, tip, Vector3.UP, Color(c.r, c.g, c.b, 0.8))
		kit.index(S, base, base + 1, base + 2)
		kit.index(S, base, base + 2, base + 3)
		kit.index(S, base + 3, base + 2, base + 4)
	return kit


## Flower heads, flat discs, on a tuft; about 1 across and 1 high.
static func flowers(petal: Color, leaf: Color, heads: int, variant: int) -> MeshKit:
	var kit := tuft(leaf, leaf.lightened(0.12), 12, variant)
	var rng := RandomNumberGenerator.new()
	rng.seed = 80 + variant
	for i in heads:
		var at := Vector3(rng.randf_range(-0.5, 0.5), rng.randf_range(0.45, 1.0), rng.randf_range(-0.5, 0.5))
		var r := rng.randf_range(0.07, 0.12)
		var tilt := Basis(Vector3.RIGHT, rng.randf_range(0.2, 0.8)) * Basis(Vector3.UP, rng.randf() * TAU)
		for k in 6:
			var a := at + tilt * Vector3(cos(TAU * k / 6), 0, sin(TAU * k / 6)) * r
			var b := at + tilt * Vector3(cos(TAU * (k + 1) / 6), 0, sin(TAU * (k + 1) / 6)) * r
			face(kit, at, a, b, Vector3.UP, Color(petal.r, petal.g, petal.b, 0.6))
	return kit


## A broad-leaved tree, 1 high.
static func round_tree(dark: Color, light: Color, trunk: Color, variant: int) -> MeshKit:
	var kit := MeshKit.new()
	cone(kit, Vector3.ZERO, 0.05, 0.55, 5, trunk)
	var rng := RandomNumberGenerator.new()
	rng.seed = 90 + variant
	for e: Array in [[Vector3(0, 0.64, 0), 0.27], [Vector3(0.17, 0.52, 0.06), 0.18], [Vector3(-0.16, 0.74, -0.05), 0.18]]:
		puff(kit, e[0], e[1], dark, light, rng, 0.08)
	return kit


## A guard stone: pale, tapered, round-headed, 0.62 high.
static func stone(col: Color) -> MeshKit:
	var kit := MeshKit.new()
	var sides := 8
	var rings := [Vector2(0.16, -0.1), Vector2(0.135, 0.42), Vector2(0.11, 0.54), Vector2(0.06, 0.61), Vector2(0.0, 0.63)]
	for k in rings.size() - 1:
		for i in sides:
			var p: Array[Vector3] = []
			for e: Array in [[k, i], [k, i + 1], [k + 1, i + 1], [k + 1, i]]:
				var r: Vector2 = rings[e[0]]
				var a: float = TAU * e[1] / sides
				p.append(Vector3(cos(a) * r.x, r.y, sin(a) * r.x))
			var out := (p[0] + p[1] + p[2] + p[3]) * 0.25
			panel(kit, p[0], p[1], p[2], p[3], Vector3(out.x, 0.03 * k, out.z), col)
	return kit


## A boulder of a few flat faces, about 1 across.
static func boulder(col: Color, variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 120 + variant
	var v: Array[Vector3] = []
	for p: Vector3 in MeshKit._ICO_V:
		v.append(p * 0.5 * rng.randf_range(0.7, 1.25) * Vector3(1.0, 0.75, 1.0) + Vector3(0, 0.18, 0))
	for f in range(0, MeshKit._ICO_I.size(), 3):
		var a := v[MeshKit._ICO_I[f]]
		var b := v[MeshKit._ICO_I[f + 1]]
		var c := v[MeshKit._ICO_I[f + 2]]
		face(kit, a, b, c, (a + b + c) / 3.0 - Vector3(0, 0.18, 0), col, 2.0)
	return kit


## A gabled house added to `kit` at `at`, `yaw` about the vertical.
static func house(kit: MeshKit, at: Vector3, yaw: float, w: float, d: float, h: float,
		wall: Color, roof: Color, window: Color) -> void:
	var b := Basis(Vector3.UP, yaw)
	var p := func(x: float, y: float, z: float) -> Vector3: return at + b * Vector3(x, y, z)
	var hw := w * 0.5
	var hd := d * 0.5
	var ridge := h + d * 0.5
	for f: float in [-1.0, 1.0]:
		panel(kit, p.call(-hw, -1.0, hd * f), p.call(hw, -1.0, hd * f), p.call(hw, h, hd * f), p.call(-hw, h, hd * f), b * Vector3(0, 0, f), wall)
		panel(kit, p.call(hw * f, -1.0, -hd), p.call(hw * f, -1.0, hd), p.call(hw * f, h, hd), p.call(hw * f, h, -hd), b * Vector3(f, 0, 0), wall)
		face(kit, p.call(hw * f, h, -hd), p.call(hw * f, h, hd), p.call(hw * f, ridge, 0), b * Vector3(f, 0, 0), wall)
		panel(kit, p.call(-hw - 0.4, ridge + 0.15, 0), p.call(hw + 0.4, ridge + 0.15, 0),
			p.call(hw + 0.4, h - 0.25, (hd + 0.5) * f), p.call(-hw - 0.4, h - 0.25, (hd + 0.5) * f), b * Vector3(0, 1, f), roof)
		for i in int(w / 2.6):
			var x := (i + 0.5) * w / int(w / 2.6) - hw
			var z := (hd + 0.04) * f
			panel(kit, p.call(x - 0.35, h * 0.35, z), p.call(x + 0.35, h * 0.35, z),
				p.call(x + 0.35, h * 0.75, z), p.call(x - 0.35, h * 0.75, z), b * Vector3(0, 0, f), window)


## A church: nave, tower and a dark needle of a spire.
static func church(kit: MeshKit, at: Vector3, yaw: float, wall: Color, roof: Color, spire: Color, window: Color) -> void:
	var b := Basis(Vector3.UP, yaw)
	house(kit, at + b * Vector3(6, 0, 0), yaw, 12, 7, 5.5, wall, roof, window)
	house(kit, at, yaw, 4.6, 4.6, 12.0, wall, spire, window)
	cone(kit, at + Vector3(0, 13.0, 0), 2.9, 10.0, 4, spire, 0.0, yaw + PI / 4)


## A soaring bird: two thin curved wings, 1 across.
static func bird(col: Color) -> MeshKit:
	var kit := MeshKit.new()
	for f: float in [-1.0, 1.0]:
		var a := Vector3(0, 0, 0)
		var b := Vector3(0.25 * f, 0.1, 0)
		var c := Vector3(0.5 * f, 0.03, 0)
		panel(kit, a, b, b + Vector3(0, -0.04, 0), a + Vector3(0, -0.05, 0), Vector3.BACK, col)
		face(kit, b, c, b + Vector3(0, -0.04, 0), Vector3.BACK, col)
	return kit
