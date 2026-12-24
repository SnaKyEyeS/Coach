extends RefCounted
## What people built: the villages on the valley floor, farms, the chapel on
## its spur and the seat at the viewpoint.

const Kit := preload("res://kits/poster/kit.gd")
const Land := preload("res://worlds/balcony_road/land.gd")
const Cliffs := preload("res://worlds/balcony_road/cliffs.gd")

const WALLS := ["#f4dfb5", "#eccf9e", "#f7e7c6"]
const ROOFS := ["#b5564a", "#a84d4b", "#c2674d"]
const SPIRE := Color("#4b405c")
const WINDOW := Color("#6a5060")
const CHURCH_WALL := Color("#f2ddb0")


static func build(parent: Node3D, land: Land, cliffs: Cliffs, mat: Material) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 77
	# Villages: [z, metres from the river (+ east), houses, church].
	for v: Array in [[-260.0, 70.0, 9, true], [-1180.0, -60.0, 4, false], [-1900.0, 75.0, 11, true],
			[-3050.0, 65.0, 8, true], [-3900.0, -70.0, 5, false], [-4700.0, 60.0, 9, true]]:
		var kit := MeshKit.new()
		var x: float = land.river_x(v[0]) + v[1]
		var at := Vector3(x, land.height(x, v[0]), v[0])
		for i in int(v[2]):
			var local := Vector3(rng.randf_range(-34.0, 34.0), 0, (i - v[2] * 0.5) * 11.0 + rng.randf_range(-4.0, 4.0))
			var hx: float = at.x + local.x
			var hz: float = at.z + local.z
			if absf(hx - land.river_x(hz)) < 25.0:
				local.x += 30.0 * signf(v[1])
				hx = at.x + local.x
			local.y = land.height(hx, hz) - at.y
			if land.route.nearest(at.x + local.x, at.z + local.z, 16.0)[0] < 14.0:
				continue
			Kit.house(kit, local, rng.randf_range(-0.5, 0.5) + PI / 2 * (i % 2), rng.randf_range(8.0, 12.0), rng.randf_range(6.0, 7.5),
				rng.randf_range(3.5, 5.0), Color(WALLS[i % 3]), Color(ROOFS[(i * 2) % 3]), WINDOW)
		if v[3]:
			var local := Vector3(signf(v[1]) * 8.0, 0, rng.randf_range(-20.0, 20.0))
			local.y = land.height(at.x + local.x, at.z + local.z) - at.y
			Kit.church(kit, local, 0.3, CHURCH_WALL, Color(ROOFS[0]), SPIRE, WINDOW)
		_add(parent, kit, mat, at)
	_chapel(parent, land, mat)
	_viewpoint(parent, land, mat)
	_promontory(parent, land, mat)
	_bridges(parent, land, mat)
	_street(parent, land, mat)
	_wayside(parent, land, mat)


static func _add(parent: Node3D, kit: MeshKit, mat: Material, at: Vector3, yaw := 0.0) -> void:
	var mi := MeshInstance3D.new()
	mi.mesh = kit.build(func(_n: String) -> Material: return mat)
	mi.position = at
	mi.rotation.y = yaw
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	parent.add_child(mi)


## A wayside chapel at the tip of the spur, its door to the road.
static func _chapel(parent: Node3D, land: Land, mat: Material) -> void:
	var span: Array = land.marks.chapel
	var s: float = (span[0] + span[1]) * 0.5
	var side := land.open_side(s)
	var out := land.route.right(s) * side
	var at := land.route.point(s) + out * 9.5 + Vector3(0, -0.15, 0)
	var f := land.route.forward(s)
	var yaw := atan2(-f.z, f.x)
	var kit := MeshKit.new()
	Kit.house(kit, Vector3.ZERO, 0.0, 6.0, 4.2, 3.2, CHURCH_WALL, Color(ROOFS[0]), WINDOW)
	Kit.house(kit, Vector3(-3.4, 0, 0), 0.0, 1.9, 1.9, 5.0, CHURCH_WALL, SPIRE, WINDOW)
	Kit.cone(kit, Vector3(-3.4, 5.6, 0), 1.35, 4.2, 4, SPIRE, 0.0, PI / 4)
	_add(parent, kit, mat, at, yaw)


