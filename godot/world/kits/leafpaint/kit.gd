extends RefCounted
## The leaf-painting manner, shared by the worlds that paint leaf by leaf:
## leaves are flat ovals gathered in clumps; ferns, grass and flowers are drawn
## blade by blade. No textures, no alpha. The generators name their surfaces
## ("leaf", "fern", "grass", "puff", "bark", the flower name), and the world
## supplies a material for each.


static func _dir(rng: RandomNumberGenerator) -> Vector3:
	var y := rng.randf_range(-1.0, 1.0)
	var a := rng.randf() * TAU
	var r := sqrt(1.0 - y * y)
	return Vector3(cos(a) * r, y, sin(a) * r)


## An almond from `root` along `axis`, lying in the plane facing `normal`.
## COLOR: r = the leaf's own tone, g = height in its mass, a = sway.
static func leaf(kit: MeshKit, mat: String, root: Vector3, axis: Vector3, normal: Vector3, length: float,
		width: float, col: Color, lit: Vector3, outline := ALMOND) -> void:
	var u := axis.normalized()
	var v := normal.cross(u).normalized() * width * 0.5
	var bend := normal.normalized() * length * 0.08
	var i := kit.vertex(mat, root, lit, col)
	for k: Vector2 in outline:
		kit.vertex(mat, root + u * length * k.x + v * k.y + bend * (1.0 - absf(k.x - 0.6) * 1.6), lit, col)
	for k in range(1, outline.size()):
		kit.index(mat, i, i + k, i + k + 1)


## Outlines of a flat leaf after its stalk, [along, across]: in full, for a
## mass in the middle distance, and for one so far that a leaf is a few pixels.
const ALMOND: Array[Vector2] = [Vector2(0.18, 0.8), Vector2(0.55, 1.02), Vector2(0.88, 0.62), Vector2(1.0, 0.0),
	Vector2(0.88, -0.62), Vector2(0.55, -1.02), Vector2(0.18, -0.8)]
const HEXAGON: Array[Vector2] = [Vector2(0.24, 0.94), Vector2(0.74, 0.9), Vector2(1.0, 0.0), Vector2(0.74, -0.9),
	Vector2(0.24, -0.94)]
const DIAMOND: Array[Vector2] = [Vector2(0.5, 1.18), Vector2(1.04, 0.0), Vector2(0.5, -1.18)]


## A leaf with a fold along its midrib: two halves in two tones and a pointed
## tip, for leaves close enough to be seen one by one.
static func folded(kit: MeshKit, mat: String, root: Vector3, axis: Vector3, normal: Vector3, length: float,
		width: float, col: Color, lit: Vector3) -> void:
	var u := axis.normalized()
	var n := normal.normalized()
	var v := n.cross(u).normalized() * width * 0.56
	var rib := root + u * length * 0.46 - n * length * 0.11
	for half: float in [-1.0, 1.0]:
		var c := Color(clampf(col.r + half * 0.045, 0.0, 1.0), col.g, col.b, col.a)
		var i := kit.vertex(mat, rib, lit, c)
		for k: Vector2 in [Vector2(0.0, 0.0), Vector2(0.09, 0.68), Vector2(0.32, 1.04), Vector2(0.62, 0.98), Vector2(0.86, 0.62), Vector2(1.02, 0.0)]:
			kit.vertex(mat, root + u * length * k.x + v * k.y * half, lit, c)
		for k in range(1, 6):
			kit.index(mat, i, i + k, i + k + 1)


## A mass of leaves about `radius` across the middle, flattened a little.
## `core` puts a solid lumpy body inside (marked by COLOR.b), so that what shows
## between the leaves is their own dark, not whatever lies behind.
static func clump(count: int, length: float, radius: float, seed_: int, near := false, core := 0.0) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 100 + seed_
	var kit := MeshKit.new()
	for i in count:
		var dir := _dir(rng)
		var r := pow(rng.randf(), 0.35) * radius
		var p := dir * r * Vector3(1.0, 0.75, 1.0)
		# Leaves droop outwards and turn their faces up and out.
		var normal := (dir * 0.6 + Vector3.UP * 0.55 + _dir(rng) * 0.6).normalized()
		var axis := (dir + Vector3(0, -0.5, 0) + _dir(rng) * 0.8)
		axis = (axis - normal * axis.dot(normal)).normalized()
		var size := length * rng.randf_range(0.75, 1.25)
		var col := Color(rng.randf(), clampf(p.y / (radius * 1.5) + 0.5, 0.0, 1.0), 0.0, r / radius)
		if near:
			folded(kit, "leaf", p - axis * size * 0.4, axis, normal, size, size * 0.6, col, (dir + Vector3.UP * 0.3).normalized())
		else:
			leaf(kit, "leaf", p - axis * size * 0.4, axis, normal, size, size * 0.62, col, (dir + Vector3.UP * 0.3).normalized(),
				HEXAGON if count > 12 else DIAMOND)
	if core > 0.0:
		# Shade 1 everywhere: COLOR.b = 1 tells the shader it is the body.
		kit.blob("leaf", Vector3.ZERO, Vector3(core, core * 0.75, core), 1 if near else 0, 0.22, rng, 1.0)
	return kit


