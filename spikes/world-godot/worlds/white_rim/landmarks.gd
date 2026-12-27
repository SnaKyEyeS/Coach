extends RefCounted
## What stands apart from the loft of the land: buttes and needles of the same
## layers, and the snow mountains on the horizon.

const Land := preload("land.gd")
const Shelf := preload("shelf.gd")
const Climb := preload("climb.gd")


## A solid of revolution with a ragged outline: rings of [y, radius].
static func tower(centre: Vector2, rings: Array, sides: int, seed_: int, ragged: float, cap := 1.0) -> Array:
	var v := PackedVector3Array()
	var idx := PackedInt32Array()
	var wide := PackedFloat32Array()
	for i in sides:
		wide.append(1.0 + (Land.hash2(i, seed_) - 0.5) * 2.0 * ragged)
	for j in rings.size():
		var y: float = rings[j][0]
		var r: float = rings[j][1]
		for i in sides + 1:
			var a := TAU * i / sides
			var k := wide[i % sides] * (1.0 + (Land.hash2(i % sides, seed_ + 1 + floori(y / 90.0)) - 0.5) * ragged)
			v.append(Vector3(centre.x + cos(a) * r * k, y, centre.y + sin(a) * r * k))
	for j in rings.size() - 1:
		for i in sides:
			var a := j * (sides + 1) + i
			var b := a + sides + 1
			idx.append_array([a, b, b + 1, a, b + 1, a + 1])
	# The top.
	var top: float = rings[0][0]
	var c := v.size()
	v.append(Vector3(centre.x, top + cap, centre.y))
	for i in sides:
		idx.append_array([c, i, i + 1])
	return [v, idx]


static func mesh_of(parts: Array, colour := Color(0.5, 0.0, 0.0)) -> ArrayMesh:
	var v := PackedVector3Array()
	var idx := PackedInt32Array()
	for p: Array in parts:
		var first := v.size()
		v.append_array(p[0])
		for i: int in p[1]:
			idx.append(first + i)
	var nor := PackedVector3Array()
	nor.resize(v.size())
	nor.fill(Vector3.UP)
	var col := PackedColorArray()
	col.resize(v.size())
	col.fill(colour)
	return Terrain._mesh(v, nor, col, PackedVector2Array(), idx)


## A butte with the canyon's layers, `top` its summit, `r` the radius of its
## crown, standing on a floor at `floor_y`.
static func butte(at: Vector2, top: float, r: float, floor_y: float, seed_: int) -> Array:
	var rings: Array = [[top, r * 0.82]]
	for e: Array in [[316.0, 0.9], [312.0, 1.0], [292.0, 1.02], [290.0, 1.1], [188.0, 1.18], [182.0, 1.3]]:
		if e[0] < top - 1.0:
			rings.append([e[0], r * e[1]])
	for e: Array in [[160.0, 45.0], [112.0, 110.0], [108.0, 130.0], [70.0, 190.0], [66.0, 198.0], [30.0, 232.0],
			[28.0, 243.0], [12.0, 262.0], [0.0, 300.0], [-12.0, 304.0], [-60.0, 330.0], [-150.0, 470.0],
			[-290.0, 620.0]]:
		if e[0] > floor_y - 1.0 and e[0] < top - 1.0:
			rings.append([e[0], r * 1.3 + e[1] * 0.85])
	return tower(at, rings, 40, seed_, 0.2)


## A block of red rock left standing on a lower floor.
static func butte_fin(at: Vector2, top: float, r: float, floor_y: float, seed_: int) -> Array:
	var high := top - floor_y
	return tower(at, [[top, r * 0.8], [top - high * 0.12, r], [top - high * 0.55, r * 1.05],
		[floor_y + high * 0.2, r * 1.35], [floor_y - 4.0, r * 2.1]], 11, seed_, 0.3)


