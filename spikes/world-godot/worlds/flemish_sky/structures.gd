extends RefCounted

const Kit := preload("../../kits/paintedsky/kit.gd")
## What people built in the polder, and their cattle: all from boxes, quads and
## tubes. Surface names are the material hook.


static func _roofed(kit: MeshKit, o: Vector3, w: float, d: float, h: float, rise: float, yaw: float,
		wall: String, roof: String, trim := true) -> void:
	var b := Basis(Vector3.UP, yaw)
	var p := func(x: float, y: float, z: float) -> Vector3: return o + b * Vector3(x, y, z)
	kit.box(wall, p.call(0, h * 0.5 - 0.3, 0), Vector3(w, h + 0.6, d), Color.WHITE, b)
	var ex := w * 0.5 + 0.35
	var ez := d * 0.5 + 0.5
	var top := h + rise
	kit.quad(roof, p.call(-ex, top, 0), p.call(ex, top, 0), p.call(ex, h - 0.15, ez), p.call(-ex, h - 0.15, ez), Color.WHITE)
	kit.quad(roof, p.call(ex, top, 0), p.call(-ex, top, 0), p.call(-ex, h - 0.15, -ez), p.call(ex, h - 0.15, -ez), Color(0.88, 0.88, 0.9))
	for x: float in [-w * 0.5, w * 0.5]:
		kit.tri(wall, p.call(x, h, d * 0.5), p.call(x, top - 0.15, 0), p.call(x, h, -d * 0.5), Color.WHITE)
	if not trim:
		kit.box("roof_dark", p.call(0, top + 0.02, 0), Vector3(ex * 2.0, 0.16, 0.24), Color.WHITE, b)
		return
	# Courses of tiles: thin darker lines across both slopes.
	for c in range(1, 7):
		var f := c / 7.0
		for side: float in [-1.0, 1.0]:
			var y := lerpf(top, h - 0.15, f) + 0.035
			var z := side * ez * f
			kit.box("roof_line", p.call(0, y, z), Vector3(ex * 2.0, 0.035, 0.09), Color.WHITE, b)
	# Barge boards on the gables.
	for x: float in [-ex, ex]:
		for side: float in [-1.0, 1.0]:
			kit.tube("frame", p.call(x, top, 0), p.call(x, h - 0.15, side * ez), 0.09, 0.09, 4, Color.WHITE)
	# Ridge and a few courses of tiles, so that the roof is not one flat tone.
	kit.box("roof_dark", p.call(0, top + 0.02, 0), Vector3(ex * 2.0, 0.16, 0.24), Color.WHITE, b)


static func _openings(kit: MeshKit, o: Vector3, w: float, d: float, yaw: float, count: int) -> void:
	var b := Basis(Vector3.UP, yaw)
	for face: float in [-1.0, 1.0]:
		for i in count:
			var x := (i + 0.5) * w / count - w * 0.5
			var z := face * (d * 0.5 + 0.03)
			if i == count / 2 and face > 0.0:
				kit.box("frame", o + b * Vector3(x, 1.1, z), Vector3(1.25, 2.3, 0.06), Color.WHITE, b)
				kit.box("door", o + b * Vector3(x, 1.05, z + face * 0.03), Vector3(1.0, 2.1, 0.06), Color.WHITE, b)
				continue
			kit.box("frame", o + b * Vector3(x, 1.4, z), Vector3(1.0, 1.15, 0.06), Color.WHITE, b)
			kit.box("window", o + b * Vector3(x, 1.4, z + face * 0.03), Vector3(0.78, 0.92, 0.06), Color.WHITE, b)
			for s: float in [-0.75, 0.75]:
				kit.box("shutter", o + b * Vector3(x + s, 1.4, z), Vector3(0.42, 1.15, 0.07), Color.WHITE, b)


## A long low farmhouse, a tall barn and a shed round a yard open to +z.
static func farm(rng: RandomNumberGenerator) -> MeshKit:
	var kit := MeshKit.new()
	_roofed(kit, Vector3(0, 0, -7), 17, 7, 2.9, 3.6, 0.0, "wall_white", "roof_red")
	_openings(kit, Vector3(0, 0, -7), 17, 7, 0.0, 6)
	for x: float in [-6.0, 4.5]:
		kit.box("wall_brick", Vector3(x, 6.3, -7), Vector3(0.6, 1.5, 0.6), Color.WHITE)
	_roofed(kit, Vector3(-13, 0, 3), 15, 9, 3.6, 4.6, PI / 2, "wall_brick", "roof_red" if rng.randf() < 0.6 else "roof_dark")
	kit.box("door", Vector3(-8.45, 1.6, 3), Vector3(0.1, 3.2, 3.4), Color.WHITE)
	# The barn's gable and back: doors, hatches and small windows.
	for z: float in [-4.55, 10.55]:
		var out := signf(z - 3.0)
		kit.box("frame", Vector3(-13, 1.3, z), Vector3(2.5, 2.7, 0.06), Color.WHITE)
		kit.box("door", Vector3(-13, 1.25, z + out * 0.03), Vector3(2.3, 2.55, 0.06), Color.WHITE)
		kit.box("frame", Vector3(-13, 5.0, z), Vector3(1.1, 1.1, 0.06), Color.WHITE)
		kit.box("window", Vector3(-13, 5.0, z + out * 0.03), Vector3(0.9, 0.9, 0.06), Color.WHITE)
		for x: float in [-16.0, -10.0]:
			kit.box("window", Vector3(x, 1.7, z), Vector3(0.6, 0.6, 0.08), Color.WHITE)
	for z: float in [-1.5, 1.2, 6.0, 8.6]:
		kit.box("frame", Vector3(-17.53, 1.6, z), Vector3(0.06, 0.9, 1.0), Color.WHITE)
		kit.box("window", Vector3(-17.56, 1.6, z), Vector3(0.06, 0.72, 0.82), Color.WHITE)
	_roofed(kit, Vector3(12, 0, 2), 9, 6, 2.6, 2.4, PI / 2, "wall_brick", "roof_red")
	_openings(kit, Vector3(12, 0, 2), 9, 6, PI / 2, 3)
	return kit