## A low wall round the outer edge and a bench looking down the valley.
static func _viewpoint(parent: Node3D, land: Land, mat: Material) -> void:
	var span: Array = land.marks.viewpoint
	var s: float = span[0]
	while s < span[1]:
		var side := land.open_side(s)
		var kit := MeshKit.new()
		var out := 2.2 + land.terrace(s, side)
		var a := land.route.point(s) + land.route.right(s) * side * out
		var b := land.route.point(s + 2.4) + land.route.right(s + 2.4) * side * (2.2 + land.terrace(s + 2.4, side))
		var mid := (a + b) * 0.5
		# Stones with gaps, so that the drop shows through.
		var length := a.distance_to(b)
		kit.box(Kit.S, Vector3(0, 0.15, 0), Vector3(0.5, 0.65, length * 0.68), Color("#e6d0a6"))
		kit.box(Kit.S, Vector3(0, 0.52, 0), Vector3(0.62, 0.12, length * 0.74), Color("#f3e3bd"))
		var mi := MeshInstance3D.new()
		mi.mesh = kit.build(func(_n: String) -> Material: return mat)
		parent.add_child(mi)
		mi.look_at_from_position(mid, b, Vector3.UP)
		s += 2.5
	var centre: float = (span[0] + span[1]) * 0.5
	var side := land.open_side(centre)
	var at := land.route.point(centre) + land.route.right(centre) * side * 5.5
	var bench := MeshKit.new()
	bench.box(Kit.S, Vector3(0, 0.3, 0), Vector3(0.55, 0.14, 2.2), Color("#8a4f48"))
	bench.box(Kit.S, Vector3(-0.3, 0.7, 0), Vector3(0.12, 0.35, 2.2), Color("#8a4f48"))
	for z: float in [-0.85, 0.85]:
		bench.box(Kit.S, Vector3(0, 0.05, z), Vector3(0.45, 0.5, 0.14), Color("#4a3346"))
	var f := land.route.forward(centre)
	_add(parent, bench, mat, at, atan2(-f.z, f.x) - PI / 2)
	# A board that names the peaks, and an old fir leaning over the seat.
	var board := MeshKit.new()
	board.box(Kit.S, Vector3(0, 0.5, 0), Vector3(0.14, 1.0, 0.14), Color("#4a3346"))
	board.box(Kit.S, Vector3(0, 1.3, 0), Vector3(0.1, 0.75, 1.2), Color("#f3e3bd"))
	board.box(Kit.S, Vector3(-0.06, 1.3, 0), Vector3(0.06, 0.45, 0.95), Color("#4f9aa0"))
	_add(parent, board, mat, land.route.point(span[0] - 4.0) + land.route.right(span[0] - 4.0) * side * 3.0,
		atan2(-f.z, f.x) - PI / 2)
	for e: Array in [[span[1] + 8.0, 5.0, 9.0], [span[1] + 14.0, 7.0, 7.0]]:
		var fir := Kit.fir(Color("#35604c"), Color("#4f3a40"), 5, 8, 1)
		var mi := MeshInstance3D.new()
		mi.mesh = fir.build(func(_n: String) -> Material: return mat)
		mi.position = land.route.point(e[0]) + land.route.right(e[0]) * side * e[1] + Vector3(0, -0.4, 0)
		mi.scale = Vector3.ONE * e[2]
		parent.add_child(mi)


static func _s_of(land: Land, x: float, z: float) -> float:
	return land.route.nearest(x, z, 80.0)[1]


## A place `d` metres to `side` of the road at `s`, and the yaw that turns a
## thing's front (+z) back to the road.
static func _spot(land: Land, s: float, side: float, d: float) -> Array:
	var at := land.route.point(s) + land.route.right(s) * side * d
	at.y = land.height(at.x, at.z) - 0.1
	var back := -land.route.right(s) * side
	return [at, atan2(back.x, back.z)]


