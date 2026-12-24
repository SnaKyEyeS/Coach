extends RefCounted
## What the climb out passes, so that nine kilometres of wall are not one: a
## fallen block, needles standing off the edge, an arch over the road and a
## gate of two blocks near the top. Where each stands is the route's: its
## landmarks, by name.

const Land := preload("land.gd")
const Landmarks := preload("landmarks.gd")
const Terrain := preload("terrain.gd")


static func build(root: Node3D, land: Land, mat: Material) -> void:
	for piece: Array in pieces(land):
		Landmarks._instance(root, Terrain._mesh(piece[0], piece[1], piece[2], PackedVector2Array(), piece[3]), mat, "climb")


## [vertices, normals, colours, indices] per thing. For tools/check_ground.gd,
## which takes anything over the road for a fault, `solid` leaves out what
## passes safely overhead.
static func pieces(land: Land, solid := false) -> Array:
	var rng := RandomNumberGenerator.new()
	rng.seed = 97
	var out: Array = []
	for mark: Dictionary in land.route.data.get("landmarks", []):
		var s := float(mark.at_m)
		var p := land.route.point(s)
		var right := land.route.right(s)
		# Towards the air: where the ground lies lower.
		var side := 1.0
		var a := p + right * 14.0
		var b := p - right * 14.0
		if land.height(a.x, a.z) > land.height(b.x, b.z):
			side = -1.0
		var parts: Array = []
		var leaves: Array = []
		match String(mark.name):
			"The fallen block":
				parts.append(_boulder(p + right * side * 8.5, p.y, 3.6, 5.5, rng))
				parts.append(_boulder(p + right * side * 7.0 + land.route.forward(s) * 7.0, p.y, 1.6, 2.0, rng))
			"The needles", "Second needles":
				for i in 5:
					var at := p + right * side * rng.randf_range(12.0, 24.0) + land.route.forward(s) * (i * 9.0 - 14.0)
					var top := p.y + rng.randf_range(4.0, 15.0)
					var r := rng.randf_range(1.4, 2.6)
					parts.append(Landmarks.tower(Vector2(at.x, at.z), [[top, r * 0.6], [top - 0.5, r * 1.2],
						[top - 1.8, r], [top - 2.2, r * 0.55], [top - 9.0, r * 0.9], [top - 14.0, r * 0.75],
						[p.y - 6.0, r * 1.2], [p.y - 45.0, r * 3.0]], 8, 4000 + i, 0.32, r * 0.25))
			"The arch":
				var arch := _arch(p, right, land.route.forward(s), rng)
				parts.append(_low(arch, p.y + 4.5) if solid else arch)
			"Lone butte":
				# Close enough to ride under, on the side away from the wall.
				for e: Array in [[62.0, 32.0, 17.0, 0.0], [44.0, 10.0, 6.0, 38.0], [88.0, 14.0, 5.0, -34.0]]:
					var at: Vector3 = p + right * -side * float(e[0]) + land.route.forward(s) * float(e[3])
					var y := land.height(at.x, at.z)
					var tall: float = e[1]
					var r: float = e[2]
					parts.append(Landmarks.tower(Vector2(at.x, at.z), [[y + tall, r * 0.55], [y + tall * 0.93, r * 0.8],
						[y + tall * 0.6, r * 0.72], [y + tall * 0.55, r * 0.95], [y + tall * 0.3, r], [y + tall * 0.22, r * 1.35],
						[y - 1.0, r * 2.1]], 13, 4100 + parts.size(), 0.28, r * 0.12))
			"Toadstools":
				# Hard caps on soft stems, standing about the flat.
				for i in 11:
					var off := rng.randf_range(9.0, 38.0) * (1.0 if i % 3 == 0 else -1.0)
					var at := p + right * off + land.route.forward(s) * (i * 13.0 - 60.0 + rng.randf_range(-5.0, 5.0))
					var y := land.height(at.x, at.z)
					var tall := rng.randf_range(3.0, 9.0)
					var r := tall * rng.randf_range(0.28, 0.4)
					parts.append(Landmarks.tower(Vector2(at.x, at.z), [[y + tall, r * 0.6], [y + tall * 0.9, r * 1.15],
						[y + tall * 0.72, r], [y + tall * 0.66, r * 0.42], [y + tall * 0.25, r * 0.55],
						[y - 2.0, r * 1.05]], 8, 500 + i, 0.3, r * 0.15))
			"The spring", "The dry wash":
				# A seep: cottonwoods round it.
				for i in (16 if mark.name == "The spring" else 24):
					var off := rng.randf_range(8.0, 28.0) * (1.0 if i % 3 == 0 else -1.0)
					var at := p + right * off + land.route.forward(s) * rng.randf_range(-45.0, 45.0)
					var y := land.height(at.x, at.z)
					var tall := rng.randf_range(4.0, 9.0)
					var r := tall * 0.34
					parts.append(Landmarks.tower(Vector2(at.x, at.z), [[y + tall * 0.55, r * 0.1], [y - 0.3, r * 0.2]], 5, i, 0.2, 0.0))
					for c in 5:
						var off_c := Vector2(at.x, at.z) + Vector2.from_angle(c * 1.3 + rng.randf()) * r * (0.0 if c == 0 else 0.8)
						var h := tall * (1.0 if c == 0 else rng.randf_range(0.6, 0.85))
						leaves.append(Landmarks._crown(off_c, y + h, r * (0.75 if c == 0 else 0.52), 600 + i * 6 + c))
			"The gate":
				parts.append(_boulder(p + right * 7.2, p.y, 3.4, 11.0, rng))
				parts.append(_boulder(p - right * 7.2, p.y, 3.2, 8.0, rng))
			"Talus fan":
				# Broken rock spilt off the wall as far as the verge.
				for i in 60:
					var along := rng.randf_range(-1.0, 1.0)
					var at := land.route.point(s + along * 24.0)
					var off := rng.randf_range(4.8, 5.5 + 9.0 * (1.0 - absf(along)))
					var q := at - land.route.right(s + along * 24.0) * side * off
					var r := rng.randf_range(0.4, 1.7)
					var y := clampf(land.height(q.x, q.z), at.y - 0.5, at.y + (off - 4.5) * 0.7)
					parts.append(_boulder(q, y, r, r * 1.2, rng))
		if parts:
			out.append(_piece(parts))
		if leaves:
			out.append(_piece(leaves, Color(0.0, 0.0, 0.0, 0.25)))
	return out


