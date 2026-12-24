extends RefCounted
## The Holloway's set pieces: stones and roots in the banks, a fallen trunk, a
## field gate, a wayside chapel, hay bales. Surface names are materials.


static func stone(seed_: int) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 800 + seed_
	var kit := MeshKit.new()
	kit.blob("stone", Vector3.ZERO, Vector3(1.0, 0.66, 0.85), 1, 0.32, rng, 0.0)
	kit.blob("moss", Vector3(0.05, 0.36, 0), Vector3(0.78, 0.36, 0.66), 1, 0.2, rng, 0.3)
	return kit


static func _limb(kit: MeshKit, mat: String, points: Array, r0: float, r1: float, sides := 6) -> void:
	for i in points.size() - 1:
		var f := float(i) / (points.size() - 1)
		var g := float(i + 1) / (points.size() - 1)
		kit.tube(mat, points[i], points[i + 1], lerpf(r0, r1, f), lerpf(r0, r1, g), sides, Color.WHITE, f, g)


## A great trunk that has come down across the lane and rests on both banks.
## Local x runs across the lane; `span` metres between its ends.
static func fallen(seed_: int) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 950 + seed_
	var kit := MeshKit.new()
	var points := [Vector3(-7.0, 2.2, 0.8), Vector3(-4.0, 3.55, 0.35), Vector3(-1.2, 4.05, 0.0),
		Vector3(1.8, 4.2, -0.3), Vector3(4.2, 4.55, -0.55), Vector3(7.0, 5.0, -0.9)]
	_limb(kit, "root", points, 0.42, 0.3, 10)
	for i in [1, 2, 3, 4]:
		var p: Vector3 = points[i]
		var tip := p + Vector3(rng.randf_range(-0.6, 0.6), rng.randf_range(0.4, 1.1), rng.randf_range(-0.8, 0.8))
		_limb(kit, "root", [p, tip], 0.13, 0.03, 5)
		kit.blob("moss", p + Vector3(0.3, 0.3, 0), Vector3(0.9, 0.2, 0.42), 1, 0.3, rng, 0.3)
	return kit


## A five-barred timber gate with its posts, 3 m wide along local z.
static func gate() -> MeshKit:
	var kit := MeshKit.new()
	for z in [-1.6, 1.6]:
		kit.tube("wood", Vector3(0, -0.3, z), Vector3(0, 1.45, z), 0.11, 0.095, 8, Color.WHITE)
	for y in [0.3, 0.55, 0.8, 1.0, 1.2]:
		kit.box("wood", Vector3(0, y, 0), Vector3(0.025, 0.045, 1.5), Color.WHITE)
	for z in [-1.45, 0.0, 1.45]:
		kit.box("wood", Vector3(0.03, 0.75, z), Vector3(0.025, 0.5, 0.045), Color.WHITE)
	kit.tube("wood", Vector3(-0.03, 0.3, -1.45), Vector3(-0.03, 1.2, 1.45), 0.035, 0.035, 5, Color.WHITE)
	return kit


## A wayside chapel: whitewash, a steep red roof, a niche facing local -x.
static func chapel() -> MeshKit:
	var kit := MeshKit.new()
	# MeshKit.box takes full sizes.
	kit.box("stone", Vector3(0, 0.15, 0), Vector3(1.34, 0.6, 1.54), Color.WHITE)
	kit.box("whitewash", Vector3(0, 1.2, 0), Vector3(1.2, 1.7, 1.4), Color.WHITE)
	# The gables, in steps under the two slopes of the roof.
	for k in 6:
		kit.box("whitewash", Vector3(0, 2.11 + k * 0.13, 0), Vector3(1.1 - k * 0.19, 0.14, 1.38), Color.WHITE)
	for side: float in [-1.0, 1.0]:
		kit.box("tile", Vector3(side * 0.4, 2.48, 0), Vector3(1.08, 0.1, 1.7), Color.WHITE, Basis(Vector3.FORWARD, side * 0.82))
	# Bell-cote.
	kit.box("whitewash", Vector3(0, 3.05, 0.42), Vector3(0.3, 0.55, 0.3), Color.WHITE)
	kit.box("niche", Vector3(0, 3.08, 0.42), Vector3(0.32, 0.24, 0.16), Color.WHITE)
	kit.box("tile", Vector3(0, 3.37, 0.42), Vector3(0.46, 0.12, 0.46), Color.WHITE)
	kit.box("wood", Vector3(0, 3.62, 0.42), Vector3(0.04, 0.4, 0.04), Color.WHITE)
	kit.box("wood", Vector3(0, 3.7, 0.42), Vector3(0.04, 0.04, 0.22), Color.WHITE)
	# Door and niche with its candle.
	kit.box("door", Vector3(-0.61, 0.85, -0.3), Vector3(0.04, 1.0, 0.44), Color.WHITE)
	kit.blob("door", Vector3(-0.6, 1.35, -0.3), Vector3(0.03, 0.22, 0.22), 1, 0.0, RandomNumberGenerator.new(), 1.0)
	kit.box("niche", Vector3(-0.61, 1.35, 0.32), Vector3(0.04, 0.6, 0.38), Color.WHITE)
	kit.box("candle", Vector3(-0.64, 1.15, 0.32), Vector3(0.04, 0.18, 0.09), Color.WHITE)
	kit.box("stone", Vector3(-0.66, 1.02, 0.32), Vector3(0.18, 0.08, 0.52), Color.WHITE)
	# The gable ends, which the rider sees first: an arched niche on each.
	for z: float in [-0.71, 0.71]:
		kit.box("door", Vector3(0, 0.95, z), Vector3(0.46, 0.9, 0.04), Color.WHITE)
		kit.blob("door", Vector3(0, 1.4, z), Vector3(0.23, 0.23, 0.03), 1, 0.0, RandomNumberGenerator.new(), 1.0)
		kit.box("candle", Vector3(0, 0.95, z * 1.04), Vector3(0.09, 0.18, 0.02), Color.WHITE)
		kit.box("stone", Vector3(0, 0.5, z * 1.06), Vector3(0.6, 0.08, 0.14), Color.WHITE)
	return kit