## Stone arches wherever the road crosses the river.
static func _bridges(parent: Node3D, land: Land, mat: Material) -> void:
	var route := land.route
	var light := Color("#ecdab4")
	var stone := Color("#cdb08c")
	var shade := Color("#a8876f")
	var s := 0.0
	while s < route.length:
		if not land.over_water(route.point(s)):
			s += 4.0
			continue
		var from := s - 6.0
		while land.over_water(route.point(s)):
			s += 2.0
		var to := s + 6.0
		var kit := MeshKit.new()
		var n := int(ceil((to - from) / 3.0))
		var bays := maxi(int((to - from) / 15.0), 2)
		var floor_y := land.floor_level(route.point((from + to) * 0.5).z) - 2.5
		for side: float in [-1.0, 1.0]:
			for i in n:
				var s0 := lerpf(from, to, float(i) / n)
				var s1 := lerpf(from, to, float(i + 1) / n)
				var out := route.right((s0 + s1) * 0.5) * side
				var p0 := route.point(s0) + route.right(s0) * side * 2.2
				var p1 := route.point(s1) + route.right(s1) * side * 2.2
				var up := func(p: Vector3, y: float) -> Vector3: return p + Vector3(0, y, 0)
				# Parapet, coping and the deck's face.
				Kit.panel(kit, up.call(p0, -0.2), up.call(p1, -0.2), up.call(p1, 0.7), up.call(p0, 0.7), out, light)
				Kit.panel(kit, up.call(p0, -0.2), up.call(p1, -0.2), up.call(p1, 0.7), up.call(p0, 0.7), -out, stone)
				Kit.panel(kit, up.call(p0, 0.7) - out * 0.18, up.call(p1, 0.7) - out * 0.18,
					up.call(p1, 0.72) + out * 0.18, up.call(p0, 0.72) + out * 0.18, Vector3.UP, Color("#f6e8c6"))
				Kit.panel(kit, up.call(p0, -1.1), up.call(p1, -1.1), up.call(p1, -0.2), up.call(p0, -0.2), out, stone)
				Kit.panel(kit, up.call(p0, -0.1) - out * 0.6, up.call(p1, -0.1) - out * 0.6, up.call(p1, -0.1), up.call(p0, -0.1), Vector3.UP, stone)
				# The spandrel under the deck, deepest at the piers: the arch.
				var deep := func(q: float) -> float:
					var t := fposmod((q - from) / (to - from) * bays, 1.0)
					var y := route.point(q).y
					return lerpf(1.3, maxf(y - floor_y - 1.5, 1.4), pow(absf(t * 2.0 - 1.0), 2.6))
				Kit.panel(kit, up.call(p0, -deep.call(s0)), up.call(p1, -deep.call(s1)), up.call(p1, -1.1), up.call(p0, -1.1), out, shade)
		for b in bays + 1:
			var q := lerpf(from, to, float(b) / bays)
			var at := route.point(q)
			var height := at.y - floor_y
			kit.box(Kit.S, Vector3(at.x, at.y - height * 0.5 - 0.6, at.z), Vector3(4.6, maxf(height - 1.0, 0.5), 1.6),
				stone, Basis.looking_at(route.forward(q), Vector3.UP))
		_add(parent, kit, mat, Vector3.ZERO)
		s += 4.0