## A village house standing on the street: its front to +z at z = 0, `w` wide
## along the road. A third are gabled to the street, in steps.
static func house(rng: RandomNumberGenerator, w: float) -> MeshKit:
	var kit := MeshKit.new()
	var d := rng.randf_range(6.0, 7.5)
	var h := rng.randf_range(2.6, 4.4)
	var wall: String = ["wall_brick", "wall_brick", "wall_white", "wall_ochre", "wall_dark"][rng.randi() % 5]
	var roof := "roof_red" if rng.randf() < 0.7 else "roof_dark"
	var gabled := rng.randf() < 0.36
	var mid := Vector3(0, 0, -d * 0.5)
	if gabled:
		var rise := w * 0.55
		_roofed(kit, mid, d, w - 0.3, h, rise, PI / 2, wall, roof, false)
		# The stepped gable standing proud of the roof.
		var steps := 5
		for i in steps:
			var y := h + rise * i / steps
			var half := w * 0.5 * (1.0 - float(i) / steps)
			kit.box(wall, Vector3(0, y + rise / steps * 0.5 + 0.12, 0.02), Vector3(half * 2.0, rise / steps + 0.02, 0.28), Color.WHITE)
			kit.box("frame", Vector3(0, y + rise / steps + 0.15, 0.04), Vector3(half * 2.0 + 0.12, 0.09, 0.36), Color.WHITE)
		kit.box("window", Vector3(0, h + rise * 0.3, 0.18), Vector3(0.8, 0.9, 0.05), Color.WHITE)
		kit.box("frame", Vector3(0, h + rise * 0.3, 0.17), Vector3(1.0, 1.1, 0.04), Color.WHITE)
	else:
		_roofed(kit, mid, w - 0.7, d, h, d * rng.randf_range(0.45, 0.6), 0.0, wall, roof, false)
		kit.box(wall, Vector3(0, h * 0.5, -d * 0.5), Vector3(w, h, d - 0.05), Color.WHITE)
		# A gutter line.
		kit.box("frame", Vector3(0, h - 0.06, 0.45), Vector3(w, 0.1, 0.12), Color.WHITE)
		kit.box("wall_brick", Vector3(w * (0.3 if rng.randf() < 0.5 else -0.3), h + d * 0.48, -d * 0.5), Vector3(0.55, 1.4, 0.55), Color.WHITE)
		# Shade under the eaves.
		kit.box("plinth", Vector3(0, h - 0.22, 0.03), Vector3(w, 0.16, 0.04), Color.WHITE)
	kit.box("plinth", Vector3(0, 0.25, 0.04), Vector3(w + 0.04, 0.55, 0.08), Color.WHITE)
	var bays := maxi(int(w / 1.7), 2)
	var door := rng.randi() % bays
	var shutter := rng.randf() < 0.5
	var floors := 2 if h > 3.9 else 1
	for i in bays:
		var x := (i + 0.5) * w / bays - w * 0.5
		for f in floors:
			var y := 1.45 + f * 2.15
			if i == door and f == 0:
				kit.box("frame", Vector3(x, 1.15, 0.05), Vector3(1.15, 2.3, 0.06), Color.WHITE)
				kit.box("door" if i % 2 == 0 else "hull_red", Vector3(x, 1.1, 0.09), Vector3(0.92, 2.15, 0.06), Color.WHITE)
				kit.box("hatch", Vector3(x, 0.08, 0.3), Vector3(1.3, 0.18, 0.55), Color.WHITE)
				continue
			kit.box("frame", Vector3(x, y, 0.05), Vector3(0.98, 1.25, 0.06), Color.WHITE)
			kit.box("window", Vector3(x, y, 0.09), Vector3(0.8, 1.07, 0.04), Color.WHITE)
			kit.box("frame", Vector3(x, y, 0.12), Vector3(0.06, 1.07, 0.02), Color.WHITE)
			kit.box("frame", Vector3(x, y + 0.22, 0.12), Vector3(0.8, 0.06, 0.02), Color.WHITE)
			kit.box("hatch", Vector3(x, y - 0.66, 0.1), Vector3(1.1, 0.1, 0.16), Color.WHITE)
			if shutter and f == 0:
				for side: float in [-0.66, 0.66]:
					kit.box("shutter", Vector3(x + side, y, 0.06), Vector3(0.3, 1.2, 0.07), Color.WHITE)
			# A box of geraniums under some windows.
			if rng.randf() < 0.35:
				kit.box("timber_dark", Vector3(x, y - 0.75, 0.22), Vector3(0.95, 0.18, 0.22), Color.WHITE)
				for n in 9:
					var at := Vector3(x - 0.42 + n * 0.105, y - 0.62 + rng.randf_range(-0.03, 0.07), 0.26)
					kit.quad("flower_red", at + Vector3(-0.08, 0, 0), at + Vector3(0, 0.1, 0), at + Vector3(0.08, 0, 0), at + Vector3(0, -0.07, 0), Color.WHITE)
	return kit


