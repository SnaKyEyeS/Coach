extends RefCounted
## What people have built or left up here: huts and a chapel, trough and cairns,
## the bunting on the cols, the plank bridges. Surface names are material hooks.


static func _roof(kit: MeshKit, w: float, d: float, eave: float, ridge: float) -> void:
	var ex := w * 0.5 + 0.7
	var ez := d * 0.5 + 0.8
	for side: float in [-1.0, 1.0]:
		kit.quad("roof", Vector3(-ex, ridge, 0), Vector3(ex, ridge, 0), Vector3(ex, eave, side * ez), Vector3(-ex, eave, side * ez),
				Color.WHITE)
	for x: float in [-w * 0.5, w * 0.5]:
		kit.tri("wall_wood", Vector3(x, eave + 0.2, d * 0.5), Vector3(x, ridge - 0.1, 0), Vector3(x, eave + 0.2, -d * 0.5), Color.WHITE)


## A herders' hut facing +z: stone below, dark timber above, stones on the roof.
static func hut(rng: RandomNumberGenerator) -> MeshKit:
	var kit := MeshKit.new()
	var w := rng.randf_range(7.0, 10.0)
	var d := 6.0
	kit.box("wall_stone", Vector3(0, 0.4, 0), Vector3(w, 2.0, d), Color.WHITE)
	kit.box("wall_wood", Vector3(0, 2.3, 0), Vector3(w, 1.9, d), Color.WHITE)
	_roof(kit, w, d, 3.0, 5.2)
	for i in 9:
		var side := -1.0 if i % 2 == 0 else 1.0
		var t := rng.randf_range(0.25, 0.85)
		kit.blob("boulder", Vector3(rng.randf_range(-w, w) * 0.45, lerpf(5.2, 3.0, t) + 0.1, side * (d * 0.5 + 0.8) * t),
				Vector3(0.28, 0.16, 0.24), 0, 0.2, rng, 0.85)
	for x: float in [-w * 0.3, w * 0.3]:
		kit.box("frame", Vector3(x, 2.3, d * 0.5 + 0.03), Vector3(1.1, 0.95, 0.06), Color.WHITE)
		kit.box("window", Vector3(x, 2.3, d * 0.5 + 0.07), Vector3(0.85, 0.7, 0.04), Color.WHITE)
		kit.box("wall_wood", Vector3(x, 2.3, d * 0.5 + 0.1), Vector3(0.07, 0.72, 0.02), Color.WHITE)
		kit.box("shutter", Vector3(x - 0.78, 2.3, d * 0.5 + 0.06), Vector3(0.42, 0.98, 0.05), Color.WHITE)
		kit.box("shutter", Vector3(x + 0.78, 2.3, d * 0.5 + 0.06), Vector3(0.42, 0.98, 0.05), Color.WHITE)
	kit.box("door", Vector3(0, 1.1, d * 0.5 + 0.04), Vector3(1.0, 2.2, 0.08), Color.WHITE)
	kit.box("wall_stone", Vector3(w * 0.3, 5.0, 0), Vector3(0.7, 1.5, 0.7), Color.WHITE)
	# Wood stacked against the gable, a bench by the door.
	for i in 5:
		for j in 9 - i:
			kit.tube("log", Vector3(w * 0.5 + 0.05, 0.18 + i * 0.3, -2.0 + j * 0.42 + i * 0.2),
					Vector3(w * 0.5 + 0.8, 0.18 + i * 0.3, -2.0 + j * 0.42 + i * 0.2), 0.17, 0.17, 6, Color.WHITE)
	kit.box("log", Vector3(-w * 0.3, 0.55, d * 0.5 + 0.75), Vector3(1.8, 0.1, 0.45), Color.WHITE)
	for x: float in [-w * 0.3 - 0.7, -w * 0.3 + 0.7]:
		kit.box("wall_wood", Vector3(x, 0.25, d * 0.5 + 0.75), Vector3(0.12, 0.5, 0.35), Color.WHITE)
	return kit