## The road through the village: houses close on both sides, the church, a
## fountain and the maypole on the green.
static func _street(parent: Node3D, land: Land, mat: Material) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 12
	var span: Array = [0.0, 0.0]
	for z: Array in land.zones:
		if z[0] == "village":
			span = [z[1], z[2]]
	var s: float = span[0] + 40.0
	var i := 0
	while s < span[1] - 30.0:
		for side: float in [-1.0, 1.0]:
			if rng.randf() < 0.25:
				continue
			var spot := _spot(land, s + rng.randf_range(-5.0, 5.0), side, rng.randf_range(9.0, 15.0))
			if land.over_water(spot[0]) or land.route.nearest(spot[0].x, spot[0].z, 10.0)[0] < 8.0:
				continue
			var kit := MeshKit.new()
			Kit.house(kit, Vector3.ZERO, 0.0, rng.randf_range(7.0, 11.0), rng.randf_range(5.5, 7.0), rng.randf_range(3.4, 5.4),
				Color(WALLS[i % 3]), Color(ROOFS[(i * 2) % 3]), WINDOW)
			_add(parent, kit, mat, spot[0], spot[1])
			i += 1
		s += 17.0
	var mid: float = lerpf(span[0], span[1], 0.55)
	var spot := _spot(land, mid, -1.0, 27.0)
	var kit := MeshKit.new()
	Kit.church(kit, Vector3.ZERO, 0.0, CHURCH_WALL, Color(ROOFS[0]), SPIRE, WINDOW)
	_add(parent, kit, mat, spot[0], spot[1])
	spot = _spot(land, mid - 40.0, 1.0, 6.5)
	kit = MeshKit.new()
	Kit.cone(kit, Vector3(0, -0.2, 0), 1.9, 0.9, 8, Color("#d9c39a"))
	kit.box(Kit.S, Vector3(0, 0.75, 0), Vector3(2.4, 0.3, 2.4), Color("#e6d3ac"))
	kit.box(Kit.S, Vector3(0, 0.93, 0), Vector3(1.9, 0.1, 1.9), Color("#6fb4b4"))
	kit.box(Kit.S, Vector3(0, 1.6, 0), Vector3(0.35, 1.5, 0.35), Color("#e6d3ac"))
	_add(parent, kit, mat, spot[0], spot[1])
	spot = _spot(land, mid + 45.0, 1.0, 8.0)
	kit = MeshKit.new()
	for k in 12:
		kit.box(Kit.S, Vector3(0, k * 1.1 + 0.5, 0), Vector3(0.3, 1.1, 0.3), Color("#f2ddb0") if k % 2 == 0 else Color("#c2544a"))
	for k in 10:
		var a := TAU * k / 10
		var p := Vector3(cos(a), 0, sin(a)) * 1.7 + Vector3(0, 10.4, 0)
		kit.box(Kit.S, p, Vector3(0.45, 0.45, 0.45), Color("#4d7a50"))
		Kit.face(kit, p, p + Vector3(0, -1.7, 0), p + Vector3(0.25, -0.2, 0.25), Vector3(cos(a), 0, sin(a)),
			Color("#e0675c") if k % 2 == 0 else Color("#f3a455"))
	_add(parent, kit, mat, spot[0], spot[1])


