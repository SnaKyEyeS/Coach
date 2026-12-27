extends RefCounted
## The things to arrive at on the climb. Each faces +z (towards the lane when
## turned) and stands on y = 0. Surface names are materials.


static func _log(kit: MeshKit, mat: String, a: Vector3, b: Vector3, r: float, end := "pale") -> void:
	kit.tube(mat, a, b, r, r, 8, Color.WHITE)
	var axis := (b - a).normalized()
	var u := axis.cross(Vector3.UP if absf(axis.y) < 0.9 else Vector3.RIGHT).normalized()
	var v := axis.cross(u)
	for p: Array in [[a, -axis], [b, axis]]:
		var c := kit.vertex(end, p[0], p[1], Color.WHITE)
		for k in 9:
			var t := TAU * k / 8
			kit.vertex(end, p[0] + (u * cos(t) + v * sin(t)) * r, p[1], Color.WHITE)
		for k in 8:
			kit.index(end, c, c + 1 + k, c + 2 + k)


## A gable roof over a box of half width `w`, half depth `d`, eaves at `h`.
static func _roof(kit: MeshKit, mat: String, w: float, d: float, h: float, rise: float) -> void:
	var ridge_a := Vector3(-w - 0.4, h + rise, 0)
	var ridge_b := Vector3(w + 0.4, h + rise, 0)
	for side: float in [-1.0, 1.0]:
		var a := Vector3(-w - 0.4, h - 0.15, side * (d + 0.6))
		var b := Vector3(w + 0.4, h - 0.15, side * (d + 0.6))
		if side > 0.0:
			kit.quad(mat, ridge_a, ridge_b, b, a, Color.WHITE)
		else:
			kit.quad(mat, ridge_b, ridge_a, a, b, Color.WHITE)
	for x: float in [-w, w]:
		kit.tri("timber", Vector3(x, h, -d), Vector3(x, h + rise * 0.95, 0), Vector3(x, h, d), Color.WHITE)