## A small white chapel with a shingled spire, facing +z.
static func chapel() -> MeshKit:
	var kit := MeshKit.new()
	kit.box("plaster", Vector3(0, 1.7, 0), Vector3(4.6, 3.8, 7.0), Color.WHITE)
	for side: float in [-1.0, 1.0]:
		kit.quad("roof_red", Vector3(0, 6.0, -3.9), Vector3(0, 6.0, 3.9), Vector3(side * 3.0, 3.4, 3.9), Vector3(side * 3.0, 3.4, -3.9),
				Color.WHITE)
	for z: float in [-3.5, 3.5]:
		kit.tri("plaster", Vector3(-2.3, 3.6, z), Vector3(0, 5.9, z), Vector3(2.3, 3.6, z), Color.WHITE)
	kit.box("plaster", Vector3(0, 6.3, 2.6), Vector3(1.7, 2.4, 1.7), Color.WHITE)
	kit.tube("roof_red", Vector3(0, 7.4, 2.6), Vector3(0, 10.6, 2.6), 1.45, 0.03, 4, Color.WHITE)
	kit.box("door", Vector3(0, 6.5, 3.48), Vector3(0.6, 0.9, 0.05), Color.WHITE)
	kit.box("frame", Vector3(0, 11.0, 2.6), Vector3(0.08, 0.9, 0.08), Color.WHITE)
	kit.box("frame", Vector3(0, 11.15, 2.6), Vector3(0.5, 0.08, 0.08), Color.WHITE)
	kit.box("door", Vector3(0, 1.15, 3.53), Vector3(1.2, 2.3, 0.08), Color.WHITE)
	kit.tube("frame", Vector3(0, 3.2, 3.5), Vector3(0, 3.2, 3.58), 0.45, 0.45, 10, Color.WHITE)
	for side: float in [-1.0, 1.0]:
		for z: float in [-1.6, 1.0]:
			kit.box("door", Vector3(side * 2.33, 2.0, z), Vector3(0.05, 1.4, 0.55), Color.WHITE)
	return kit


## A hollowed larch trunk brimming with water, fed by a wooden spout; along x.
static func trough() -> MeshKit:
	var kit := MeshKit.new()
	for z: float in [-0.42, 0.42]:
		kit.box("log", Vector3(0, 0.55, z), Vector3(3.2, 0.6, 0.14), Color.WHITE)
	for x: float in [-1.55, 1.55]:
		kit.box("log", Vector3(x, 0.55, 0), Vector3(0.16, 0.6, 0.9), Color.WHITE)
		kit.box("wall_stone", Vector3(x * 0.75, 0.15, 0), Vector3(0.4, 0.3, 1.0), Color.WHITE)
	kit.box("water_still", Vector3(0, 0.78, 0), Vector3(3.0, 0.04, 0.72), Color.WHITE)
	kit.tube("log", Vector3(-1.9, 0, 0), Vector3(-1.9, 1.5, 0), 0.14, 0.11, 6, Color.WHITE)
	kit.tube("log", Vector3(-1.9, 1.35, 0), Vector3(-1.05, 1.2, 0), 0.06, 0.05, 6, Color.WHITE)
	kit.tube("water_still", Vector3(-1.05, 1.18, 0), Vector3(-0.9, 0.8, 0), 0.03, 0.02, 4, Color.WHITE)
	return kit


static func cairn(rng: RandomNumberGenerator, height: float) -> MeshKit:
	var kit := MeshKit.new()
	var y := 0.0
	var r := height * 0.34
	while y < height:
		kit.blob("boulder", Vector3(rng.randf_range(-0.08, 0.08), y + r * 0.45, rng.randf_range(-0.08, 0.08)),
				Vector3(r, r * 0.55, r * 0.9), 1, 0.25, rng, 0.75)
		y += r * 0.8
		r *= 0.82
	return kit


## A weathered wayside cross with its little gabled roof.
static func cross() -> MeshKit:
	var kit := MeshKit.new()
	kit.box("log", Vector3(0, 2.6, 0), Vector3(0.28, 5.2, 0.24), Color.WHITE)
	kit.box("log", Vector3(0, 4.0, 0), Vector3(2.3, 0.24, 0.22), Color.WHITE)
	for side: float in [-1.0, 1.0]:
		kit.quad("roof_red", Vector3(0, 5.75, -0.3), Vector3(0, 5.75, 0.3), Vector3(side * 1.3, 4.5, 0.3), Vector3(side * 1.3, 4.5, -0.3),
				Color.WHITE)
	return kit