static func _blade(kit: MeshKit, mat: String, root: Vector3, lean: Vector3, h: float, w: float, tone: float) -> void:
	var side := lean.cross(Vector3.UP)
	side = (side if side.length() > 0.01 else Vector3.RIGHT).normalized() * w * 0.5
	var mid := root + Vector3(0, h * 0.65, 0) + lean * 0.35
	var tip := root + Vector3(0, h * 0.95, 0) + lean
	var n := (Vector3.UP * 1.4 + lean.normalized()).normalized()
	var i := kit.vertex(mat, root - side, n, Color(tone, 0.05, 0, 0.0))
	kit.vertex(mat, root + side, n, Color(tone, 0.05, 0, 0.0))
	kit.vertex(mat, mid + side * 0.7, n, Color(tone, 0.6, 0, 0.4))
	kit.vertex(mat, mid - side * 0.7, n, Color(tone, 0.6, 0, 0.4))
	kit.vertex(mat, tip, n, Color(tone, 1.0, 0, 1.0))
	for t in [[0, 2, 1], [0, 3, 2], [3, 4, 2]]:
		kit.index(mat, i + t[0], i + t[1], i + t[2])


static func grass(blades: int, height: float, width: float, spread: float, seed_: int) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 200 + seed_
	var kit := MeshKit.new()
	for i in blades:
		var root := Vector3(rng.randf_range(-spread, spread), -0.04, rng.randf_range(-spread, spread))
		var lean := Vector3(rng.randf_range(-1, 1), 0, rng.randf_range(-1, 1)) * height * 0.38
		_blade(kit, "grass", root, lean, height * rng.randf_range(0.6, 1.15), width, rng.randf())
	return kit


## A low rosette of broad leaves: the carpet on banks and under trees.
static func herb(count: int, length: float, seed_: int, near := false) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 700 + seed_
	var kit := MeshKit.new()
	for i in count:
		var a := rng.randf() * TAU
		var dir := Vector3(cos(a), 0, sin(a))
		var root := dir * rng.randf_range(0.0, 0.45) + Vector3(0, rng.randf_range(0.02, 0.48), 0)
		var normal := (Vector3.UP * 0.7 + dir * 0.6 + _dir(rng) * 0.75).normalized()
		var axis := dir + Vector3(0, -0.15, 0)
		axis = (axis - normal * axis.dot(normal)).normalized()
		var size := length * rng.randf_range(0.7, 1.25)
		var col := Color(rng.randf(), 0.25 + root.y * 2.0, 0, 0.4)
		if near:
			folded(kit, "fern", root, axis, normal, size, size * 0.56, col, Vector3.UP)
		else:
			leaf(kit, "fern", root, axis, normal, size, size * 0.66, col, Vector3.UP)
	return kit


## A small leaf of four points, for the parts of a frond.
static func leaflet(kit: MeshKit, mat: String, root: Vector3, axis: Vector3, width: float, col: Color) -> void:
	var u := axis.normalized()
	var v := Vector3.UP.cross(u).normalized() * width * 0.5
	var length := axis.length()
	var i := kit.vertex(mat, root, Vector3.UP, col)
	kit.vertex(mat, root + u * length * 0.45 + v, Vector3.UP, col)
	kit.vertex(mat, root + u * length + Vector3(0, -length * 0.12, 0), Vector3.UP, col)
	kit.vertex(mat, root + u * length * 0.45 - v, Vector3.UP, col)
	kit.index(mat, i, i + 1, i + 2)
	kit.index(mat, i, i + 2, i + 3)


