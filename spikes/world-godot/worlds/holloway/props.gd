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


## Roots spilling down a bank. Local +x points into the bank; the top is at the
## origin and the foot about 2.6 m lower and 1.9 m towards the lane.
static func roots(seed_: int) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = 900 + seed_
	var kit := MeshKit.new()
	for i in 4:
		var z := rng.randf_range(-0.7, 0.7)
		var end := rng.randf_range(0.5, 0.95)
		var phase := rng.randf() * TAU
		var points := []
		for k in 11:
			points.append(_on_bank(k / 10.0 * end, z, phase))
		var thick := rng.randf_range(0.035, 0.085)
		_limb(kit, "root", points, thick, 0.012, 5)
		# A fork or two, wandering off sideways.
		for f in [3, 6]:
			var fork := [points[f]]
			var turn := rng.randf_range(-1.0, 1.0)
			for k in range(1, 5):
				var t := minf(f / 10.0 * end + k * 0.07, 1.0)
				fork.append(_on_bank(t, z + turn * k * 0.22, phase + turn))
			_limb(kit, "root", fork, thick * 0.45, 0.008, 4)
	return kit


## A point on the face of the bank, `t` from its top (0) to its foot (1).
static func _on_bank(t: float, z: float, phase: float) -> Vector3:
	var d := 0.55 - 2.6 * t + sin(t * 17.0 + phase) * 0.07
	var y := -2.75 * smoothstep(0.05, 0.95, t) + 0.1 + sin(t * 23.0 + phase * 2.0) * 0.05
	return Vector3(d, y, z * (0.4 + t) + sin(t * 8.0 + phase) * 0.26 + sin(t * 19.0 + phase) * 0.08)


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
	kit.box("whitewash", Vector3(0, 0.95, 0), Vector3(0.6, 1.05, 0.7), Color.WHITE)
	for side: float in [-1.0, 1.0]:
		var tilt := Basis(Vector3.FORWARD, -side * 0.85)
		kit.box("tile", Vector3(side * 0.37, 2.33, 0), Vector3(0.54, 0.05, 0.86), Color.WHITE, tilt)
	kit.box("whitewash", Vector3(0, 2.2, 0), Vector3(0.3, 0.22, 0.66), Color.WHITE)
	kit.box("niche", Vector3(-0.61, 1.2, 0), Vector3(0.02, 0.45, 0.28), Color.WHITE)
	kit.box("candle", Vector3(-0.64, 0.9, 0), Vector3(0.02, 0.09, 0.05), Color.WHITE)
	kit.box("stone", Vector3(-0.66, 0.66, 0), Vector3(0.14, 0.05, 0.42), Color.WHITE)
	kit.box("wood", Vector3(0, 2.95, 0), Vector3(0.025, 0.24, 0.025), Color.WHITE)
	kit.box("wood", Vector3(0, 3.02, 0), Vector3(0.025, 0.025, 0.13), Color.WHITE)
	return kit


static func bale() -> MeshKit:
	var kit := MeshKit.new()
	kit.tube("straw", Vector3(-0.6, 0.65, 0), Vector3(0.6, 0.65, 0), 0.68, 0.68, 12, Color.WHITE)
	for x in [-0.6, 0.6]:
		kit.blob("straw_end", Vector3(x, 0.65, 0), Vector3(0.05, 0.66, 0.66), 2, 0.0, RandomNumberGenerator.new(), 0.0)
	return kit