## The things met along the way, one every few hundred metres.
static func _wayside(parent: Node3D, land: Land, mat: Material) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 33
	# The sawmill in the forest: a long shed and stacks of logs.
	var s := _s_of(land, 392.0, -3080.0)
	var spot := _spot(land, s + 18.0, -1.0, 13.0)
	var kit := MeshKit.new()
	Kit.house(kit, Vector3.ZERO, 0.0, 14.0, 6.0, 3.2, Color("#a9735a"), Color("#6d4a55"), Color("#3f2c3c"))
	_add(parent, kit, mat, spot[0], spot[1])
	for k in 3:
		spot = _spot(land, s - 8.0 - k * 9.0, -1.0, 6.0)
		kit = MeshKit.new()
		for row in 3:
			for j in 5 - row:
				_log(kit, Vector3((j - (4 - row) * 0.5) * 0.75, 0.36 + row * 0.62, 0), 0.36, 5.0)
		_add(parent, kit, mat, spot[0], spot[1] + PI / 2)
	# A shrine where the climb eases.
	spot = _spot(land, _s_of(land, 398.0, -2730.0), 1.0, 5.0)
	kit = MeshKit.new()
	kit.box(Kit.S, Vector3(0, 1.0, 0), Vector3(1.2, 2.2, 0.9), Color("#f2ddb0"))
	kit.box(Kit.S, Vector3(0, 1.45, 0.46), Vector3(0.6, 0.7, 0.05), Color("#4f8f9a"))
	Kit.cone(kit, Vector3(0, 2.1, 0), 1.2, 1.1, 4, Color(ROOFS[0]), 0.0, PI / 4)
	_add(parent, kit, mat, spot[0], spot[1])
	# The old watch tower on the nose of the spur.
	spot = _spot(land, _s_of(land, 262.0, -1935.0), 1.0, 15.0)
	kit = MeshKit.new()
	var sides := 8
	for k in sides:
		var a := TAU * k / sides
		var b := TAU * (k + 1) / sides
		var p := Vector3(cos(a), 0, sin(a))
		var q := Vector3(cos(b), 0, sin(b))
		var top0 := 17.0 + (2.2 if k % 2 == 0 else 0.0)
		Kit.panel(kit, p * 4.0 - Vector3(0, 6, 0), q * 4.0 - Vector3(0, 6, 0), q * 3.2 + Vector3(0, 17, 0), p * 3.2 + Vector3(0, 17, 0),
			p + q, Color("#c9a389") if k % 3 else Color("#d9b99a"))
		Kit.panel(kit, p * 3.2 + Vector3(0, 17, 0), q * 3.2 + Vector3(0, 17, 0), q * 3.2 + Vector3(0, top0, 0), p * 3.2 + Vector3(0, top0, 0),
			p + q, Color("#b98f7c"))
		if k % 2 == 0:
			var out := (p + q).normalized()
			var side := Vector3(-out.z, 0, out.x) * 0.45
			for y: float in [7.0, 12.5]:
				var c := out * (3.86 - y * 0.045) + Vector3(0, y, 0)
				Kit.panel(kit, c - side, c + side, c + side + Vector3(0, 1.6, 0) - out * 0.07, c - side + Vector3(0, 1.6, 0) - out * 0.07,
					out, Color("#4a3346"))
	Kit.cone(kit, Vector3(0, 17.0, 0), 3.0, 5.0, sides, Color(ROOFS[1]))
	_add(parent, kit, mat, spot[0], spot[1])
	# A farm in the pastures: a great barn and its silo.
	spot = _spot(land, _s_of(land, 262.0, -965.0), -1.0, 20.0)
	kit = MeshKit.new()
	Kit.house(kit, Vector3.ZERO, 0.0, 16.0, 9.0, 4.5, Color("#c2674d"), Color("#6d4a55"), Color("#f2ddb0"))
	Kit.house(kit, Vector3(-13.0, 0, 3.0), 0.2, 7.0, 6.0, 3.6, Color(WALLS[0]), Color(ROOFS[1]), WINDOW)
	for k in 6:
		kit.box(Kit.S, Vector3(11.0, k * 1.5 + 0.7, -2.0), Vector3(3.2, 1.4, 3.2), Color("#e6d3ac") if k % 2 == 0 else Color("#d3bb92"))
	Kit.cone(kit, Vector3(11.0, 9.0, -2.0), 2.6, 2.6, 8, Color("#6d4a55"))
	_add(parent, kit, mat, spot[0], spot[1])
	# Hay barns and haycocks in the north meadows and on the way home.
	for at: Array in [[225.0, -4400.0], [214.0, -3900.0], [126.0, 470.0], [-80.0, 636.0]]:
		s = _s_of(land, at[0], at[1])
		spot = _spot(land, s, -1.0, 15.0)
		if not land.over_water(spot[0]):
			kit = MeshKit.new()
			Kit.house(kit, Vector3.ZERO, 0.0, 7.0, 5.0, 2.6, Color("#b4805a"), Color("#8a4f48"), Color("#4a3346"))
			_add(parent, kit, mat, spot[0], spot[1])
		for k in 14:
			spot = _spot(land, s + rng.randf_range(-70.0, 70.0), -1.0 if k % 2 == 0 else 1.0, rng.randf_range(6.0, 20.0))
			if land.over_water(spot[0]) or land.route.nearest(spot[0].x, spot[0].z, 8.0)[0] < 5.5:
				continue
			kit = MeshKit.new()
			Kit.cone(kit, Vector3.ZERO, 1.2, 2.0, 7, Color("#dfae55"))
			Kit.cone(kit, Vector3(0, 1.3, 0), 0.6, 1.1, 7, Color("#efc56c"))
			_add(parent, kit, mat, spot[0], spot[1])
	# Cairns and a tall cross: the head of the valley, and the foot of the climb.
	for at: Array in [[-200.0, -4525.0], [-140.0, -4610.0], [-414.0, -1052.0]]:
		spot = _spot(land, _s_of(land, at[0], at[1]), 1.0, 4.2)
		kit = MeshKit.new()
		var y := 0.0
		for r: float in [0.9, 0.7, 0.55, 0.4, 0.28]:
			kit.box(Kit.S, Vector3(rng.randf_range(-0.1, 0.1), y + r * 0.3, 0), Vector3(r * 1.7, r * 0.62, r * 1.5),
				Color("#c9a389") if r > 0.5 else Color("#e6d3ac"), Basis(Vector3.UP, rng.randf() * TAU))
			y += r * 0.6
		kit.box(Kit.S, Vector3(0, y + 0.9, 0), Vector3(0.14, 1.9, 0.14), Color("#4a3346"))
		Kit.face(kit, Vector3(0, y + 1.8, 0), Vector3(0, y + 1.1, 0), Vector3(1.3, y + 1.45, 0), Vector3.BACK, Color("#e85f4c"))
		_add(parent, kit, mat, spot[0], spot[1])