static func _piece(parts: Array, colour := Color(0.0, 0.3, 0.0)) -> Array:
	var v := PackedVector3Array()
	var idx := PackedInt32Array()
	for part: Array in parts:
		var first := v.size()
		v.append_array(part[0])
		for i: int in part[1]:
			idx.append(first + i)
	var nor := PackedVector3Array()
	nor.resize(v.size())
	nor.fill(Vector3.UP)
	var col := PackedColorArray()
	col.resize(v.size())
	col.fill(colour)
	return [v, nor, col, idx]


## What is painted on the wall itself, by the landmark of the same name.
const PAINTED := {"Varnish wall": 1, "The alcove": 2, "Talus fan": 3, "The white band": 4,
		"Hanging garden": 5, "Black streaks": 1}


## The painted places for rock.gdshader: the road at their middle and its climb
## per metre, which kind each is, and the way the road heads there in plan.
static func paintings(land: Land) -> Array:
	var at := PackedVector4Array()
	var kind := PackedInt32Array()
	var heading := PackedVector2Array()
	for mark: Dictionary in land.route.data.get("landmarks", []):
		if PAINTED.has(mark.name):
			var p := land.route.point(mark.at_m)
			var on := land.route.point(mark.at_m + 20.0) - land.route.point(mark.at_m - 20.0)
			var flat := Vector2(on.x, on.z)
			at.append(Vector4(p.x, p.y, p.z, on.y / flat.length()))
			kind.append(PAINTED[mark.name])
			heading.append(flat.normalized())
	return [at, kind, heading]


## The triangles of a part that reach below `height`.
static func _low(part: Array, height: float) -> Array:
	var v: PackedVector3Array = part[0]
	var idx: PackedInt32Array = part[1]
	var keep := PackedInt32Array()
	for t in range(0, idx.size(), 3):
		if minf(v[idx[t]].y, minf(v[idx[t + 1]].y, v[idx[t + 2]].y)) < height:
			keep.append_array([idx[t], idx[t + 1], idx[t + 2]])
	return [v, keep]


static func _boulder(at: Vector3, floor_y: float, r: float, tall: float, rng: RandomNumberGenerator) -> Array:
	return Landmarks.tower(Vector2(at.x, at.z), [[floor_y + tall, r * 0.55], [floor_y + tall * 0.82, r * 0.95],
		[floor_y + tall * 0.45, r * 0.85], [floor_y + tall * 0.18, r * 1.1], [floor_y - 6.0, r * 1.2]],
		7, rng.randi() % 1000, 0.35, r * 0.2)


## A band of rock from one side of the road to the other, thick at its feet.
static func _arch(p: Vector3, right: Vector3, forward: Vector3, rng: RandomNumberGenerator) -> Array:
	var v := PackedVector3Array()
	var idx := PackedInt32Array()
	const STEPS := 18
	const RING := 6
	for i in STEPS + 1:
		var t := PI * i / STEPS
		var thick := 1.5 + 2.2 * absf(cos(t))
		var centre := p + right * cos(t) * 10.5 + Vector3.UP * (sin(t) * 10.0 - (6.0 if i == 0 or i == STEPS else 0.0))
		var out := (right * cos(t) + Vector3.UP * sin(t)).normalized()
		for k in RING:
			var u := TAU * k / RING
			var jag := rng.randf_range(0.75, 1.25)
			v.append(centre + out * cos(u) * thick * jag + forward * sin(u) * (thick + 0.6) * jag)
	for i in STEPS:
		for k in RING:
			var a := i * RING + k
			var b := i * RING + (k + 1) % RING
			idx.append_array([a, a + RING, b + RING, a, b + RING, b])
	return [v, idx]