## A brick chapel, low and wide under slate, with a round window over a porch.
static func chapel_brick() -> MeshKit:
	var kit := MeshKit.new()
	kit.box("stone", Vector3(0, 0.12, 0), Vector3(1.84, 0.5, 2.0), Color.WHITE)
	kit.box("wall_brick", Vector3(0, 0.95, 0), Vector3(1.7, 1.3, 1.86), Color.WHITE)
	for k in 5:
		kit.box("wall_brick", Vector3(0, 1.66 + k * 0.12, 0), Vector3(1.5 - k * 0.3, 0.13, 1.84), Color.WHITE)
	for side: float in [-1.0, 1.0]:
		kit.box("roof_slate", Vector3(side * 0.55, 1.98, 0), Vector3(1.36, 0.1, 2.2), Color.WHITE, Basis(Vector3.FORWARD, side * 0.62))
		kit.box("wood", Vector3(-1.12, 0.75, side * 0.5), Vector3(0.09, 1.3, 0.09), Color.WHITE)
	# The porch over the door.
	kit.box("roof_slate", Vector3(-1.08, 1.45, 0), Vector3(0.6, 0.08, 1.3), Color.WHITE, Basis(Vector3.BACK, 0.3))
	kit.box("door", Vector3(-0.86, 0.75, 0), Vector3(0.04, 1.0, 0.6), Color.WHITE)
	for z: float in [-0.94, 0.94]:
		kit.blob("whitewash", Vector3(0, 1.35, z), Vector3(0.3, 0.3, 0.03), 1, 0.0, RandomNumberGenerator.new(), 1.0)
		kit.blob("door", Vector3(0, 1.35, z * 1.03), Vector3(0.2, 0.2, 0.03), 1, 0.0, RandomNumberGenerator.new(), 1.0)
	kit.box("wood", Vector3(0, 2.62, 0.7), Vector3(0.05, 0.5, 0.05), Color.WHITE)
	kit.box("wood", Vector3(0, 2.72, 0.7), Vector3(0.05, 0.05, 0.28), Color.WHITE)
	return kit


## A pillar shrine: a tall stone post carrying a little roofed niche.
static func chapel_shrine() -> MeshKit:
	var kit := MeshKit.new()
	kit.box("stone", Vector3(0, 0.15, 0), Vector3(0.9, 0.3, 0.9), Color.WHITE)
	kit.box("stone", Vector3(0, 1.0, 0), Vector3(0.42, 1.5, 0.42), Color.WHITE)
	kit.box("whitewash", Vector3(0, 2.15, 0), Vector3(0.7, 0.85, 0.7), Color.WHITE)
	kit.box("niche", Vector3(-0.36, 2.15, 0), Vector3(0.03, 0.55, 0.42), Color.WHITE)
	kit.box("candle", Vector3(-0.39, 2.0, 0), Vector3(0.03, 0.2, 0.1), Color.WHITE)
	for side: float in [-1.0, 1.0]:
		kit.box("tile", Vector3(side * 0.23, 2.76, 0), Vector3(0.62, 0.08, 0.98), Color.WHITE, Basis(Vector3.FORWARD, side * 0.7))
	kit.box("wood", Vector3(0, 3.18, 0), Vector3(0.04, 0.4, 0.04), Color.WHITE)
	kit.box("wood", Vector3(0, 3.24, 0), Vector3(0.04, 0.04, 0.24), Color.WHITE)
	return kit


## A fingerpost at a crossroads.
static func signpost() -> MeshKit:
	var kit := MeshKit.new()
	kit.box("wood", Vector3(0, 1.2, 0), Vector3(0.14, 2.7, 0.14), Color.WHITE)
	for e: Array in [[2.35, 0.0, 1.0], [2.05, PI / 2, 1.0], [1.75, PI, 0.9]]:
		var b := Basis(Vector3.UP, e[1])
		kit.box("whitewash", b * Vector3(0.45, 0, 0) + Vector3(0, e[0], 0), Vector3(0.85 * e[2], 0.22, 0.06), Color.WHITE, b)
	kit.box("tile", Vector3(0, 2.62, 0), Vector3(0.24, 0.12, 0.24), Color.WHITE)
	return kit


## A kilometre stone at the foot of a climb: whitewashed, red capped.
static func milestone() -> MeshKit:
	var kit := MeshKit.new()
	kit.box("whitewash", Vector3(0, 0.4, 0), Vector3(0.5, 0.9, 0.24), Color.WHITE)
	kit.box("tile", Vector3(0, 0.92, 0), Vector3(0.54, 0.18, 0.28), Color.WHITE)
	return kit


## One length of a root: from x 0 to x 1, thick to thin.
static func root_length() -> MeshKit:
	var kit := MeshKit.new()
	kit.tube("root", Vector3(-0.04, 0, 0), Vector3(1.04, 0, 0), 1.0, 0.72, 5, Color.WHITE)
	return kit


static func bale() -> MeshKit:
	var kit := MeshKit.new()
	kit.tube("straw", Vector3(-0.6, 0.65, 0), Vector3(0.6, 0.65, 0), 0.68, 0.68, 12, Color.WHITE)
	for x in [-0.6, 0.6]:
		kit.blob("straw_end", Vector3(x, 0.65, 0), Vector3(0.05, 0.66, 0.66), 2, 0.0, RandomNumberGenerator.new(), 0.0)
	return kit