static func build(kind: String) -> MeshKit:
	var rng := RandomNumberGenerator.new()
	rng.seed = hash(kind)
	var kit := MeshKit.new()
	match kind:
		"trough":
			_log(kit, "timber", Vector3(-1.3, 0.55, 0), Vector3(1.3, 0.55, 0), 0.36)
			kit.box("water", Vector3(0, 0.9, 0), Vector3(2.2, 0.04, 0.36), Color.WHITE)
			for x: float in [-0.9, 0.9]:
				kit.box("timber", Vector3(x, 0.15, 0), Vector3(0.3, 0.5, 0.8), Color.WHITE)
			kit.box("timber", Vector3(-1.55, 0.8, 0), Vector3(0.22, 1.7, 0.22), Color.WHITE)
			_log(kit, "timber", Vector3(-1.55, 1.45, 0), Vector3(-0.85, 1.3, 0), 0.07)
			kit.box("water", Vector3(-0.83, 1.1, 0), Vector3(0.05, 0.38, 0.05), Color.WHITE)
		"logs":
			for row in 4:
				for i in 7 - row:
					var x := (i - (6 - row) * 0.5) * 0.52
					_log(kit, "timber", Vector3(x, 0.27 + row * 0.43, -1.6 + rng.randf() * 0.2),
						Vector3(x, 0.27 + row * 0.43, 1.6 - rng.randf() * 0.2), 0.25)
		"sign":
			kit.box("timber", Vector3(0, 1.15, 0), Vector3(0.14, 2.3, 0.14), Color.WHITE)
			for e: Array in [[2.15, 1.0], [1.82, -1.0]]:
				var y: float = e[0]
				var to: float = e[1]
				kit.box("sign", Vector3(to * 0.45, y, 0.09), Vector3(0.9, 0.26, 0.05), Color.WHITE)
				for z: float in [0.116, 0.064]:
					kit.tri("sign", Vector3(to * 0.9, y - 0.13, z), Vector3(to * 1.14, y, z), Vector3(to * 0.9, y + 0.13, z), Color.WHITE)
				kit.box("timber", Vector3(to * 0.45, y, 0.12), Vector3(0.6, 0.05, 0.02), Color.WHITE)
		"cross":
			kit.box("timber", Vector3(0, 1.4, 0), Vector3(0.2, 2.8, 0.2), Color.WHITE)
			kit.box("timber", Vector3(0, 2.05, 0), Vector3(1.3, 0.18, 0.18), Color.WHITE)
			for side: float in [-1.0, 1.0]:
				kit.box("shingle", Vector3(side * 0.45, 2.78, 0), Vector3(1.15, 0.1, 0.55), Color.WHITE,
					Basis(Vector3.BACK, -side * 0.65))
			for i in 9:
				kit.blob("stone", Vector3(rng.randf_range(-0.6, 0.6), 0.1 + (0.22 if i > 5 else 0.0), rng.randf_range(-0.4, 0.4)),
					Vector3(0.3, 0.22, 0.3), 1, 0.2, rng, 0.0)
			for i in 14:
				kit.blob("red" if i % 3 else "sign", Vector3(rng.randf_range(-0.6, 0.6), 0.32, rng.randf_range(0.25, 0.55)),
					Vector3.ONE * 0.08, 0, 0.1, rng, 0.0)
		"bridge":
			# Handrails across the torrent; the lane itself is the deck.
			for x: float in [-1.75, 1.75]:
				for z: float in [-3.6, -1.2, 1.2, 3.6]:
					_log(kit, "timber", Vector3(x, -0.6, z), Vector3(x, 1.05, z), 0.1)
				_log(kit, "timber", Vector3(x, 1.0, -3.9), Vector3(x, 1.0, 3.9), 0.09)
				_log(kit, "timber", Vector3(x, 0.55, -3.7), Vector3(x, 0.55, 3.7), 0.06)
				_log(kit, "timber", Vector3(x * 0.95, 0.0, -3.7), Vector3(x * 0.95, 0.0, 3.7), 0.14)
		"barn":
			kit.box("stone", Vector3(0, 0.3, 0), Vector3(7.2, 1.0, 5.2), Color.WHITE)
			for i in 11:
				var y := 0.9 + i * 0.27
				for z: float in [-2.5, 2.5]:
					_log(kit, "timber", Vector3(-3.7, y, z), Vector3(3.7, y, z), 0.15)
				for x: float in [-3.45, 3.45]:
					_log(kit, "timber", Vector3(x, y + 0.13, -2.75), Vector3(x, y + 0.13, 2.75), 0.15)
			kit.box("dark", Vector3(0.9, 1.75, 2.62), Vector3(1.7, 2.1, 0.1), Color.WHITE)
			kit.box("dark", Vector3(-1.9, 2.5, 2.62), Vector3(0.7, 0.6, 0.1), Color.WHITE)
			_roof(kit, "shingle", 3.7, 2.7, 3.75, 1.7)
		"bench":
			for x: float in [-0.75, 0.75]:
				kit.box("stone", Vector3(x, 0.22, 0), Vector3(0.22, 0.5, 0.45), Color.WHITE)
				kit.box("timber", Vector3(x, 0.75, -0.26), Vector3(0.1, 0.75, 0.1), Color.WHITE)
			kit.box("pale", Vector3(0, 0.52, 0), Vector3(2.0, 0.1, 0.5), Color.WHITE)
			kit.box("pale", Vector3(0, 0.98, -0.28), Vector3(2.0, 0.24, 0.08), Color.WHITE)
		"hut":
			kit.box("stone", Vector3(0, 1.45, 0), Vector3(6.8, 3.0, 5.0), Color.WHITE)
			kit.box("dark", Vector3(-1.4, 1.1, 2.54), Vector3(1.1, 2.1, 0.08), Color.WHITE)
			for x: float in [0.7, 2.3]:
				kit.box("dark", Vector3(x, 1.7, 2.54), Vector3(0.8, 0.9, 0.08), Color.WHITE)
				for side: float in [-1.0, 1.0]:
					kit.box("red", Vector3(x + side * 0.6, 1.7, 2.56), Vector3(0.36, 1.0, 0.08), Color.WHITE)
			_roof(kit, "shingle", 3.4, 2.5, 2.95, 1.6)
			kit.box("stone", Vector3(2.2, 4.4, 0), Vector3(0.7, 1.4, 0.7), Color.WHITE)
			kit.box("timber", Vector3(-4.6, 2.6, 1.5), Vector3(0.12, 5.2, 0.12), Color.WHITE)
			kit.box("red", Vector3(-3.85, 4.75, 1.5), Vector3(1.4, 0.8, 0.06), Color.WHITE)
		"church":
			# Whitewash and a needle spire: the thing the way down aims at.
			kit.box("white", Vector3(0, 4.0, -5.0), Vector3(9.0, 8.0, 15.0), Color.WHITE)
			for side: float in [-1.0, 1.0]:
				kit.box("red", Vector3(side * 2.5, 9.6, -5.0), Vector3(6.4, 0.35, 16.0), Color.WHITE,
					Basis(Vector3.FORWARD, side * 0.66))
				for z: float in [-9.0, -5.0, -1.0]:
					kit.box("dark", Vector3(side * 4.52, 4.2, z), Vector3(0.1, 3.2, 1.3), Color.WHITE)
			kit.box("white", Vector3(0, 11.0, 4.4), Vector3(5.2, 22.0, 5.2), Color.WHITE)
			for z: float in [1.75, 7.05]:
				kit.box("dark", Vector3(0, 18.5, z), Vector3(1.5, 3.0, 0.1), Color.WHITE)
			var tip := Vector3(0, 40.0, 4.4)
			var eaves := [Vector3(-3.0, 22.0, 1.4), Vector3(3.0, 22.0, 1.4), Vector3(3.0, 22.0, 7.4), Vector3(-3.0, 22.0, 7.4)]
			for i in 4:
				kit.tri("red", eaves[i], eaves[(i + 1) % 4], tip, Color.WHITE)
				kit.tri("red", eaves[(i + 1) % 4], eaves[i], tip, Color.WHITE)
		"chalet":
			kit.box("white", Vector3(0, 1.4, 0), Vector3(8.0, 2.8, 6.0), Color.WHITE)
			kit.box("timber", Vector3(0, 3.9, 0), Vector3(8.0, 2.2, 6.0), Color.WHITE)
			for x: float in [-2.2, 0.0, 2.2]:
				kit.box("dark", Vector3(x, 3.9, 3.02), Vector3(0.9, 1.0, 0.08), Color.WHITE)
			_roof(kit, "shingle", 4.0, 3.0, 5.0, 2.2)
		"cairn":
			var y := 0.0
			for i in 6:
				var r := 0.62 - i * 0.085
				kit.blob("stone", Vector3(rng.randf_range(-0.08, 0.08), y + r * 0.45, rng.randf_range(-0.08, 0.08)),
					Vector3(r, r * 0.55, r * 0.9), 1, 0.16, rng, 0.0)
				y += r * 0.9
		"cow":
			kit.blob("hide", Vector3(0, 1.0, 0), Vector3(1.15, 0.66, 0.6), 2, 0.05, rng, 0.0)
			kit.blob("white", Vector3(0.1, 1.02, 0), Vector3(0.5, 0.67, 0.61), 2, 0.12, rng, 0.0)
			kit.blob("hide", Vector3(1.25, 1.02, 0.1), Vector3(0.42, 0.34, 0.3), 1, 0.05, rng, 0.0)
			kit.blob("pale", Vector3(1.6, 0.88, 0.12), Vector3(0.2, 0.18, 0.2), 1, 0.05, rng, 0.0)
			for side: float in [-1.0, 1.0]:
				kit.tube("pale", Vector3(1.2, 1.3, side * 0.18), Vector3(1.28, 1.52, side * 0.34), 0.05, 0.02, 4, Color.WHITE)
				for x: float in [-0.7, 0.7]:
					kit.tube("hide", Vector3(x, 0.7, side * 0.32), Vector3(x, 0.0, side * 0.32), 0.14, 0.09, 6, Color.WHITE)
			kit.tube("hide", Vector3(-1.1, 1.3, 0), Vector3(-1.35, 0.4, 0), 0.05, 0.03, 4, Color.WHITE)
		"marmot":
			kit.blob("stone", Vector3(0, 0.3, 0), Vector3(1.1, 0.6, 0.9), 2, 0.14, rng, 0.0)
			kit.blob("fur", Vector3(0, 1.08, 0), Vector3(0.2, 0.34, 0.2), 2, 0.04, rng, 0.0)
			kit.blob("fur", Vector3(0, 1.48, 0.03), Vector3(0.14, 0.14, 0.15), 2, 0.04, rng, 0.0)
			kit.blob("pale", Vector3(0, 1.04, 0.13), Vector3(0.11, 0.22, 0.09), 1, 0.04, rng, 0.0)
	return kit