## Arching fronds of paired leaflets.
static func fern(fronds: int, pairs: int, seed_: int) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 300 + seed_
	var kit := MeshKit.new()
	for i in fronds:
		var a := TAU * i / fronds + rng.randf() * 0.6
		var dir := Vector3(cos(a), 0, sin(a))
		var side := dir.cross(Vector3.UP)
		var reach := rng.randf_range(0.6, 0.95)
		var rise := rng.randf_range(0.5, 0.85)
		var tone := rng.randf()
		var prev := Vector3.ZERO
		for k in range(1, pairs + 1):
			var t := float(k) / pairs
			var p := dir * reach * t + Vector3(0, sin(t * 2.3) * rise * reach, 0)
			var size := 0.26 * (1.0 - t * 0.7) * pow(7.0 / pairs, 0.4)
			for lr: float in [-1.0, 1.0]:
				leaflet(kit, "fern", prev.lerp(p, 0.5), (side * lr + dir * 0.7 + Vector3(0, -0.15, 0)).normalized() * size,
					size * 0.46 * (7.0 / pairs), Color(tone, 0.25 + 0.75 * t, 0, t))
			prev = p
	return kit


## A few stems with flat five-petal heads.
static func flowers(mat: String, count: int, height: float, head: float, seed_: int) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 400 + seed_ + hash(mat)
	var kit := MeshKit.new()
	for i in count:
		var root := Vector3(rng.randf_range(-0.4, 0.4), 0, rng.randf_range(-0.4, 0.4))
		var lean := Vector3(rng.randf_range(-0.1, 0.1), 0, rng.randf_range(-0.1, 0.1))
		var h := height * rng.randf_range(0.7, 1.2)
		_blade(kit, "grass", root, lean, h, 0.02, 0.7)
		var at := root + Vector3(0, h * 0.95, 0) + lean
		var col := Color(rng.randf(), 1.0, 0, 1.0)
		# A cup of five petals: the throat low and in shade, the tips raised
		# and turned outwards, so that the head is two-toned and not a disc.
		var j := kit.vertex(mat, at + Vector3(0, -head * 0.35, 0), Vector3(0, -0.4, 1.0).normalized(), col)
		var turn := rng.randf() * TAU
		for k in 10:
			var a := turn + TAU * k / 10
			var tip := k % 2 == 0
			var r := head * (1.15 if tip else 0.5)
			var out := Vector3(cos(a), 0, sin(a))
			kit.vertex(mat, at + out * r + Vector3(0, head * (0.4 if tip else 0.0), 0), (Vector3.UP + out * 0.5).normalized(), col)
		for k in 10:
			kit.index(mat, j, j + 1 + k, j + 1 + (k + 1) % 10)
	return kit


## A thin dark trunk, sinuous, forking into its crown about 6 m up.
## One tube swept through `points` with shared rings: no seams, no kinks.
static func _sweep(kit: MeshKit, mat: String, points: Array, radii: Array, sides: int) -> void:
	var along := 0.0
	var first := -1
	var u := Vector3.RIGHT
	for k in points.size():
		var p: Vector3 = points[k]
		var axis: Vector3 = (points[mini(k + 1, points.size() - 1)] - points[maxi(k - 1, 0)]).normalized()
		u = (u - axis * u.dot(axis)).normalized()
		var w := axis.cross(u)
		if k > 0:
			along += p.distance_to(points[k - 1])
		for j in sides + 1:
			var t := TAU * j / sides
			var n := u * cos(t) + w * sin(t)
			var i := kit.vertex(mat, p + n * float(radii[k]), n, Color.WHITE, Vector2(float(j) / sides, along / 6.0))
			if first < 0:
				first = i
	for k in points.size() - 1:
		for j in sides:
			var i := first + k * (sides + 1) + j
			kit.index(mat, i, i + sides + 1, i + 1)
			kit.index(mat, i + 1, i + sides + 1, i + sides + 2)


## A limb that leaves `from` and curves up to `to`.
static func _bough(kit: MeshKit, from: Vector3, to: Vector3, r: float) -> void:
	var out := Vector3(to.x, from.y + (to.y - from.y) * 0.35, to.z)
	var points := []
	for k in 5:
		var t := k / 4.0
		points.append(from.lerp(out, t).lerp(out.lerp(to, t), t))
	_sweep(kit, "bark", points, [r, r * 0.8, r * 0.62, r * 0.45, r * 0.2], 6)