## A needle of the red columns with its pale hat.
static func needle(at: Vector2, top: float, r: float, floor_y: float, seed_: int) -> Array:
	var rings: Array = [[top, r * 1.1], [top - 1.0, r * 1.5], [top - 6.0, r * 1.45], [top - 7.0, r * 0.75],
		[top - 14.0, r * 0.9]]
	var y := top - 30.0
	var k := 1.0
	while y > floor_y + 26.0:
		var wide := r * (k + Land.hash2(floori(y), seed_) * 0.7 - 0.15)
		rings.append([y, wide])
		# A ledge, then straight down.
		rings.append([y - 9.0, wide * 1.04])
		y -= 11.0 + Land.hash2(floori(y), seed_ + 3) * 9.0
		k += 0.11
	rings.append([floor_y + 22.0, r * (k + 0.5)])
	rings.append([floor_y - 4.0, r * (k + 3.5)])
	return tower(at, rings, 8, seed_, 0.3)


## A dome of the pale rock standing on the mesa: beds that step back to a
## rounded head.
static func dome(at: Vector2, high: float, r: float, seed_: int) -> Array:
	var rings: Array = [[Land.TOP + high, r * 0.18]]
	var tiers := 5
	for k in range(tiers, 0, -1):
		var t := float(k) / tiers
		var y := Land.TOP + high * (t - 0.5 / tiers)
		var w := r * sqrt(maxf(1.0 - t * t * 0.86, 0.0))
		rings.append([y, w * 0.9])
		rings.append([y - high / tiers * 0.45, w * 1.08])
	rings.append([Land.TOP - 2.0, r * 1.15])
	return tower(at, rings, 18, seed_, 0.24)


const GROVE := 700.0  ## m: a piece of ground whose trees are one mesh
const GROVE_SEEN := 1600.0  ## m from a piece's middle


static func _instance(root: Node3D, mesh: Mesh, mat: Material, name: String) -> MeshInstance3D:
	var mi := MeshInstance3D.new()
	mi.mesh = mesh
	mi.material_override = mat
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	mi.set_meta("kind", name)
	root.add_child(mi)
	return mi


static func build(root: Node3D, land: Land, rock: Material, cliff: Material, shelf: Material, far: Material,
		water: Material) -> void:
	# [x, z, summit, crown radius]: the island in the sky's outliers, out in
	# the basin and beyond the river.
	var seed_ := 3
	for e: Array in [[-2600.0, 2900.0, 312.0, 150.0], [-900.0, 3300.0, 296.0, 90.0], [700.0, 2850.0, 250.0, 60.0],
			[1900.0, 3400.0, 330.0, 210.0], [3300.0, 2500.0, 300.0, 120.0], [4400.0, 1700.0, 318.0, 260.0],
			[-4200.0, 2100.0, 322.0, 240.0], [200.0, 4200.0, 312.0, 130.0], [2900.0, 4700.0, 320.0, 170.0],
			[-2000.0, 4600.0, 300.0, 110.0], [5600.0, 3300.0, 320.0, 300.0]]:
		seed_ += 1
		var at := Vector2(e[0], e[1])
		if at.distance_to(land.gorge.nearest(at)) < e[3] * 1.8 + 420.0:
			continue
		_instance(root, mesh_of([butte(at, e[2], e[3], -290.0, seed_)]), rock, "butte")
	# Domes along the mesa, behind the road and beyond the brink: [x, m north of
	# the rim, height, radius, how many].
	var domes: Array = []
	var near := RandomNumberGenerator.new()
	near.seed = 23
	for e: Array in [[560.0, 320.0, 30.0, 60.0, 4], [80.0, 300.0, 24.0, 45.0, 3], [-420.0, 130.0, 34.0, 55.0, 4],
			[-900.0, 90.0, 26.0, 48.0, 3], [-1600.0, 120.0, 38.0, 70.0, 4], [-2500.0, 160.0, 30.0, 80.0, 4],
			[1300.0, 110.0, 28.0, 55.0, 3], [2300.0, 200.0, 36.0, 75.0, 4], [3500.0, 150.0, 34.0, 90.0, 3]]:
		for i in int(e[4]):
			var x: float = e[0] + near.randf_range(-130.0, 130.0)
			var z: float = land.rim_z(x) - e[1] - near.randf_range(-20.0, 90.0)
			seed_ += 1
			domes.append(dome(Vector2(x, z), e[2] * near.randf_range(0.55, 1.2), e[3] * near.randf_range(0.6, 1.2), seed_))
	_instance(root, mesh_of(domes), rock, "domes")
	# Needles: in the coves below the rim, and in groups out on the floor.
	var groups := {}
	var rng := RandomNumberGenerator.new()
	rng.seed = 17
	for spot: Array in [[-610.0, 70.0, 3], [-300.0, 110.0, 5], [-10.0, 90.0, 4], [280.0, 130.0, 6], [560.0, 100.0, 3],
			[-900.0, 300.0, 6], [2250.0, 220.0, 5], [2650.0, 160.0, 4]]:
		var parts: Array = []
		for i in int(spot[2]):
			var x: float = spot[0] + rng.randf_range(-40.0, 40.0)
			var z: float = land.edge_z(x) + spot[1] + rng.randf_range(-30.0, 40.0)
			var top := rng.randf_range(-22.0, -1.0) if i % 3 != 2 else rng.randf_range(-70.0, -35.0)
			parts.append(needle(Vector2(x, z), top, rng.randf_range(5.0, 10.0), land.height(x, z) - 2.0, seed_))
			seed_ += 1
		_instance(root, mesh_of(parts), rock, "needles")
	# The red fin that stands on the gooseneck's ground.
	var fin: Array = []
	var held := land.gorge.neck
	var middle := held[held.size() / 2].lerp((held[0] + held[-1]) * 0.5, 0.5)
	for i in 4:
		var at := middle + Vector2(-58.0, 40.0) * (i - 1.5) + Vector2(rng.randf_range(-15.0, 15.0), 0)
		fin.append(butte_fin(at, rng.randf_range(-112.0, -88.0), rng.randf_range(30.0, 48.0), -150.0, seed_))
		seed_ += 1
	_instance(root, mesh_of(fin), rock, "fin")
	_river(root, land, water)
	_mountains(root, far)
	_ways(root, land)
	_berm(root, land, rock)
	Shelf.build(root, land, cliff, shelf)
	Climb.build(root, land, rock)
	_cottonwoods(root, land, rock)
	_rim_blocks(root, land, rock)


