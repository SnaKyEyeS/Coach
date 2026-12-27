class_name Buildings
extends RefCounted
## The few things people built: a hamlet, farms and a church tower, placed from
## the route file.


## `material` maps a part name (wall_white, wall_brick, roof_red, roof_slate,
## window, window_dark, frame, wood_dark) to the world's Material for it.
static func build(parent: Node3D, land: Landscape, material: Callable) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 42
	for place: Dictionary in land.route.data.get("places", []):
		var at: Vector3
		var yaw := 0.0
		# Entries of other kinds are a world's own set pieces.
		if not place.has("pos") and not place.has("offset"):
			continue
		if place.has("pos"):
			at = Vector3(place.pos[0], 0, place.pos[1])
		else:
			var s: float = place.at
			var right := land.route.right(s) * float(place.side)
			at = land.route.point(s) + right * float(place.offset)
			yaw = atan2(-right.x, -right.z)
		var kit := MeshKit.new()
		var spots: Array = []  # [local position, width, depth, wall height, yaw, walls, roof]
		match place.kind:
			"hamlet":
				for i in 5:
					spots.append([Vector3(-30 + i * 15 + rng.randf_range(-3, 3), 0, rng.randf_range(-9, 9)),
						rng.randf_range(7, 10), rng.randf_range(5.5, 6.5), rng.randf_range(2.8, 4.2),
						rng.randf_range(-0.4, 0.4), "wall_white" if i % 2 == 0 else "wall_brick", "roof_red" if i != 2 else "roof_slate"])
			"farm", "farm_far":
				spots = [[Vector3(0, 0, -6), 16, 7, 3.4, 0.0, "wall_white", "roof_red"],
					[Vector3(-12, 0, 6), 14, 8, 4.0, PI / 2, "wall_brick", "roof_slate"],
					[Vector3(12, 0, 6), 10, 6, 3.0, PI / 2, "wall_brick", "roof_red"]]
			"church":
				_church(kit)
				spots = [[Vector3(22, 0, 4), 9, 6, 3.6, 0.2, "wall_brick", "roof_red"],
					[Vector3(-20, 0, 10), 8, 6, 3.2, -0.5, "wall_white", "roof_red"],
					[Vector3(6, 0, 20), 10, 6, 3.2, 1.3, "wall_brick", "roof_slate"]]
		var base := land.height(at.x, at.z)
		for spot: Array in spots:
			var local: Vector3 = spot[0]
			var world := at + Basis(Vector3.UP, yaw) * local
			local.y = land.height(world.x, world.z) - base - 0.2
			_house(kit, local, spot[1], spot[2], spot[3], spot[4], spot[5], spot[6], rng)
		var mi := MeshInstance3D.new()
		mi.mesh = kit.build(material)
		mi.position = Vector3(at.x, base, at.z)
		mi.rotation.y = yaw
		parent.add_child(mi)


static func _house(kit: MeshKit, o: Vector3, w: float, d: float, h: float, yaw: float,
		wall: String, roof: String, rng: RandomNumberGenerator) -> void:
	var b := Basis(Vector3.UP, yaw)
	var p := func(x: float, y: float, z: float) -> Vector3: return o + b * Vector3(x, y, z)
	kit.box(wall, p.call(0, h * 0.5 - 0.4, 0), Vector3(w, h + 0.8, d), Color.WHITE, b)
	var ridge := h + d * 0.48
	var ex := w * 0.5 + 0.3
	var ez := d * 0.5 + 0.45
	kit.quad(roof, p.call(-ex, ridge, 0), p.call(ex, ridge, 0), p.call(ex, h - 0.1, ez), p.call(-ex, h - 0.1, ez), Color.WHITE)
	kit.quad(roof, p.call(ex, ridge, 0), p.call(-ex, ridge, 0), p.call(-ex, h - 0.1, -ez), p.call(ex, h - 0.1, -ez), Color(0.85, 0.85, 0.85))
	for x in [-w * 0.5, w * 0.5]:
		kit.tri(wall, p.call(x, h, d * 0.5), p.call(x, ridge - 0.12, 0), p.call(x, h, -d * 0.5), Color.WHITE)
	kit.box("wall_brick", p.call(w * 0.3, ridge, 0), Vector3(0.55, 1.2, 0.55), Color(0.8, 0.8, 0.8), b)
	for face in [1.0, -1.0]:
		var count := int(w / 2.4)
		for i in count:
			var x := (i + 0.5) * w / count - w * 0.5
			var z: float = face * (d * 0.5 + 0.02)
			var pane := "window" if rng.randf() < 0.7 else "window_dark"
			if i == count / 2 and face > 0:
				kit.box("wood_dark", p.call(x, 1.0, z), Vector3(1.0, 2.0, 0.08), Color.WHITE, b)
				continue
			kit.box("frame", p.call(x, 1.55, z), Vector3(0.95, 1.15, 0.06), Color.WHITE, b)
			kit.box(pane, p.call(x, 1.55, z + face * 0.02), Vector3(0.74, 0.94, 0.06), Color.WHITE, b)


static func _church(kit: MeshKit) -> void:
	kit.box("wall_brick", Vector3(0, 10, 0), Vector3(6.5, 22, 6.5), Color.WHITE)
	# Spire: a slim eight-sided cone.
	for i in 8:
		var a := TAU * i / 8
		var c := TAU * (i + 1) / 8
		kit.tri("roof_slate", Vector3(cos(c) * 4.4, 21, sin(c) * 4.4), Vector3(0, 40, 0),
			Vector3(cos(a) * 4.4, 21, sin(a) * 4.4), Color.WHITE)
	kit.tube("wood_dark", Vector3(0, 39, 0), Vector3(0, 42, 0), 0.12, 0.08, 4, Color.WHITE)
	kit.box("wall_brick", Vector3(10, 4, 0), Vector3(16, 10, 9), Color(0.95, 0.95, 0.95))
	kit.quad("roof_slate", Vector3(2, 14, 0), Vector3(18.5, 14, 0), Vector3(18.5, 8.8, 5), Vector3(2, 8.8, 5), Color.WHITE)
	kit.quad("roof_slate", Vector3(18.5, 14, 0), Vector3(2, 14, 0), Vector3(2, 8.8, -5), Vector3(18.5, 8.8, -5), Color(0.85, 0.85, 0.85))
	kit.tri("wall_brick", Vector3(18, 9, 4.5), Vector3(18, 13.8, 0), Vector3(18, 9, -4.5), Color.WHITE)
	for z in [-3.3, 3.3]:
		kit.box("window", Vector3(0, 17, z), Vector3(1.4, 3.0, 0.1), Color.WHITE)