## habit 0: an upright lane bole with a root flare, forking low; 1: a coppice
## stool of several stems; 2: a field tree, short and thick with a broad head.
static func trunk(seed_: int, habit := 0) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 500 + seed_ + habit * 17
	var kit := MeshKit.new()
	if habit == 1:
		for k in 4:
			var a := k * TAU / 4.0 + rng.randf()
			var out := Vector3(cos(a), 0, sin(a))
			_sweep(kit, "bark", [out * 0.1 + Vector3(0, -0.4, 0), out * 0.3 + Vector3(0, 1.2, 0),
				out * 0.6 + Vector3(0, 3.0, 0), out * 1.1 + Vector3(0, rng.randf_range(4.6, 5.6), 0)],
				[0.13, 0.095, 0.065, 0.02], 6)
		return kit
	var top := 2.6 if habit == 2 else 6.2
	var r := 0.36 if habit == 2 else 0.27
	var bend := Vector3(rng.randf_range(-0.2, 0.2), 0, rng.randf_range(-0.2, 0.2))
	var points := []
	var radii := []
	for f: float in [-0.1, 0.0, 0.08, 0.25, 0.45, 0.65, 0.82, 1.0]:
		points.append(Vector3(0, top * f, 0) + bend * f * f * top * 0.3)
		radii.append(r * (1.7 if f < 0.0 else (1.4 if f == 0.0 else lerpf(1.05, 0.62 if habit == 2 else 0.3, f))))
	_sweep(kit, "bark", points, radii, 8)
	var limbs := 5 if habit == 2 else 3
	for k in limbs:
		var a := k * TAU / limbs + rng.randf_range(-0.4, 0.4)
		var from: Vector3 = points[7] if habit == 2 else points[4 + k]
		var reach := rng.randf_range(1.8, 2.5) if habit == 2 else rng.randf_range(0.9, 1.4)
		var to := from + Vector3(cos(a) * reach, rng.randf_range(1.5, 2.5) if habit == 2 else rng.randf_range(1.2, 1.8), sin(a) * reach)
		_bough(kit, from, to, r * (0.55 if habit == 2 else 0.35))
	return kit


## A far tree or bush: rounded masses, smooth, nothing to flicker.
static func puff(fine: int, seed_: int, bumps := 4) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 600 + seed_
	var kit := MeshKit.new()
	kit.blob("puff", Vector3(0, 0, 0), Vector3(1.0, 0.9, 1.0), maxi(fine, 0), 0.12, rng, 0.55)
	for i in bumps:
		var d := _dir(rng) * Vector3(0.75, 0.55, 0.75)
		kit.blob("puff", d + Vector3(0, 0.15, 0), Vector3.ONE * rng.randf_range(0.45, 0.62), maxi(fine - 1, 0), 0.12, rng, 0.7)
	return kit


static func post() -> MeshKit:
	var kit := MeshKit.new()
	kit.tube("bark", Vector3(0, -0.3, 0), Vector3(0.03, 1.05, 0.02), 0.08, 0.065, 6, Color.WHITE)
	for y in [0.55, 0.9]:
		kit.tube("bark", Vector3(0, y, 0), Vector3(0, y + 0.02, -2.5), 0.035, 0.03, 4, Color.WHITE)
	return kit


## Outlines of a lobe, as (along, across): a soft tuft of needles with a ragged
## rounded edge for the near level, a plain rounded one further off.
const TUFT := [Vector2(0.22, 0.75), Vector2(0.5, 0.98), Vector2(0.82, 0.74), Vector2(1.03, 0.2), Vector2(0.9, -0.45),
	Vector2(0.55, -0.92), Vector2(0.2, -0.72)]
const PAD := [Vector2(0.55, 1.0), Vector2(1.04, 0.0), Vector2(0.5, -0.95)]