## Two poles `span` apart across x, lines sagging between them, little flags.
static func bunting(rng: RandomNumberGenerator, span: float) -> MeshKit:
	var kit := MeshKit.new()
	for x: float in [-span * 0.5, span * 0.5]:
		kit.tube("log", Vector3(x, 0, 0), Vector3(x, 6.4, 0), 0.13, 0.08, 6, Color.WHITE)
	var flags := ["flag_red", "flag_yellow", "flag_white", "flag_blue", "flag_green"]
	for line in 2:
		var high := 6.3 - line * 1.0
		var last := Vector3(-span * 0.5, high, line * 0.1)
		var count := int(span / 0.6)
		for i in range(1, count + 1):
			var t := float(i) / count
			var p := Vector3(lerpf(-span * 0.5, span * 0.5, t), high - sin(t * PI) * 0.8, line * 0.1)
			kit.tube("door", last, p, 0.012, 0.012, 3, Color.WHITE)
			if i < count:
				var tip := p + Vector3(rng.randf_range(-0.1, 0.1), -rng.randf_range(0.4, 0.55), rng.randf_range(-0.2, 0.2))
				kit.tri(flags[(i + line * 2) % flags.size()], p - Vector3(0.2, 0, 0), p + Vector3(0.2, 0, 0), tip, Color.WHITE)
			last = p
	return kit


## Planks, beams and rails for the road from `from` to `to` m, where it crosses a
## torrent. It follows the road, bend and slope; its vertices are about `origin`.
static func bridge(route: Route, from: float, to: float, origin: Vector3) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 5
	var frame := func(s: float) -> Transform3D:
		var basis := Basis.looking_at(route.point(s + 0.5) - route.point(s - 0.5), Vector3.UP)
		return Transform3D(basis, route.point(s) - origin)
	var s := from
	while s < to:
		var at: Transform3D = frame.call(s)
		kit.box("log", at * Vector3(rng.randf_range(-0.08, 0.08), -0.18, 0), Vector3(4.2 + rng.randf_range(-0.2, 0.3), 0.22, 0.42),
				Color.WHITE, at.basis)
		s += 0.48
	# A beam along the road from `a` to `b`, `x` to its right and `y` over it.
	var beam := func(mat: String, a: float, b: float, x: float, y: float, wide: float, high: float) -> void:
		var p: Vector3 = (frame.call(a) as Transform3D) * Vector3(x, y, 0)
		var q: Vector3 = (frame.call(b) as Transform3D) * Vector3(x, y, 0)
		kit.box(mat, (p + q) * 0.5, Vector3(wide, high, p.distance_to(q) + 0.04), Color.WHITE, Basis.looking_at(q - p, Vector3.UP))
	var bays := maxi(roundi((to - from) / 2.8), 1)
	for i in bays:
		var a := lerpf(from, to, float(i) / bays)
		var b := lerpf(from, to, float(i + 1) / bays)
		# The beams that carry the planks: under each wheel rut, the middle and the sides.
		for x: float in [-1.5, 0.0, 1.5]:
			beam.call("wall_wood", a, b, x, -0.42, 0.3, 0.26)
		for x: float in [-1.95, 1.95]:
			beam.call("wall_wood", a, b, x, -0.45, 0.3, 0.45)
			beam.call("log", a, b, x, 0.98, 0.14, 0.14)
	for i in bays + 1:
		var at: Transform3D = frame.call(lerpf(from, to, float(i) / bays))
		for x: float in [-1.95, 1.95]:
			kit.box("log", at * Vector3(x, 0.45, 0), Vector3(0.18, 1.1, 0.18), Color.WHITE, at.basis)
	return kit


## A post and a span of two wires running 4 m along z.
static func fence() -> MeshKit:
	var kit := MeshKit.new()
	kit.tube("log", Vector3(0, -0.1, 0), Vector3(0, 1.15, 0), 0.075, 0.06, 5, Color.WHITE)
	for y: float in [0.62, 1.0]:
		kit.tube("wire", Vector3(0, y, 0), Vector3(0, y, 4.0), 0.012, 0.012, 3, Color.WHITE)
	return kit


## A marmot sitting up to whistle.
static func marmot() -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 9
	kit.blob("marmot", Vector3(0, 0.27, 0), Vector3(0.17, 0.3, 0.17), 1, 0.05, rng, 0.7)
	kit.blob("marmot", Vector3(0.03, 0.62, 0), Vector3(0.12, 0.11, 0.11), 1, 0.03, rng, 0.8)
	kit.blob("door", Vector3(0.14, 0.61, 0), Vector3(0.035, 0.035, 0.05), 0, 0.0, rng, 0.9)
	for z: float in [-0.07, 0.07]:
		kit.blob("marmot", Vector3(0.0, 0.73, z), Vector3(0.03, 0.04, 0.03), 0, 0.0, rng, 0.9)
		kit.tube("marmot", Vector3(0.1, 0.4, z), Vector3(0.18, 0.3, z * 0.6), 0.035, 0.025, 4, Color.WHITE)
	kit.tube("marmot", Vector3(-0.12, 0.12, 0), Vector3(-0.42, 0.06, 0), 0.07, 0.03, 5, Color.WHITE)
	return kit