## The Green River.
static func _river(root: Node3D, land: Land, mat: Material) -> void:
	var made: Array = land.gorge.river()
	_instance(root, Terrain._mesh(made[0], made[1], made[2], made[3], made[4]), mat, "river")


## The shelves of the climb and the drop as a pale band on the fill under
## them, which grows with distance: from below, the way up is a zigzag line.
static func _ways(root: Node3D, land: Land) -> void:
	var mat := ShaderMaterial.new()
	mat.shader = load(World.root().path_join("worlds/white_rim/shaders/way.gdshader"))
	var route := land.route
	for span: Array in [land.geo.drop_s, land.geo.climb_s]:
		var s: float = span[0]
		while s < span[1]:
			var kit := MeshKit.new()
			var end := minf(s + 240.0, span[1])
			while s < end:
				var a := route.point(s)
				var b := route.point(s + 6.0)
				# The fill is on the south, the side away from the wall.
				var out := Vector3(0, 0, 4.0)
				for e: Array in [[a, b]]:
					var p: Vector3 = e[0] + out
					var q: Vector3 = e[1] + out
					var i := kit.vertex("w", p, Vector3.UP, Color.WHITE, Vector2(0, 0))
					kit.vertex("w", q, Vector3.UP, Color.WHITE, Vector2(0, 0))
					kit.vertex("w", q, Vector3.UP, Color.WHITE, Vector2(0, 1))
					kit.vertex("w", p, Vector3.UP, Color.WHITE, Vector2(0, 1))
					kit.index("w", i, i + 1, i + 2)
					kit.index("w", i, i + 2, i + 3)
				s += 6.0
			_instance(root, kit.build(func(_n: String) -> Material: return mat), mat, "ways")