## A rounded needle lobe hanging from `root`. The offset of each vertex from
## the lobe's centre goes in UV (x, z) and COLOR.b (y), so that the needle
## shader can fade a tree out lobe by lobe instead of swapping it.
static func lobe(kit: MeshKit, mat: String, root: Vector3, axis: Vector3, normal: Vector3, length: float,
		width: float, tone: float, height: float, sway: float, lit: Vector3, outline: Array = TUFT) -> void:
	var u := axis.normalized()
	var v := normal.cross(u).normalized() * width * 0.5
	var centre := root + u * length * 0.55
	var points: Array[Vector3] = [root]
	for k: Vector2 in outline:
		points.append(root + u * length * k.x + v * k.y)
	var i := -1
	for q in points:
		var off := q - centre
		var j := kit.vertex(mat, q, lit, Color(tone, height, clampf(off.y * 0.25 + 0.5, 0.0, 1.0), sway), Vector2(off.x, off.z))
		if i < 0:
			i = j
	for k in range(1, points.size() - 1):
		kit.index(mat, i, i + k, i + k + 1)


## The shape every level of one tree shares: its sprays, as
## [height on the trunk, outward direction, length, tone, 0..1 up the crown].
static func _sprays(family: int) -> Array:
	var rng := RandomNumberGenerator.new()
	rng.seed = 1100 + family * 7
	var pine := family == 3
	var height: float = [15.0, 17.5, 13.0, 11.0][family]
	var tiers: int = 14 if pine else 15
	var out := []
	for t in tiers:
		var f := float(t) / (tiers - 1)
		var y := height * lerpf(0.16 if pine else 0.3, 0.97, f)
		# A larch tapers to a point, raggedly; a pine is a dense rounded column.
		var reach := 2.2 * sqrt(maxf(1.0 - pow(f * 1.3 - 0.35, 2.0), 0.06)) if pine else lerpf(3.3, 0.45, pow(f, 0.9))
		var n := 6 if pine else (5 if f < 0.75 else 4)
		for k in n:
			var a := TAU * (k + rng.randf_range(-0.3, 0.3)) / n + t * 2.4
			var long := reach * rng.randf_range(0.65, 1.2)
			out.append([y + rng.randf_range(-0.35, 0.35), Vector3(cos(a), 0, sin(a)), long, rng.randf(), f])
	return out


static func tree_height(family: int) -> float:
	return [15.0, 17.5, 13.0, 11.0][family]


## A tree's crown at one level of detail: 0 near, 1 middle. `family` 0..2 are
## larches, 3 an arolla pine. Both levels hang their lobes on the same sprays.
static func crown(detail: int, family: int) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 1300 + family * 11 + detail
	var kit := MeshKit.new()
	var mat: String = ("pine" if family == 3 else "needle") + str(detail)
	var droop := 0.12 if family == 3 else 0.3
	var height := tree_height(family)
	for e: Array in _sprays(family):
		var y: float = e[0]
		var out: Vector3 = e[1]
		var long: float = e[2]
		var tone: float = e[3]
		var f: float = e[4]
		var side := out.cross(Vector3.UP)
		var tip := out * long + Vector3(0, y - long * droop, 0)
		var root := Vector3(0, y + 0.1, 0)
		var up := (Vector3.UP + out * 0.5).normalized()
		# [along the spray, across, below, length, lightness]
		var lobes: Array
		if detail == 0:
			lobes = [[0.12, 0.3, 0.0, 1.05, 0.45], [0.12, -0.3, 0.0, 1.05, 0.55], [0.34, 0.0, -0.35, 1.15, 0.0],
				[0.4, 0.45, 0.0, 0.95, 0.65], [0.4, -0.45, 0.0, 0.95, 0.7], [0.6, 0.15, -0.25, 1.0, 0.2],
				[0.62, -0.15, 0.15, 1.0, 0.85], [0.8, 0.0, 0.05, 0.9, 1.0]]
		else:
			lobes = [[0.08, 0.15, -0.05, 1.9, 0.25], [0.48, -0.1, 0.08, 1.75, 0.85]]
		for l: Array in lobes:
			var size := clampf(long * (0.27 if detail == 0 else 0.33), 0.26, 0.85 if detail > 0 else 0.62) * float(l[3])
			var at := root.lerp(tip, l[0]) + side * float(l[1]) * size * 1.1 + Vector3(0, l[2] * size, 0)
			at += Vector3(rng.randf_range(-0.08, 0.08), rng.randf_range(-0.1, 0.1), rng.randf_range(-0.08, 0.08))
			var axis: Vector3 = out + side * float(l[1]) * 1.4 + Vector3(0, -droop - rng.randf_range(0.1, 0.55), 0)
			var normal := (up + _dir(rng) * 0.3).normalized()
			var light: float = l[4]
			lobe(kit, mat, at, axis, normal, size, size * (0.6 if detail == 0 else 0.66), clampf(light * 0.65 + tone * 0.25 + rng.randf() * 0.2, 0.0, 1.0),
				clampf(0.2 + f * 0.55 + light * 0.3, 0.0, 1.0), 0.2 + float(l[0]) * 0.5, (out * 0.55 + Vector3.UP).normalized(),
				TUFT if detail == 0 else PAD)
	# The leading shoot.
	for i in (7 if detail == 0 else 3):
		var a := i * 2.4
		lobe(kit, mat, Vector3(0, height * 0.93 + i * (0.16 if detail == 0 else 0.3), 0), Vector3(cos(a), 0.9, sin(a)),
			Vector3(-sin(a), 0.2, cos(a)), 0.55, 0.34, 0.8, 1.0, 0.8, Vector3.UP)
	return kit


