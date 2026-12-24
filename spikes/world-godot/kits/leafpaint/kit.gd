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
		width: float, col: Color, lit: Vector3) -> void:
	var u := axis.normalized()
	var v := normal.cross(u).normalized() * width * 0.5
	var bend := normal.normalized() * length * 0.08
	var i := kit.vertex(mat, root, lit, col)
	for k: Vector2 in [Vector2(0.14, 0.72), Vector2(0.4, 1.0), Vector2(0.7, 0.88), Vector2(0.92, 0.5),
			Vector2(1.0, 0.0), Vector2(0.92, -0.5), Vector2(0.7, -0.88), Vector2(0.4, -1.0), Vector2(0.14, -0.72)]:
		kit.vertex(mat, root + u * length * k.x + v * k.y + bend * (1.0 - absf(k.x - 0.6) * 1.6), lit, col)
	for k in range(1, 9):
		kit.index(mat, i, i + k, i + k + 1)


## A mass of leaves about `radius` across the middle, flattened a little.
static func clump(count: int, length: float, radius: float, seed_: int) -> MeshKit:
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
		leaf(kit, "leaf", p - axis * size * 0.4, axis, normal, size, size * 0.62, col, (dir + Vector3.UP * 0.3).normalized())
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
static func herb(count: int, length: float, seed_: int) -> MeshKit:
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
		leaf(kit, "fern", root, axis, normal, size, size * 0.66, Color(rng.randf(), 0.25 + root.y * 2.0, 0, 0.4), Vector3.UP)
	return kit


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
				leaf(kit, "fern", prev.lerp(p, 0.5), side * lr + dir * 0.7 + Vector3(0, -0.15, 0), Vector3.UP,
					size, size * 0.42 * (7.0 / pairs), Color(tone, 0.25 + 0.75 * t, 0, t), Vector3.UP)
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
		var j := kit.vertex(mat, at, Vector3.UP, col)
		for k in 10:
			var a := TAU * k / 10
			var r := head * (1.0 if k % 2 == 0 else 0.78)
			kit.vertex(mat, at + Vector3(cos(a) * r, 0.012, sin(a) * r), Vector3.UP, col)
		for k in 10:
			kit.index(mat, j, j + 1 + k, j + 1 + (k + 1) % 10)
	return kit


## A thin dark trunk, sinuous, forking into its crown about 6 m up.
static func trunk(seed_: int) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 500 + seed_
	var kit := MeshKit.new()
	var bend := Vector3(rng.randf_range(-0.5, 0.5), 0, rng.randf_range(-0.5, 0.5))
	var phase := rng.randf() * TAU
	var p := Vector3(0, -0.5, 0)
	var segs := 8
	for k in segs:
		var f := float(k + 1) / segs
		var q := Vector3(0, -0.5 + 6.6 * f, 0) + bend * f * f + Vector3(sin(f * 6.0 + phase), 0, cos(f * 4.0 + phase)) * 0.16
		var r0 := lerpf(0.2, 0.075, float(k) / segs) + (0.09 if k == 0 else 0.0)
		kit.tube("bark", p, q, r0, lerpf(0.2, 0.075, f), 7, Color.WHITE, k * 0.04, (k + 1) * 0.04)
		if k == 4 or k == 6:
			var a := rng.randf() * TAU
			var mid := q + Vector3(cos(a) * 0.7, 0.65, sin(a) * 0.7)
			kit.tube("bark", q, mid, 0.07, 0.045, 5, Color.WHITE)
			kit.tube("bark", mid, mid + Vector3(cos(a) * 0.5, 0.55, sin(a) * 0.5), 0.045, 0.02, 4, Color.WHITE)
		p = q
	return kit


## A far tree or bush: rounded masses, smooth, nothing to flicker.
static func puff(fine: int, seed_: int) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 600 + seed_
	var kit := MeshKit.new()
	kit.blob("puff", Vector3(0, 0, 0), Vector3(1.0, 0.9, 1.0), fine, 0.12, rng, 0.55)
	for i in 4:
		var d := _dir(rng) * Vector3(0.75, 0.55, 0.75)
		kit.blob("puff", d + Vector3(0, 0.15, 0), Vector3.ONE * rng.randf_range(0.45, 0.62), maxi(fine - 1, 0), 0.12, rng, 0.7)
	return kit


static func post() -> MeshKit:
	var kit := MeshKit.new()
	kit.tube("bark", Vector3(0, -0.3, 0), Vector3(0.03, 1.05, 0.02), 0.08, 0.065, 6, Color.WHITE)
	for y in [0.55, 0.9]:
		kit.tube("bark", Vector3(0, y, 0), Vector3(0, y + 0.02, -2.5), 0.035, 0.03, 4, Color.WHITE)
	return kit