## Loose blocks along the outer edge of the shelf road, in clumps.
static func _berm(root: Node3D, land: Land, mat: Material) -> void:
	var route := land.route
	var rng := RandomNumberGenerator.new()
	rng.seed = 41
	for span: Array in [land.geo.drop_s, land.geo.climb_s]:
		var s: float = span[0]
		while s < span[1]:
			var parts: Array = []
			var end := minf(s + 240.0, span[1])
			while s < end:
				s += rng.randf_range(1.0, 2.4)
				var p := route.point(s)
				# Not in the turns, and with gaps.
				if absf(route.right(s).z) < 0.85 or Land.noise1(s / 11.0, 83) < 0.42:
					continue
				var r := rng.randf_range(0.25, 0.75) * (1.0 if rng.randf() < 0.9 else 1.8)
				parts.append(tower(Vector2(p.x, p.z + 3.0 + r * 0.4), [[p.y + r * 0.9, r * 0.55],
					[p.y + r * 0.2, r], [p.y - 0.9, r * 1.15]], 6, parts.size(), 0.4, r * 0.15))
			if parts:
				_instance(root, mesh_of(parts, Color(0.0, 0.0, 0.0)), mat, "berm")


## Cottonwoods and tamarisk along the water, in groves with gaps.
static func _cottonwoods(root: Node3D, land: Land, mat: Material) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 71
	var trunks: Array = []
	var crowns: Array = [[], []]
	var s := float(land.geo.river_s[0])
	while s < float(land.geo.river_s[1]):
		s += rng.randf_range(5.0, 11.0)
		var p := land.route.point(s)
		if p.y > -265.0 or sin(s / 90.0) + sin(s / 37.0) < -0.4:
			continue
		var right := land.route.right(s)
		# Towards the water: the side where the ground is lower.
		var side := 1.0 if land.height(p.x + right.x * 24.0, p.z + right.z * 24.0) < land.height(p.x - right.x * 24.0, p.z - right.z * 24.0) else -1.0
		var size: float = [0.45, 0.7, 1.0][rng.randi_range(0, 2)]
		for k in rng.randi_range(1, 3):
			var off := rng.randf_range(14.0, 26.0) * side
			var at := Vector2(p.x + right.x * off + rng.randf_range(-3, 3), p.z + right.z * off + rng.randf_range(-3, 3))
			var y := land.height(at.x, at.y)
			if y < -275.8 or y > p.y + 1.5:
				continue
			var tall := rng.randf_range(7.0, 10.0) * size
			var r := tall * rng.randf_range(0.32, 0.4)
			var n := trunks.size()
			trunks.append(tower(at, [[y + tall * 0.55, r * 0.12], [y - 0.3, r * 0.22]], 5, n, 0.2, 0.0))
			for c in 7:
				var off_c := Vector2.from_angle(c * 1.05 + rng.randf()) * r * (0.0 if c == 0 else rng.randf_range(0.6, 0.95))
				var h := tall * (1.0 if c == 0 else rng.randf_range(0.56, 0.86))
				crowns[(n + c / 2) % 2].append(_crown(at + off_c, y + h, r * (0.75 if c == 0 else rng.randf_range(0.42, 0.58)), 500 + n * 7 + c))
	# Willow and tamarisk, low by the water.
	s = float(land.geo.river_s[0])
	while s < float(land.geo.river_s[1]):
		s += rng.randf_range(3.0, 8.0)
		var p := land.route.point(s)
		if p.y > -265.0 or sin(s / 61.0) + sin(s / 23.0) < -0.6:
			continue
		var right := land.route.right(s)
		var side := 1.0 if land.height(p.x + right.x * 24.0, p.z + right.z * 24.0) < land.height(p.x - right.x * 24.0, p.z - right.z * 24.0) else -1.0
		var off := rng.randf_range(11.0, 36.0) * side
		var at := Vector2(p.x + right.x * off, p.z + right.z * off)
		var y := land.height(at.x, at.y)
		if y < -275.8 or y > -266.0 or y > p.y + 1.5:
			continue
		for c in rng.randi_range(2, 5):
			var r := rng.randf_range(0.7, 1.7)
			crowns[0].append(_crown(at + Vector2(rng.randf_range(-2, 2), rng.randf_range(-2, 2)), y + r * 0.9, r, 2000 + crowns[0].size()))
	# Where the neck leaves a broad flat behind the road, a thicket: tamarisk in
	# clumps, a cottonwood here and there.
	s = 15600.0
	while s < 17000.0:
		s += rng.randf_range(1.5, 4.0)
		var p := land.route.point(s)
		var right := land.route.right(s)
		var off := rng.randf_range(9.0, 48.0) * (-1.0 if rng.randf() < 0.45 else 1.0)
		var at := Vector2(p.x + right.x * off, p.z + right.z * off)
		var y := land.gorge.drawn(at.x, at.y)
		# The flat behind the road lies lower than the river and stays dry.
		var river := land.gorge.nearest(at).distance_to(at) - Land.Gorge.HALF_WIDTH
		if y < (-276.8 if river < 6.0 else -280.0) or y > p.y + 0.5 or sin(s / 41.0 + 2.0) + sin(s / 17.0) < -1.5:
			continue
		if rng.randf() < 0.12 and absf(off) > 18.0:
			var tall := rng.randf_range(6.0, 9.5)
			var r := tall * rng.randf_range(0.3, 0.4)
			var n := trunks.size()
			trunks.append(tower(at, [[y + tall * 0.55, r * 0.12], [y - 0.3, r * 0.22]], 5, n, 0.2, 0.0))
			for c in 6:
				var off_c := Vector2.from_angle(c * 1.2 + rng.randf()) * r * (0.0 if c == 0 else rng.randf_range(0.6, 0.95))
				crowns[c % 2].append(_crown(at + off_c, y + tall * (1.0 if c == 0 else rng.randf_range(0.56, 0.86)),
						r * (0.72 if c == 0 else rng.randf_range(0.42, 0.56)), 4000 + n * 7 + c))
			continue
		for c in rng.randi_range(2, 6):
			var r := rng.randf_range(0.7, 1.8)
			var q := at + Vector2(rng.randf_range(-2.5, 2.5), rng.randf_range(-2.5, 2.5))
			# Low and plain: a third of a crown's triangles.
			crowns[0].append(tower(q, [[y + r * 1.3, r * 0.3], [y + r * 0.9, r * 0.9], [y + r * 0.3, r], [y - 0.2, r * 0.5]], 8,
					5000 + crowns[0].size(), 0.6, r * 0.18))

	# Scrub on the sand between the road and the water.
	var scrub: Array = [[], []]
	s = float(land.geo.river_s[0])
	while s < float(land.geo.river_s[1]):
		s += rng.randf_range(1.0, 4.0)
		var p := land.route.point(s)
		if p.y > -265.0:
			continue
		var right := land.route.right(s)
		var side := 1.0 if land.height(p.x + right.x * 24.0, p.z + right.z * 24.0) < land.height(p.x - right.x * 24.0, p.z - right.z * 24.0) else -1.0
		var off := rng.randf_range(9.0, 40.0) * side
		var at := Vector2(p.x + right.x * off, p.z + right.z * off)
		var y := land.height(at.x, at.y)
		if y < -275.8 or y > p.y + 1.5:
			continue
		for c in rng.randi_range(1, 4):
			var r := rng.randf_range(0.25, 0.8)
			var k := int(rng.randf() < 0.4)
			var q := at + Vector2(rng.randf_range(-1.8, 1.8), rng.randf_range(-1.8, 1.8))
			scrub[k].append(tower(q, [[y + r * 1.1, r * 0.35], [y + r * 0.6, r], [y - 0.2, r * 0.6]], 7,
				3000 + scrub[0].size() + scrub[1].size(), 0.6, r * 0.2))
	for k in 2:
		_by_ground(root, scrub[k], Color(0.0, 0.0, 0.0, 0.25 + k * 0.1), mat, "scrub%d" % k)
		_by_ground(root, crowns[k], Color(0.0, 0.0, 0.0, 0.25 + k * 0.1), mat, "cottonwoods%d" % k)
	_by_ground(root, trunks, Color(0.0, 0.0, 0.0), mat, "trunks")