## The bare bole, with a few broken stubs below the crown.
static func bole(family: int) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 1400 + family
	var kit := MeshKit.new()
	var height := tree_height(family)
	var base := 0.24 + 0.025 * family
	kit.tube("bark", Vector3(0, -0.6, 0), Vector3(0, 0.6, 0), base * 1.6, base * 1.02, 8, Color.WHITE, 0.0, 0.0)
	kit.tube("bark", Vector3(0, 0.6, 0), Vector3(0, height * 0.55, 0), base * 1.02, base * 0.6, 8, Color.WHITE)
	kit.tube("bark", Vector3(0, height * 0.55, 0), Vector3(0, height * 0.95, 0), base * 0.6, 0.03, 6, Color.WHITE)
	for i in 5:
		var a := rng.randf() * TAU
		var y := height * rng.randf_range(0.1, 0.34)
		var out := Vector3(cos(a), 0, sin(a))
		kit.tube("bark", Vector3(0, y, 0), out * rng.randf_range(0.45, 0.8) + Vector3(0, y - 0.12, 0), 0.055, 0.02, 4, Color.WHITE)
	return kit


## The far level and the forest afar: two crossed cards cut to the same tiers.
static func card(family: int, mat: String) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 1500 + family
	var kit := MeshKit.new()
	var pine := family == 3
	var height := tree_height(family)
	var tiers := 4
	for plane in 2:
		var x := Vector3.RIGHT if plane == 0 else Vector3.BACK
		for t in tiers:
			var f := float(t) / (tiers - 1)
			var y := height * lerpf(0.2 if pine else 0.34, 0.86, f)
			var w := (2.3 * sqrt(maxf(1.0 - pow(f * 1.3 - 0.35, 2.0), 0.06)) if pine else lerpf(3.2, 0.9, pow(f, 0.9)))
			var h := height * 0.23
			var shape := [Vector2(0, h), Vector2(w * rng.randf_range(0.85, 1.15), -h * 0.2), Vector2(w * 0.3, -h * 0.02),
				Vector2(-w * 0.35, -h * 0.28), Vector2(-w * rng.randf_range(0.85, 1.15), -h * 0.12)]
			var i := -1
			for k: Vector2 in shape:
				var tone := 0.75 if k.y > h * 0.3 else (0.35 if k.y > -h * 0.1 else 0.55)
				var j := kit.vertex(mat, x * k.x + Vector3(0, y + k.y, 0), Vector3.UP, Color(tone, 0.25 + f * 0.6, 0.5, 0.0))
				if i < 0:
					i = j
			for k in range(1, 4):
				kit.index(mat, i, i + k, i + k + 1)
		var a := kit.vertex(mat, Vector3(0, height, 0), Vector3.UP, Color(0.8, 0.9, 0.5, 0.0))
		kit.vertex(mat, x * 0.7 + Vector3(0, height * 0.86, 0), Vector3.UP, Color(0.55, 0.7, 0.5, 0.0))
		kit.vertex(mat, x * -0.7 + Vector3(0, height * 0.86, 0), Vector3.UP, Color(0.55, 0.7, 0.5, 0.0))
		kit.index(mat, a, a + 1, a + 2)
	kit.tube("bark", Vector3(0, -1.0, 0), Vector3(0, height * 0.45, 0), 0.25, 0.14, 3, Color.WHITE)
	return kit