## Between house and road: a brick pavement `w` long and a clipped hedge or a
## low wall in places. Local z = 0 is the house front, the road at +z.
static func front(rng: RandomNumberGenerator, w: float, depth: float) -> MeshKit:
	var kit := MeshKit.new()
	kit.box("pave", Vector3(0, 0.04, depth * 0.5), Vector3(w, 0.16, depth), Color.WHITE)
	var pick := rng.randf()
	if pick < 0.3:
		# Rounded bushes clipped into a run, under a skin of small leaves.
		var x := -w * 0.38
		while x < w * 0.38:
			kit.blob("hedge", Vector3(x, 0.3, depth - 0.25), Vector3(0.34, rng.randf_range(0.3, 0.42), 0.26), 1, 0.14, rng, 0.6)
			x += 0.42
		for i in int(w * 90.0):
			var at := Vector3(rng.randf_range(-w, w) * 0.44, rng.randf_range(0.1, 0.7), depth - 0.25 + rng.randf_range(-0.2, 0.2))
			var a := Vector3(rng.randf_range(0.04, 0.09), rng.randf_range(-0.05, 0.05), 0)
			var b := Vector3(0, rng.randf_range(0.03, 0.06), rng.randf_range(-0.03, 0.03))
			kit.quad("hedge", at - a, at + b, at + a, at - b, Color.WHITE)
	elif pick < 0.45:
		kit.box("wall_brick", Vector3(0, 0.3, depth - 0.2), Vector3(w * 0.8, 0.6, 0.22), Color.WHITE)
		kit.box("frame", Vector3(0, 0.63, depth - 0.2), Vector3(w * 0.8 + 0.06, 0.08, 0.3), Color.WHITE)
	elif pick < 0.62:
		# A bench.
		kit.box("timber", Vector3(0, 0.45, 0.55), Vector3(1.5, 0.08, 0.45), Color.WHITE)
		kit.box("timber", Vector3(0, 0.82, 0.34), Vector3(1.5, 0.35, 0.06), Color.WHITE)
		for x: float in [-0.62, 0.62]:
			kit.box("plinth", Vector3(x, 0.22, 0.55), Vector3(0.08, 0.45, 0.4), Color.WHITE)
	return kit


## A brick garden wall `w` long with a capping and a plank door.
static func garden_wall(w: float) -> MeshKit:
	var kit := MeshKit.new()
	kit.box("wall_dark", Vector3(0, 0.9, 0), Vector3(w, 2.0, 0.35), Color.WHITE)
	kit.box("frame", Vector3(0, 1.95, 0), Vector3(w + 0.1, 0.1, 0.45), Color.WHITE)
	kit.box("frame", Vector3(-w * 0.2, 0.95, 0.19), Vector3(1.2, 1.9, 0.04), Color.WHITE)
	kit.box("shutter", Vector3(-w * 0.2, 0.9, 0.22), Vector3(1.0, 1.8, 0.04), Color.WHITE)
	# A bicycle left against it.
	for x: float in [0.9, 1.95]:
		for i in 14:
			var a := TAU * i / 14
			var b := TAU * (i + 1) / 14
			var o := Vector3(x, 0.34, 0.42)
			kit.tube("hull", o + Vector3(cos(a), sin(a), 0) * 0.34, o + Vector3(cos(b), sin(b), 0) * 0.34, 0.025, 0.025, 4, Color.WHITE)
	for bar: Array in [[0.9, 0.34, 1.35, 0.3], [1.35, 0.3, 1.15, 0.85], [1.15, 0.85, 0.9, 0.34], [1.15, 0.8, 1.75, 0.82],
			[1.75, 0.82, 1.35, 0.3], [1.75, 0.82, 1.95, 0.34], [1.75, 0.82, 1.7, 1.02], [1.15, 0.85, 1.1, 0.98]]:
		kit.tube("hull_red", Vector3(bar[0], bar[1], 0.42), Vector3(bar[2], bar[3], 0.42), 0.022, 0.022, 4, Color.WHITE)
	return kit