## Twelve kilometres of river in pieces of ground, so that only the trees near
## enough to be seen are drawn.
static func _by_ground(root: Node3D, parts: Array, colour: Color, mat: Material, name: String) -> void:
	var cells := {}
	for part: Array in parts:
		var q: Vector3 = part[0][0]
		var key := Vector2i(floori(q.x / GROVE), floori(q.z / GROVE))
		if not cells.has(key):
			cells[key] = []
		cells[key].append(part)
	for key: Vector2i in cells:
		var mi := _instance(root, mesh_of(cells[key], colour), mat, name)
		mi.visibility_range_end = GROVE_SEEN


## A rounded crown of leaves, its top at `top`.
static func _crown(at: Vector2, top: float, r: float, seed_: int) -> Array:
	return tower(at, [[top, r * 0.35], [top - r * 0.25, r * 0.74], [top - r * 0.65, r], [top - r * 1.15, r * 0.93],
		[top - r * 1.5, r * 0.6], [top - r * 1.7, r * 0.2]], 11, seed_, 0.55, r * 0.16)


## Broken blocks of the cap on the ledges below the track, where it runs high.
static func _rim_blocks(root: Node3D, land: Land, mat: Material) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 57
	var parts: Array = []
	var caps: Array = []
	var s := 0.0
	while s < land.route.length:
		s += rng.randf_range(1.2, 4.5)
		var p := land.route.point(s)
		if p.y < 14.0 or p.y > 80.0 or p.x < 500.0 or absf(land.route.right(s).z) < 0.7:
			continue
		# Behind the hill there is no edge to be seen.
		if p.x < 1180.0:
			continue
		for off: float in [4.5, 8.0]:
			if rng.randf() < 0.75:
				var at := Vector2(p.x + rng.randf_range(-1.0, 1.0), p.z + off + rng.randf_range(-0.1, 0.7))
				var wide := rng.randf_range(0.9, 1.8)
				# Off the tarmac too: at a bend the road is not where `off` has it.
				if at.y + wide < land.edge_z(at.x) and land.route.nearest(at.x, at.y, wide + 4.0)[0] > wide + 1.65:
					var h := land.height(at.x, at.y)
					caps.append(tower(at, [[h + 0.3, wide * 0.85], [h + 0.1, wide], [h - 0.8, wide * 0.8]], 6,
						caps.size(), 0.45, 0.02))
		var x := p.x + rng.randf_range(-1.0, 1.0)
		var z := p.z + (rng.randf_range(4.0, 4.8) if rng.randf() < 0.4 else rng.randf_range(7.4, 10.5))
		if z > land.edge_z(x) - 1.5:
			continue
		var y := land.height(x, z)
		var r := rng.randf_range(0.4, 1.3)
		parts.append(tower(Vector2(x, z), [[y + r * 0.8, r * 0.75], [y + r * 0.6, r], [y - 1.0, r * 1.1]], 5,
			parts.size(), 0.45, r * 0.1))
	var leaves: Array = []
	var stems: Array = []
	for x: float in [1262.0, 1405.0, 1418.0, 1660.0, 1840.0]:
		var z := _road_z(land, x) + rng.randf_range(4.6, 5.4)
		var y := land.height(x, z)
		stems.append(tower(Vector2(x, z), [[y + 1.2, 0.12], [y - 0.3, 0.3]], 5, stems.size(), 0.4, 0.0))
		for c in 3:
			leaves.append(_crown(Vector2(x + rng.randf_range(-0.9, 0.9), z + rng.randf_range(-0.6, 0.6)),
				y + rng.randf_range(0.9, 1.6), rng.randf_range(0.5, 0.8), 900 + leaves.size()))
	_instance(root, mesh_of(leaves, Color(0.0, 0.0, 0.0, 0.25)), mat, "lip junipers")
	_instance(root, mesh_of(stems, Color(0.0, 0.0, 0.0)), mat, "lip juniper stems")
	if parts:
		_instance(root, mesh_of(parts, Color(0.0, 0.0, 0.0)), mat, "rim blocks")
	if caps:
		_instance(root, mesh_of(caps, Color(0.0, 0.0, 0.0, 0.45)), mat, "cap slabs")
	# Spires on the hill, beside the climb.
	var spires: Array = []
	for group: Vector2 in [Vector2(640, 5), Vector2(905, 4)]:
		for k in int(group.y):
			var x := group.x + k * rng.randf_range(7.0, 12.0)
			var z := _road_z(land, x) + rng.randf_range(11.0, 24.0)
			var y := land.height(x, z)
			var tall := rng.randf_range(7.0, 13.0)
			var r := rng.randf_range(1.0, 1.8)
			spires.append(tower(Vector2(x, z), [[y + tall, r * 0.7], [y + tall - 0.4, r * 1.05], [y + tall - 1.3, r * 0.95],
				[y + tall - 1.5, r * 0.55], [y + tall * 0.55, r * 0.85], [y + tall * 0.3, r * 0.75], [y + 1.2, r],
				[y - 1.5, r * 1.8]], 7, 300 + spires.size(), 0.3, 0.3))
	_instance(root, mesh_of(spires, Color(0.0, 0.0, 0.0)), mat, "hill spires")