static func _log(kit: MeshKit, at: Vector3, r: float, length: float) -> void:
	var half := Vector3(0, 0, length * 0.5)
	for k in 6:
		var a := TAU * k / 6
		var b := TAU * (k + 1) / 6
		var p := at + Vector3(cos(a), sin(a), 0) * r
		var q := at + Vector3(cos(b), sin(b), 0) * r
		Kit.panel(kit, p - half, q - half, q + half, p + half, (p + q) * 0.5 - at, Color("#8a5a4c"))
		for f: float in [-1.0, 1.0]:
			Kit.face(kit, at + half * f, p + half * f, q + half * f, Vector3(0, 0, f), Color("#e3b98a"))


## The viewpoint's own stage: a paved half circle thrown out over the drop,
## walled, with a pennant on a mast that is seen from far down the road.
static func _promontory(parent: Node3D, land: Land, mat: Material) -> void:
	var span: Array = land.marks.viewpoint
	var s: float = (span[0] + span[1]) * 0.5
	var side := land.open_side(s)
	var out := land.route.right(s) * side
	var along := land.route.forward(s)
	var c := land.route.point(s) + out * 7.0 + Vector3(0, -0.12, 0)
	var kit := MeshKit.new()
	var n := 14
	for i in n:
		var a := -PI * 0.5 + PI * i / n
		var b := -PI * 0.5 + PI * (i + 1) / n
		var p := c + along * sin(a) * 9.0 + out * cos(a) * 7.0
		var q := c + along * sin(b) * 9.0 + out * cos(b) * 7.0
		var face := (p + q) * 0.5 - c
		Kit.face(kit, c, p, q, Vector3.UP, Color("#d9c39a") if i % 2 == 0 else Color("#cdb48c"))
		Kit.panel(kit, p - Vector3(0, 7, 0), q - Vector3(0, 7, 0), q, p, face, Color("#c4856a") if i % 3 else Color("#9c6459"))
		var lip := Vector3(0, 0.6, 0)
		Kit.panel(kit, p, p.lerp(q, 0.7), p.lerp(q, 0.7) + lip, p + lip, face, Color("#f1dfba"))
		Kit.panel(kit, p, p.lerp(q, 0.7), p.lerp(q, 0.7) + lip, p + lip, -face, Color("#e0c99f"))
	var mast := c + out * 4.5 + along * 4.0
	kit.box(Kit.S, mast + Vector3(0, 5.5, 0), Vector3(0.22, 11.0, 0.22), Color("#4a3346"))
	Kit.face(kit, mast + Vector3(0, 11.0, 0), mast + Vector3(0, 8.6, 0), mast + Vector3(0, 9.8, 0) - along * 4.2, -along, Color("#e85f4c"))
	Kit.face(kit, mast + Vector3(0, 10.1, 0), mast + Vector3(0, 9.5, 0), mast + Vector3(0, 9.8, 0) - along * 2.6, along, Color("#f6dc9a"))
	_add(parent, kit, mat, Vector3.ZERO)