## A wayside shrine facing +z: a brick pier, a niche, a little roof and a cross.
static func shrine() -> MeshKit:
	var kit := MeshKit.new()
	kit.box("plinth", Vector3(0, 0.15, 0), Vector3(1.3, 0.5, 1.1), Color.WHITE)
	kit.box("wall_brick", Vector3(0, 1.4, 0), Vector3(1.0, 2.2, 0.8), Color.WHITE)
	kit.box("wall_white", Vector3(0, 1.9, 0.42), Vector3(0.6, 0.8, 0.04), Color.WHITE)
	kit.box("shutter", Vector3(0, 1.85, 0.45), Vector3(0.22, 0.5, 0.04), Color.WHITE)
	_roofed(kit, Vector3(0, 2.5, 0), 1.2, 0.9, 0.1, 0.7, PI / 2, "wall_brick", "roof_red", false)
	kit.box("frame", Vector3(0, 3.55, 0.35), Vector3(0.07, 0.55, 0.07), Color.WHITE)
	kit.box("frame", Vector3(0, 3.65, 0.35), Vector3(0.32, 0.07, 0.07), Color.WHITE)
	for i in 14:
		var a := TAU * i / 14
		kit.quad("flower_red" if i % 3 else "flower_yellow", Vector3(sin(a) * 0.5 - 0.07, 0.45, 0.62), Vector3(sin(a) * 0.5, 0.55, 0.62),
				Vector3(sin(a) * 0.5 + 0.07, 0.45, 0.62), Vector3(sin(a) * 0.5, 0.37, 0.62), Color.WHITE)
	return kit


## An iron wind pump: a lattice mast, a many-bladed wheel towards +z, a vane.
static func wind_pump() -> MeshKit:
	var kit := MeshKit.new()
	for x: float in [-1.0, 1.0]:
		for z: float in [-1.0, 1.0]:
			kit.tube("hull", Vector3(x * 1.3, -0.2, z * 1.3), Vector3(x * 0.2, 8.0, z * 0.2), 0.07, 0.05, 4, Color.WHITE)
	for y: float in [2.0, 4.5, 6.6]:
		var r := lerpf(1.3, 0.2, y / 8.0)
		kit.box("hull", Vector3(0, y, r), Vector3(r * 2.0, 0.07, 0.07), Color.WHITE)
		kit.box("hull", Vector3(0, y, -r), Vector3(r * 2.0, 0.07, 0.07), Color.WHITE)
	var hub := Vector3(0, 8.2, 0.5)
	for i in 14:
		var a := TAU * i / 14
		var b := a + 0.28
		kit.quad("canvas", hub + Vector3(cos(a), sin(a), 0) * 0.45, hub + Vector3(cos(a), sin(a), 0.05) * 1.8,
				hub + Vector3(cos(b), sin(b), 0.1) * 1.8, hub + Vector3(cos(b), sin(b), 0) * 0.45, Color.WHITE)
	kit.tube("hull", hub, Vector3(0, 8.2, -1.6), 0.06, 0.04, 4, Color.WHITE)
	kit.quad("hull_red", Vector3(0, 8.7, -1.5), Vector3(0, 8.9, -2.7), Vector3(0, 7.5, -2.7), Vector3(0, 7.8, -1.5), Color.WHITE)
	return kit


## A man fishing from a stool under a green umbrella, facing +z (the water).
static func angler() -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 3
	kit.box("timber", Vector3(0, 0.3, 0), Vector3(0.4, 0.08, 0.4), Color.WHITE)
	kit.tube("hull", Vector3(0, 0.35, 0), Vector3(0, 0.95, 0.08), 0.22, 0.19, 7, Color.WHITE)
	kit.blob("wall_ochre", Vector3(0, 1.15, 0.1), Vector3(0.14, 0.15, 0.14), 1, 0.0, rng, 0.85)
	kit.tube("timber_dark", Vector3(0, 1.22, 0.1), Vector3(0, 1.34, 0.1), 0.2, 0.08, 8, Color.WHITE)
	for x: float in [-0.13, 0.13]:
		kit.tube("plinth", Vector3(x, 0.38, 0.05), Vector3(x, 0.42, 0.5), 0.09, 0.08, 5, Color.WHITE)
		kit.tube("plinth", Vector3(x, 0.42, 0.5), Vector3(x, 0.0, 0.65), 0.08, 0.07, 5, Color.WHITE)
	kit.tube("timber_dark", Vector3(0.1, 0.7, 0.3), Vector3(0.4, 1.7, 3.6), 0.022, 0.008, 3, Color.WHITE)
	kit.tube("timber_dark", Vector3(-0.55, 0.0, -0.3), Vector3(-0.4, 1.75, -0.1), 0.025, 0.025, 4, Color.WHITE)
	var top := Vector3(-0.35, 2.05, -0.05)
	for i in 10:
		var a := TAU * i / 10
		var b := TAU * (i + 1) / 10
		kit.tri("shutter", top, top + Vector3(cos(a) * 1.05, -0.4, sin(a) * 1.05), top + Vector3(cos(b) * 1.05, -0.4, sin(b) * 1.05), Color.WHITE)
	return kit


## The churchyard wall, round a church standing at the origin.
static func churchyard() -> MeshKit:
	var kit := MeshKit.new()
	for run: Array in [[Vector3(-14, 0, -16), Vector3(-14, 0, -5)], [Vector3(-14, 0, 5), Vector3(-14, 0, 16)],
			[Vector3(-14, 0, 16), Vector3(40, 0, 16)], [Vector3(-14, 0, -16), Vector3(40, 0, -16)], [Vector3(40, 0, -16), Vector3(40, 0, 16)]]:
		var a: Vector3 = run[0]
		var b: Vector3 = run[1]
		var box := Vector3(maxf(absf(b.x - a.x), 0.45), 1.4, maxf(absf(b.z - a.z), 0.45))
		kit.box("wall_brick", (a + b) * 0.5 + Vector3(0, 0.6, 0), box, Color.WHITE)
		kit.box("hatch", (a + b) * 0.5 + Vector3(0, 1.36, 0), Vector3(box.x + 0.15, 0.14, box.z + 0.15), Color.WHITE)
	for z: float in [-5.0, 5.0]:
		kit.box("wall_brick", Vector3(-14, 1.1, z), Vector3(0.9, 2.4, 0.9), Color.WHITE)
		kit.box("hatch", Vector3(-14, 2.4, z), Vector3(1.1, 0.25, 1.1), Color.WHITE)
	return kit