## The road's z where it passes x on the bench.
static func _road_z(land: Land, x: float) -> float:
	var best := Vector2(1e9, 0.0)
	var s := 0.0
	while s < land.route.length:
		var p := land.route.point(s)
		if absf(p.x - x) < best.x and p.y > 3.0 and p.y < 80.0 and p.z > 900.0:
			best = Vector2(absf(p.x - x), p.z)
		s += 4.0
	return best.y


## The La Sal mountains, a long way east: one broad blue mass with a few
## summits, snow lying on them and running down the gullies.
static func _mountains(root: Node3D, mat: Material) -> void:
	var kit := MeshKit.new()
	var rock := Color("#bcbdce")
	var shade := Color("#b0b3c8")
	var snow := Color("#e6e6ea")
	var snow_shade := Color("#d2d4df")
	var rng := RandomNumberGenerator.new()
	rng.seed = 41
	var east := 11500.0
	# The skyline, south to north: [along it, height].
	var line := [[-4200.0, 200.0], [-3300.0, 560.0], [-2700.0, 450.0], [-1900.0, 930.0], [-1450.0, 700.0], [-850.0, 1380.0],
		[-450.0, 940.0], [-100.0, 1100.0], [350.0, 720.0], [1000.0, 1500.0], [1400.0, 1050.0], [1750.0, 1180.0],
		[2400.0, 640.0], [2900.0, 850.0], [3600.0, 440.0], [4500.0, 200.0]]
	for i in line.size() - 1:
		var a := Vector3(east, line[i][1], line[i][0] * 1.35)
		var b := Vector3(east, line[i + 1][1], line[i + 1][0] * 1.35)
		# The feet are shared with the neighbours, or sky shows between them.
		var fa := Vector3(east, -200.0, a.z + (Land.hash2(i, 5) - 0.5) * 400.0)
		var fb := Vector3(east, -200.0, b.z + (Land.hash2(i + 1, 5) - 0.5) * 400.0)
		var tone := rock if b.y > a.y else shade
		kit.tri("m", fa, a, b, tone)
		kit.tri("m", fa, b, fb, tone)
		# Snow: a band under the crest wherever it is high, with fingers.
		var steps := 4
		for k in steps:
			var t0 := float(k) / steps
			var t1 := float(k + 1) / steps
			var p := a.lerp(b, t0) - Vector3(30, 0, 0)
			var q := a.lerp(b, t1) - Vector3(30, 0, 0)
			var deep_p := maxf(p.y - 880.0, 0.0) * 0.5
			var deep_q := maxf(q.y - 880.0, 0.0) * 0.5
			if minf(deep_p, deep_q) <= 12.0:
				continue
			var mid := p.lerp(q, rng.randf_range(0.3, 0.7))
			mid.y -= (deep_p + deep_q) * 0.5 + rng.randf_range(20.0, 90.0)
			var colour := snow if b.y > a.y else snow_shade
			kit.tri("m", p, q, q - Vector3(0, deep_q, 0), colour)
			kit.tri("m", p, q - Vector3(0, deep_q, 0), p - Vector3(0, deep_p, 0), colour)
			kit.tri("m", p - Vector3(0, deep_p, 0), q - Vector3(0, deep_q, 0), mid, colour)
	_instance(root, kit.build(func(_n: String) -> Material: return mat), mat, "mountains")