## A low dome of small leaves (alpenrose, bilberry), dark, with or without its
## flowers. Surfaces "shrub" and `bloom`.
static func shrub(seed_: int, bloom := "") -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 1600 + seed_
	var kit := MeshKit.new()
	for i in 44:
		var a := rng.randf() * TAU
		var up := sqrt(rng.randf())
		var r := sqrt(1.0 - up * up)
		var dir := Vector3(cos(a) * r, up, sin(a) * r)
		var p := dir * Vector3(1.0, 0.62, 1.0) * rng.randf_range(0.75, 1.0)
		var normal := (dir + Vector3.UP * 0.5 + _dir(rng) * 0.5).normalized()
		var axis := dir.cross(_dir(rng))
		axis = (axis - normal * axis.dot(normal)).normalized()
		leaf(kit, "shrub", p, axis, normal, rng.randf_range(0.3, 0.46), 0.25,
			Color(rng.randf(), up, 0, r * 0.3), (dir + Vector3.UP * 0.4).normalized())
		if bloom != "" and up > 0.55 and i % 2 == 0:
			_head(kit, bloom, p * 1.1, 0.11, Color(rng.randf(), 1.0, 0, 0.3), 6)
	return kit


static func _head(kit: MeshKit, mat: String, at: Vector3, r: float, col: Color, points := 8) -> void:
	var j := kit.vertex(mat, at, Vector3.UP, col)
	for k in points:
		var a := TAU * k / points
		kit.vertex(mat, at + Vector3(cos(a) * r, 0.0, sin(a) * r), Vector3.UP, col)
	for k in points:
		kit.index(mat, j, j + 1 + k, j + 1 + (k + 1) % points)


## Great yellow gentian: tall stems with whorls of flowers. Also cotton grass
## (`whorls` 1: a single white head on a thin stem).
static func spike(mat: String, count: int, height: float, head: float, whorls: int, seed_: int) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 1700 + seed_ + hash(mat)
	var kit := MeshKit.new()
	for i in count:
		var root := Vector3(rng.randf_range(-0.35, 0.35), 0, rng.randf_range(-0.35, 0.35))
		var lean := Vector3(rng.randf_range(-0.08, 0.08), 0, rng.randf_range(-0.08, 0.08))
		var h := height * rng.randf_range(0.65, 1.15)
		_blade(kit, "grass", root, lean, h * 1.02, 0.03, 0.6)
		for w in whorls:
			var f := 1.0 - w * 0.17
			var at := root + Vector3(0, h * 0.95 * f, 0) + lean * f * f
			if whorls > 1:
				for k in 2:
					var a := rng.randf() * TAU
					leaf(kit, "grass", at, Vector3(cos(a), 0.3, sin(a)), Vector3.UP, 0.2, 0.09, Color(0.5, f, 0, f), Vector3.UP)
			for k in 3:
				var off := Vector3(rng.randf_range(-1, 1), rng.randf_range(-0.3, 0.6), rng.randf_range(-1, 1)) * head
				var c := Color(rng.randf(), 1.0, 0, f)
				kit.blob(mat, at + off, Vector3(head, head * 0.75, head), 0, 0.1, rng, 0.8, f)
	return kit


## A rock with a cap of moss. Surfaces "stone" and "moss".
static func boulder(seed_: int) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 800 + seed_
	var kit := MeshKit.new()
	kit.blob("stone", Vector3.ZERO, Vector3(1.0, 0.66, 0.85), 1, 0.36, rng, 0.0)
	kit.blob("moss", Vector3(0.05, 0.38, 0), Vector3(0.74, 0.32, 0.62), 1, 0.2, rng, 0.3)
	return kit


## A boulder big enough to have a shape of its own: a main block, a shoulder,
## caps of moss. Surfaces "stone" and "moss".
static func rock(seed_: int) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 850 + seed_
	var kit := MeshKit.new()
	kit.blob("stone", Vector3(0, 0.1, 0), Vector3(0.9, 0.78, 0.8), 2, 0.13, rng, 0.0)
	kit.blob("stone", Vector3(0.62, -0.12, 0.28), Vector3(0.6, 0.46, 0.55), 2, 0.13, rng, 0.0)
	kit.blob("moss", Vector3(-0.08, 0.66, 0.02), Vector3(0.66, 0.26, 0.6), 1, 0.12, rng, 0.3)
	kit.blob("moss", Vector3(0.68, 0.22, 0.3), Vector3(0.4, 0.15, 0.38), 1, 0.15, rng, 0.3)
	return kit