static func lockhouse() -> MeshKit:
	var kit := MeshKit.new()
	_roofed(kit, Vector3.ZERO, 8, 6, 3.4, 3.4, 0.0, "wall_brick", "roof_red")
	_openings(kit, Vector3.ZERO, 8, 6, 0.0, 3)
	kit.box("wall_white", Vector3(-2.5, 6.4, 0), Vector3(0.6, 1.4, 0.6), Color.WHITE)
	return kit


## A wooden post mill on its mound; the sails are `sails()`.
static func mill() -> MeshKit:
	var kit := MeshKit.new()
	for i in 4:
		var a := TAU * i / 4 + PI / 4
		kit.tube("timber_dark", Vector3(cos(a) * 3.0, 0, sin(a) * 3.0), Vector3(cos(a) * 0.5, 3.6, sin(a) * 0.5), 0.22, 0.18, 5, Color.WHITE)
	kit.tube("timber_dark", Vector3(0, -0.3, 0), Vector3(0, 4.2, 0), 0.45, 0.4, 7, Color.WHITE)
	_roofed(kit, Vector3(0, 3.6, 0), 4.6, 5.2, 4.6, 2.6, 0.0, "timber", "roof_dark")
	for y: float in [4.3, 5.2, 6.1, 7.0, 7.9]:
		kit.box("timber_dark", Vector3(0, y, 0), Vector3(4.68, 0.1, 5.28), Color.WHITE)
	kit.box("window", Vector3(0, 6.5, 2.62), Vector3(0.7, 0.8, 0.05), Color.WHITE)
	# The tail pole and stair.
	kit.tube("timber_dark", Vector3(0, 4.0, -2.6), Vector3(0, 0.2, -8.0), 0.16, 0.16, 5, Color.WHITE)
	return kit


static func sails() -> MeshKit:
	var kit := MeshKit.new()
	for k in 4:
		var b := Basis(Vector3.BACK, TAU * k / 4)
		kit.tube("timber_dark", Vector3.ZERO, b * Vector3(0, 9.0, 0), 0.17, 0.09, 5, Color.WHITE)
		for i in 9:
			var y := 1.9 + i * 0.85
			kit.box("sail_wood", b * Vector3(0.85, y, 0.02), Vector3(1.55, 0.09, 0.07), Color.WHITE, b)
		for x: float in [0.75, 1.6]:
			kit.box("sail_wood", b * Vector3(x, 5.3, 0.02), Vector3(0.09, 7.0, 0.07), Color.WHITE, b)
		kit.quad("canvas", b * Vector3(0.12, 2.0, 0), b * Vector3(0.75, 2.0, 0), b * Vector3(0.75, 8.6, 0), b * Vector3(0.12, 8.6, 0), Color.WHITE)
	kit.blob("timber_dark", Vector3.ZERO, Vector3(0.4, 0.4, 0.5), 0, 0.0, RandomNumberGenerator.new())
	return kit


## A white double-leaf drawbridge over the side channel; the road runs along -z
## through it, deck at y = 0.
static func drawbridge(deck: float) -> MeshKit:
	var kit := MeshKit.new()
	kit.box("timber", Vector3(0, -0.22, 0), Vector3(4.2, 0.3, 13.0), Color.WHITE)
	for z: float in [-6.2, 6.2]:
		kit.box("wall_brick", Vector3(0, -deck * 0.5 - 0.3, z), Vector3(4.6, deck + 0.2, 1.4), Color.WHITE)
		kit.box("frame", Vector3(0, -0.1, z), Vector3(4.8, 0.18, 1.55), Color.WHITE)
	for x: float in [-2.05, 2.05]:
		# Rails.
		for y: float in [0.55, 1.05]:
			kit.box("frame", Vector3(x, y, 0), Vector3(0.1, 0.1, 12.6), Color.WHITE)
		for i in 9:
			kit.box("frame", Vector3(x, 0.5, -6.2 + i * 1.55), Vector3(0.12, 1.1, 0.12), Color.WHITE)
		# Tall posts, the raised balance beams and their chains.
		kit.box("frame", Vector3(x * 1.12, 2.4, 1.8), Vector3(0.34, 5.0, 0.34), Color.WHITE)
		kit.tube("frame", Vector3(x * 1.12, 0.0, 4.0), Vector3(x * 1.12, 3.8, 1.9), 0.11, 0.11, 4, Color.WHITE)
		kit.tube("frame", Vector3(x * 1.12, 4.3, 6.3), Vector3(x * 1.12, 5.5, -2.6), 0.17, 0.14, 5, Color.WHITE)
		kit.tube("door", Vector3(x * 1.12, 5.5, -2.5), Vector3(x * 1.0, 0.0, -4.4), 0.03, 0.03, 3, Color.WHITE)
		kit.box("hull_red", Vector3(x * 1.12, 4.3, 6.3), Vector3(0.45, 0.6, 1.0), Color.WHITE)
	kit.box("frame", Vector3(0, 4.9, 1.8), Vector3(4.9, 0.3, 0.3), Color.WHITE)
	return kit


## Two pairs of gates and their balance beams across a canal `width` wide,
## from x = 0 (near bank) to x = width.
static func lock_gates(width: float, length: float) -> MeshKit:
	var kit := MeshKit.new()
	for z: float in [-length * 0.5, length * 0.5]:
		for leaf: float in [0.0, 1.0]:
			var from := Vector3(leaf * width, 1.25, z)
			var to := Vector3(width * 0.5, 1.25, z - 1.2)
			var along := to - from
			var b := Basis.looking_at(along.normalized(), Vector3.UP)
			kit.box("timber_dark", (from + to) * 0.5, Vector3(0.45, 2.1, along.length()), Color.WHITE, b)
			kit.box("frame", (from + to) * 0.5 + Vector3(0, 1.14, 0), Vector3(0.55, 0.14, along.length()), Color.WHITE, b)
			var back := from - along.normalized() * 4.6
			# A walk with a white rail along the top of the leaf.
			for t: float in [0.15, 0.5, 0.85]:
				var post := from.lerp(to, t)
				kit.box("frame", post + Vector3(0, 1.65, 0), Vector3(0.09, 0.95, 0.09), Color.WHITE)
			kit.tube("frame", from + Vector3(0, 2.1, 0), to + Vector3(0, 2.1, 0), 0.05, 0.05, 4, Color.WHITE)
			kit.tube("frame", to.lerp(from, 0.7) + Vector3(0, 1.3, 0), back + Vector3(0, 0.55, 0), 0.24, 0.24, 6, Color.WHITE)
			kit.tube("plinth", back + Vector3(0, 0.55, 0), back - along.normalized() * 0.9 + Vector3(0, 0.45, 0), 0.27, 0.27, 6, Color.WHITE)
		for x: float in [-0.5, width + 0.5]:
			kit.box("wall_brick", Vector3(x, 0.3, z), Vector3(1.4, 1.6, 4.5), Color.WHITE)
			kit.box("frame", Vector3(x, 1.15, z), Vector3(1.55, 0.16, 4.65), Color.WHITE)
	# Foam below the lower gates, and striped posts along the chamber.
	for i in 40:
		var at := Vector3(width * fposmod(i * 0.618, 1.0), 0.02, length * 0.5 + 0.5 + fposmod(i * 0.377, 1.0) * 2.6)
		kit.quad("frame", at, at + Vector3(0.45, 0, 0.08), at + Vector3(0.35, 0, 0.26), at + Vector3(-0.05, 0, 0.2), Color.WHITE)
	for i in 6:
		for x: float in [-0.7, width + 0.7]:
			var z := lerpf(-length * 0.5 + 6.0, length * 0.5 - 6.0, i / 5.0)
			kit.tube("frame", Vector3(x, 0.3, z), Vector3(x, 1.55, z), 0.15, 0.15, 6, Color.WHITE)
			kit.tube("plinth", Vector3(x, 1.15, z), Vector3(x, 1.4, z), 0.17, 0.17, 6, Color.WHITE)
	return kit


## A canal barge lying along z, waterline at y = 0.
static func barge() -> MeshKit:
	var kit := MeshKit.new()
	var half := 2.1
	var rows := [[-12.6, 0.08], [-12.0, 0.6], [-10.8, 1.2], [-9.0, 1.7], [-7.0, 2.0], [-5.0, half], [7.0, half], [9.0, 2.0],
			[10.4, 1.7], [11.2, 1.3], [11.6, 0.8]]
	for i in rows.size() - 1:
		var z0: float = rows[i][0]
		var z1: float = rows[i + 1][0]
		var w0: float = rows[i][1]
		var w1: float = rows[i + 1][1]
		for side: float in [-1.0, 1.0]:
			kit.quad("hull", Vector3(w0 * side, 1.0, z0), Vector3(w1 * side, 1.0, z1), Vector3(w1 * side * 0.8, -0.1, z1), Vector3(w0 * side * 0.8, -0.1, z0), Color.WHITE)
			kit.quad("hull_red", Vector3(w0 * side * 1.02, 0.98, z0), Vector3(w1 * side * 1.02, 0.98, z1), Vector3(w1 * side * 1.02, 0.78, z1), Vector3(w0 * side * 1.02, 0.78, z0), Color.WHITE)
		kit.quad("deck", Vector3(-w0, 1.0, z0), Vector3(w0, 1.0, z0), Vector3(w1, 1.0, z1), Vector3(-w1, 1.0, z1), Color.WHITE)
	kit.quad("hull", Vector3(-1.0, 1.0, 11.5), Vector3(1.0, 1.0, 11.5), Vector3(0.8, -0.1, 11.5), Vector3(-0.8, -0.1, 11.5), Color.WHITE)
	for i in 4:
		kit.box("hatch", Vector3(0, 1.3, -6.0 + i * 3.1), Vector3(3.0, 0.6, 2.9), Color.WHITE)
	kit.box("wall_white", Vector3(0, 2.0, 8.2), Vector3(2.6, 2.0, 2.6), Color.WHITE)
	kit.box("window", Vector3(0, 2.45, 8.2), Vector3(2.66, 0.7, 2.2), Color.WHITE)
	kit.box("roof_red", Vector3(0, 3.08, 8.2), Vector3(2.9, 0.18, 2.9), Color.WHITE)
	# Fenders, bollards, a rail by the wheelhouse, flowers on its roof, a pennant.
	for z: float in [-5.0, -1.0, 3.0, 6.5]:
		for side: float in [-1.0, 1.0]:
			kit.tube("plinth", Vector3(side * 2.12, 0.55, z), Vector3(side * 2.26, 0.55, z), 0.34, 0.34, 9, Color.WHITE)
	for z: float in [-10.0, 9.6]:
		for x: float in [-0.6, 0.6]:
			kit.tube("plinth", Vector3(x, 1.0, z), Vector3(x, 1.45, z), 0.11, 0.14, 7, Color.WHITE)
	for x: float in [-1.31, 1.31]:
		for i in 3:
			kit.tube("frame", Vector3(x, 1.7, 7.4 + i * 0.8), Vector3(x + signf(x) * 0.03, 1.7, 7.4 + i * 0.8), 0.2, 0.2, 9, Color.WHITE)
	kit.box("hull_red", Vector3(0, 3.28, 8.6), Vector3(1.4, 0.22, 0.4), Color.WHITE)
	kit.tube("timber_dark", Vector3(0, 1.0, 11.2), Vector3(0, 2.6, 11.7), 0.04, 0.03, 4, Color.WHITE)
	kit.tri("flag", Vector3(0, 2.6, 11.7), Vector3(0, 2.1, 11.55), Vector3(0, 2.3, 12.7), Color.WHITE)
	kit.tube("timber_dark", Vector3(0, 1.0, -8.5), Vector3(0, 4.5, -8.5), 0.07, 0.04, 4, Color.WHITE)
	# Washing on a line between mast and wheelhouse.
	var from := Vector3(0, 3.6, -8.5)
	var to := Vector3(0, 3.1, 6.9)
	kit.tube("timber_dark", from, to, 0.035, 0.035, 3, Color.WHITE)
	var cloth := ["frame", "hull_red", "shutter", "frame", "flag"]
	for i in 5:
		var p := from.lerp(to, 0.45 + i * 0.09)
		kit.quad(cloth[i], p, p + Vector3(0, -0.03, 0.5), p + Vector3(0, -0.55 + (i % 2) * 0.18, 0.46), p + Vector3(0, -0.5 + (i % 2) * 0.18, 0.04), Color(0.82, 0.8, 0.76))
	return kit


## A cow: see the kit.
static func cow(variant: int, pose: int) -> MeshKit:
	return Kit.cow(variant, pose)


static func sheep(variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 80 + variant
	kit.blob("cow_white", Vector3(0, 0.62, 0), Vector3(0.56, 0.36, 0.33), 2, 0.09, rng, 0.82)
	var head := Vector3(0.66, 0.42 + variant * 0.3, 0)
	kit.blob("cow_black", head, Vector3(0.17, 0.13, 0.11), 1, 0.0, rng, 0.8)
	for x: float in [-0.3, 0.3]:
		for z: float in [-0.15, 0.15]:
			kit.tube("cow_black", Vector3(x, 0.4, z), Vector3(x, 0.0, z), 0.05, 0.035, 4, Color.WHITE)
	return kit


static func bale() -> MeshKit:
	var kit := MeshKit.new()
	var a := Vector3(-0.6, 0.62, 0)
	var b := Vector3(0.6, 0.62, 0)
	kit.tube("hay", a, b, 0.64, 0.64, 12, Color.WHITE)
	for p: Array in [[a, -1.0], [b, 1.0]]:
		for i in 12:
			var t := TAU * i / 12
			var u := TAU * (i + 1) / 12
			kit.tri("hay_end", p[0], p[0] + Vector3(0, sin(t), cos(t)) * 0.63, p[0] + Vector3(0, sin(u), cos(u)) * 0.63, Color.WHITE)
	return kit


## A weathered field gate or rail, 3 m along x.
static func fence() -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 5
	var tops: Array[Vector3] = []
	for x: float in [-1.5, -0.45, 0.6, 1.5]:
		var top := Vector3(x + rng.randf_range(-0.09, 0.09), rng.randf_range(0.62, 0.92), rng.randf_range(-0.07, 0.07))
		if x < 1.5:
			kit.tube("weathered", Vector3(x, -0.15, 0), top, 0.05, 0.032, 5, Color.WHITE)
		tops.append(Vector3(x, 0.66, 0) if x == 1.5 or x == -1.5 else top - Vector3(0, 0.1, 0))
	for i in tops.size() - 1:
		var mid := tops[i].lerp(tops[i + 1], 0.5) - Vector3(0, 0.06, 0)
		kit.tube("weathered", tops[i], mid, 0.018, 0.018, 3, Color.WHITE)
		kit.tube("weathered", mid, tops[i + 1], 0.018, 0.018, 3, Color.WHITE)
	return kit


## A brick water tower: a waisted shaft, a broad round tank and its cap.
static func water_tower() -> MeshKit:
	var kit := MeshKit.new()
	kit.tube("wall_brick", Vector3(0, 0, 0), Vector3(0, 24, 0), 4.2, 3.0, 10, Color.WHITE)
	kit.tube("wall_brick", Vector3(0, 24, 0), Vector3(0, 28, 0), 3.0, 7.0, 10, Color.WHITE)
	kit.tube("wall_dark", Vector3(0, 28, 0), Vector3(0, 37, 0), 7.0, 7.0, 10, Color.WHITE)
	kit.tube("wall_white", Vector3(0, 32, 0), Vector3(0, 33, 0), 7.15, 7.15, 10, Color.WHITE)
	kit.tube("roof_dark", Vector3(0, 37, 0), Vector3(0, 43, 0), 7.6, 0.6, 10, Color.WHITE)
	kit.tube("roof_dark", Vector3(0, 43, 0), Vector3(0, 48, 0), 0.6, 0.05, 6, Color.WHITE)
	return kit


## The village church with its tall tower and needle spire, nave towards +x.
static func church() -> MeshKit:
	var kit := MeshKit.new()
	kit.box("stone", Vector3(0, 15, 0), Vector3(10.5, 31, 10.5), Color.WHITE)
	kit.box("stone", Vector3(0, 30.6, 0), Vector3(11.8, 0.9, 11.8), Color.WHITE)
	kit.box("stone", Vector3(0, 33.5, 0), Vector3(8.6, 6, 8.6), Color.WHITE)
	for i in 8:
		var a := TAU * i / 8 + PI / 8
		var c := TAU * (i + 1) / 8 + PI / 8
		kit.tri("slate", Vector3(cos(c) * 5.2, 36, sin(c) * 5.2), Vector3(0, 62, 0), Vector3(cos(a) * 5.2, 36, sin(a) * 5.2), Color.WHITE)
	for sx: float in [-1.0, 1.0]:
		for sz: float in [-1.0, 1.0]:
			kit.tube("slate", Vector3(sx * 4.6, 31, sz * 4.6), Vector3(sx * 4.6, 39, sz * 4.6), 0.9, 0.05, 6, Color.WHITE)
	_roofed(kit, Vector3(20, 0, 0), 30, 15, 14, 9, 0.0, "stone", "slate")
	for z: float in [-7.56, 7.56]:
		for i in 5:
			var x := 9.0 + i * 5.5
			kit.box("window", Vector3(x, 7.0, z), Vector3(1.7, 6.0, 0.1), Color.WHITE)
			kit.tri("window", Vector3(x - 0.85, 10.0, z), Vector3(x, 12.0, z), Vector3(x + 0.85, 10.0, z), Color.WHITE)
	for i in 6:
		for z: float in [-8.1, 8.1]:
			kit.box("stone", Vector3(6.3 + i * 5.5, 5.0, z), Vector3(0.9, 10.5, 1.4), Color.WHITE)
	for sx: float in [-5.5, 5.5]:
		for sz: float in [-5.5, 5.5]:
			kit.box("stone", Vector3(sx, 9.0, sz), Vector3(1.5, 19.0, 1.5), Color.WHITE)
	# Belfry louvres, clock faces and string courses up the tower.
	for turn in 4:
		var b := Basis(Vector3.UP, PI / 2 * turn)
		for x: float in [-1.6, 1.6]:
			kit.box("window", b * Vector3(x, 33.6, 4.36), Vector3(1.7, 4.2, 0.1), Color.WHITE, b)
		var face: Vector3 = b * Vector3(0, 25.5, 5.32)
		for i in 10:
			var a := TAU * i / 10
			var c := TAU * (i + 1) / 10
			kit.tri("frame", face, face + b * Vector3(cos(c), sin(c), 0) * 2.0, face + b * Vector3(cos(a), sin(a), 0) * 2.0, Color.WHITE)
		kit.box("window", face + b * Vector3(0, 0.7, 0.06), Vector3(0.25, 1.4, 0.05), Color.WHITE, b)
		kit.box("window", face + b * Vector3(0.45, 0, 0.06), Vector3(0.9, 0.25, 0.05), Color.WHITE, b)
		for y: float in [11.0, 20.0]:
			kit.box("frame", b * Vector3(0, y, 5.3), Vector3(10.7, 0.5, 0.2), Color.WHITE, b)
	kit.box("door", Vector3(-5.34, 3.0, 0), Vector3(0.1, 6.0, 3.4), Color.WHITE)
	for turn: float in [0.0, PI / 2, PI, PI * 1.5]:
		var b := Basis(Vector3.UP, turn)
		kit.box("window", b * Vector3(0, 33.5, 4.36), Vector3(2.2, 3.6, 0.1), Color.WHITE, b)
		kit.box("window", b * Vector3(0, 20.0, 5.3), Vector3(1.5, 4.5, 0.1), Color.WHITE, b)
		kit.box("frame", b * Vector3(0, 27.0, 5.34), Vector3(3.0, 3.0, 0.1), Color.WHITE, b)
		kit.box("window", b * Vector3(0, 27.0, 5.4), Vector3(2.4, 2.4, 0.1), Color.WHITE, b)
	return kit
