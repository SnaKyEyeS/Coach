extends RefCounted
## What stands on the climb, and the ribbon that draws it from afar.

const Kit := preload("../../kits/patterned/kit.gd")
const Land := preload("land.gd")

const STONE := Color("#6d8285")
const PALE := Color("#cfc9ac")
const ROOF := Color("#97694e")
const DARK := Color("#10262f")
const CRAG := Color("#27494f")
const GOLD := Color("#ead9ab")
const CORAL := Color("#d9603f")
const WINDOW := Color("#ffd77a")


static func build(parent: Node3D, land: Land, mat: Material, far: Material, ribbon: Material, under: Material) -> void:
	_ribbon(parent, land.route, ribbon, 0.0)
	_ribbon(parent, land.route, under, -0.25)
	_wayside(parent, land, mat, far)


static func _ribbon(parent: Node3D, route: Route, mat: Material, lift: float) -> void:
	var total := int(route.length / 4.0)
	var start := 0
	while start < total:
		var v := PackedVector3Array()
		var n := PackedVector3Array()
		var idx := PackedInt32Array()
		var uv := PackedVector2Array()
		var rows := mini(48, total - start) + 1
		for r in rows:
			var s := (start + r) * 4.0
			var at := route.point(s) + Vector3(0, lift, 0)
			var side := route.right(s)
			for f: float in [-1.0, 1.0]:
				v.append(at)
				n.append(side * f)
				uv.append(Vector2(f, s))
		for r in rows - 1:
			var a := r * 2
			idx.append_array([a, a + 2, a + 3, a, a + 3, a + 1])
		var arrays := []
		arrays.resize(Mesh.ARRAY_MAX)
		arrays[Mesh.ARRAY_VERTEX] = v
		arrays[Mesh.ARRAY_NORMAL] = n
		arrays[Mesh.ARRAY_TEX_UV] = uv
		arrays[Mesh.ARRAY_INDEX] = idx
		var mesh := ArrayMesh.new()
		mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
		var mi := MeshInstance3D.new()
		mi.mesh = mesh
		mi.material_override = mat
		mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		mi.extra_cull_margin = 16.0
		parent.add_child(mi)
		start += 48


static func _add(parent: Node3D, kit: MeshKit, mat: Material, at: Vector3, yaw := 0.0) -> void:
	var mi := MeshInstance3D.new()
	mi.mesh = kit.build(func(_n: String) -> Material: return mat)
	mi.position = at
	mi.rotation.y = yaw
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	parent.add_child(mi)


## `d` metres to `side` of the road at `s`, on the ground, with the yaw that
## turns a thing's front (+z) back to the road.
static func _spot(land: Land, s: float, side: float, d: float) -> Array:
	var at := land.route.point(s) + land.route.right(s) * side * d
	at.y = land.height(at.x, at.z) - 0.2
	var back := -land.route.right(s) * side
	return [at, atan2(back.x, back.z)]


## The distance along the road nearest to (x, z).
static func _s_of(land: Land, x: float, z: float) -> float:
	return land.route.nearest(x, z, 90.0)[1]


## One thing of its own every few hundred metres, so that the rider can name
## where he is; each stands on a bend or against the sky.
static func _wayside(parent: Node3D, land: Land, mat: Material, far: Material) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 51
	# The refuge at the col, on its own crag: the goal, a lit silhouette seen
	# from most of the climb.
	var spot := [Vector3(-280.0, land.height(-280.0, -1590.0), -1590.0), 0.0]
	var kit := MeshKit.new()
	# Shards of every height crowding to the summit, and fans of stone at
	# the foot.
	for k in 46:
		var a := k * 2.4
		var out := 4.0 + 21.0 * sqrt(k / 46.0)
		var tall := (66.0 - out * 1.9) * rng.randf_range(0.7, 1.05)
		Kit.prism(kit, Vector3(cos(a) * out, -6.0, sin(a) * out * 0.75), rng.randf_range(3.2, 6.5), maxf(tall, 8.0), rng,
			CRAG if k % 3 else Color("#3d656a"), rng.randf_range(0.25, 0.6), rng.randf_range(0.5, 1.2))
	for k in 11:
		var a := TAU * k / 11.0
		var apex := Vector3(cos(a) * 17.0, rng.randf_range(10.0, 22.0), sin(a) * 13.0)
		var l := Vector3(cos(a - 0.33) * 38.0, -6.0, sin(a - 0.33) * 30.0)
		var r := Vector3(cos(a + 0.33) * 38.0, -6.0, sin(a + 0.33) * 30.0)
		Kit.face(kit, l, r, apex, apex - Vector3(0, 8, 0), Color("#4a6f72") if k % 2 else Color("#335b61"))
	Kit.prism(kit, Vector3(0, -6.0, 0), 14.0, 67.0, rng, CRAG, 0.85, 0.1)
	var top := 62.0
	Kit.box(kit, Vector3(0, top, 0), Vector3(30.0, 5.0, 17.0), STONE, Basis.IDENTITY, Kit.BEDDED)
	Kit.house(kit, Vector3(1.0, top + 2.0, 0), 0.0, 20.0, 11.0, 9.0, DARK, ROOF, WINDOW)
	Kit.box(kit, Vector3(-12.0, top + 12.0, 0), Vector3(6.0, 20.0, 6.0), DARK)
	Kit.cone(kit, Vector3(-12.0, top + 22.0, 0), 5.0, 11.0, 4, ROOF, Kit.PLAIN, PI / 4)
	for f: float in [-1.0, 1.0]:
		Kit.box(kit, Vector3(-12.0, top + 18.0, 3.1 * f), Vector3(2.6, 3.0, 0.1), WINDOW, Basis.IDENTITY, Kit.LIT)
		Kit.box(kit, Vector3(-12.0 + 3.1 * f, top + 18.0, 0), Vector3(0.1, 3.0, 2.6), WINDOW, Basis.IDENTITY, Kit.LIT)
	Kit.box(kit, Vector3(13.0, top + 14.0, 3.0), Vector3(0.4, 22.0, 0.4), DARK)
	Kit.face(kit, Vector3(13.0, top + 25.0, 3.0), Vector3(13.0, top + 21.0, 3.0), Vector3(21.0, top + 23.0, 3.0), Vector3.BACK, CORAL)
	_add(parent, kit, far, spot[0], spot[1])
	(parent.get_child(parent.get_child_count() - 1) as MeshInstance3D).scale = Vector3.ONE * 1.7
	# Gate posts where the valley narrows, and a herdsman's house.
	var s := _s_of(land, -45.0, 900.0)
	for side: float in [-1.0, 1.0]:
		spot = _spot(land, s, side, 3.6)
		kit = MeshKit.new()
		Kit.box(kit, Vector3(0, 2.0, 0), Vector3(0.9, 4.4, 0.9), STONE, Basis.IDENTITY, Kit.BEDDED)
		Kit.cone(kit, Vector3(0, 4.2, 0), 0.75, 1.1, 4, ROOF, Kit.PLAIN, PI / 4)
		Kit.box(kit, Vector3(0, 3.2, 0), Vector3(0.96, 0.6, 0.96), WINDOW, Basis.IDENTITY, Kit.LIT)
		_add(parent, kit, mat, spot[0], spot[1])
	for at: Array in [[20.0, 1500.0, -1.0, 16.0], [-35.0, 500.0, 1.0, 19.0], [-150.0, -90.0, -1.0, 14.0]]:
		spot = _spot(land, _s_of(land, at[0], at[1]), at[2], at[3])
		kit = MeshKit.new()
		Kit.house(kit, Vector3.ZERO, 0.0, 9.0, 6.0, 3.6, STONE, ROOF, WINDOW)
		_add(parent, kit, mat, spot[0], spot[1])
	_legs(parent, land, mat, far)


## Where leg `i` 's mark stands: straight ahead of the rider as he comes along
## the leg, beyond the turn that ends it.
static func _ahead(land: Land, i: int, beyond: float) -> Array:
	var apex := land.route.point(land.leg_marks[i + 1])
	var east := 1.0 if i % 2 == 0 else -1.0
	var at := apex + Vector3(east * beyond, 0, 6.0)
	at.y = minf(land.height(at.x, at.z), apex.y + 4.0) - 0.5
	return [at, atan2(-east, 0.0)]


## The eight legs, each with a mark large enough to know it by, and a stone at
## its foot with its number painted on it.
static func _legs(parent: Node3D, land: Land, mat: Material, far: Material) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 77
	var marks: Array[Callable] = [_cross, _chapel, _fall, _stones, _tower, _arch, _mast]
	for i in 7:
		var spot := _ahead(land, i, [24.0, 30.0, 34.0, 26.0, 28.0, 26.0, 22.0][i])
		var kit := MeshKit.new()
		marks[i].call(kit, rng)
		_add(parent, kit, far, spot[0], spot[1])
		# Known from the foot of its leg, several hundred metres off.
		(parent.get_child(parent.get_child_count() - 1) as MeshInstance3D).scale = Vector3.ONE * [2.0, 1.9, 1.6, 1.8, 1.7, 1.7, 1.8][i]
	for i in 8:
		var s: float = land.leg_marks[i] + 34.0
		var side := land.open_side(s)
		if side == 0.0:
			side = 1.0
		var at := land.route.point(s) + land.route.right(s) * side * 3.6
		var f := land.route.forward(s)
		var kit := MeshKit.new()
		_milestone(kit, i + 1)
		# Turned a little to the road, so that the number faces who comes.
		_add(parent, kit, mat, at + Vector3(0, -0.1, 0), atan2(-f.x, -f.z) + 0.2 * side)
		(parent.get_child(parent.get_child_count() - 1) as MeshInstance3D).scale = Vector3.ONE * 0.85


## A tall stone with a rounded red head and its number in strokes (+z front).
static func _milestone(kit: MeshKit, number: int) -> void:
	Kit.box(kit, Vector3(0, 0.75, 0), Vector3(1.0, 1.5, 0.34), Color("#efe4bd"), Basis.IDENTITY, Kit.LIT)
	Kit.box(kit, Vector3(0, 1.62, 0), Vector3(1.04, 0.26, 0.38), CORAL, Basis.IDENTITY, Kit.LIT)
	Kit.box(kit, Vector3(0, 1.82, 0), Vector3(0.66, 0.16, 0.36), CORAL, Basis.IDENTITY, Kit.LIT)
	# Seven strokes: top, upper right, lower right, bottom, lower left, upper left, middle.
	var lit: String = ["", "bc", "abged", "abgcd", "fgbc", "afgcd", "afgedc", "abc", "abcdefg"][number]
	var strokes := {"a": [0.0, 1.22, true], "b": [0.24, 0.98, false], "c": [0.24, 0.5, false], "d": [0.0, 0.26, true],
		"e": [-0.24, 0.5, false], "f": [-0.24, 0.98, false], "g": [0.0, 0.74, true]}
	for k: String in strokes:
		if lit.contains(k):
			var e: Array = strokes[k]
			var x: float = e[0] if number != 1 else e[0] - 0.22
			Kit.box(kit, Vector3(x, e[1], 0.19), Vector3(0.6, 0.13, 0.03) if e[2] else Vector3(0.14, 0.6, 0.03), DARK,
				Basis.IDENTITY, Kit.LIT)


## 1: the great gilded cross on its cairn.
static func _cross(kit: MeshKit, rng: RandomNumberGenerator) -> void:
	for k in 7:
		var a := TAU * k / 7.0
		Kit.prism(kit, Vector3(cos(a) * 3.2, -1.0, sin(a) * 2.4), 2.2, rng.randf_range(2.0, 3.4), rng, STONE, 0.4)
	Kit.prism(kit, Vector3(0, 0, 0), 3.0, 4.6, rng, STONE, 0.45)
	var gold := Color("#f4d67c")
	Kit.box(kit, Vector3(0, 13.0, 0), Vector3(1.5, 18.0, 1.0), gold, Basis.IDENTITY, Kit.LIT)
	Kit.box(kit, Vector3(0, 17.5, 0), Vector3(8.4, 1.5, 1.0), gold, Basis.IDENTITY, Kit.LIT)
	for x: float in [-4.2, 4.2]:
		Kit.box(kit, Vector3(x, 17.5, 0), Vector3(2.0, 2.0, 1.1), gold, Basis(Vector3.BACK, PI / 4), Kit.LIT)
	Kit.box(kit, Vector3(0, 22.4, 0), Vector3(2.0, 2.0, 1.1), gold, Basis(Vector3.BACK, PI / 4), Kit.LIT)


## 2: the white chapel with the needle spire, among its larches.
static func _chapel(kit: MeshKit, _rng: RandomNumberGenerator) -> void:
	var white := Color("#dcd6b8")
	var tile := Color("#c05a40")
	Kit.house(kit, Vector3(4.0, 0.5, 0), 0.0, 12.0, 8.0, 7.0, white, tile, WINDOW)
	Kit.box(kit, Vector3(-5.0, 8.0, 0), Vector3(5.0, 19.0, 5.0), white, Basis.IDENTITY, Kit.BEDDED)
	Kit.cone(kit, Vector3(-5.0, 17.5, 0), 3.7, 14.0, 4, tile, Kit.PLAIN, PI / 4)
	Kit.box(kit, Vector3(-5.0, 32.4, 0), Vector3(0.25, 2.4, 0.25), WINDOW, Basis.IDENTITY, Kit.LIT)
	for y: float in [9.0, 14.0]:
		Kit.box(kit, Vector3(-5.0, y, 2.56), Vector3(1.4, 2.4, 0.1), WINDOW, Basis.IDENTITY, Kit.LIT)


## 3: the fall, white down a black cliff.
static func _fall(kit: MeshKit, rng: RandomNumberGenerator) -> void:
	for k in 15:
		var x := (k - 7) * 2.9 + rng.randf_range(-1.0, 1.0)
		var tall := 30.0 - absf(x) * 0.55 + rng.randf_range(-5.0, 5.0)
		Kit.prism(kit, Vector3(x, -3.0, -3.0 - rng.randf() * 3.0 - 2.0 * float(absf(x) < 4.0)), rng.randf_range(2.6, 4.0),
			maxf(tall, 6.0), rng, Color("#102a33") if k % 3 else Color("#1b3a44"), 0.55, 0.8)
	var white := Color("#e4ead2")
	var pale := Color("#9dc4bd")
	var rows := [[27.0, 1.3, -1.2], [20.0, 1.8, 0.4], [12.0, 2.4, 1.6], [3.0, 3.4, 2.8], [0.0, 5.5, 4.0]]
	for r in rows.size() - 1:
		var a: Array = rows[r]
		var b: Array = rows[r + 1]
		for strand: Array in [[-1.0, -0.35, pale], [-0.35, 0.45, white], [0.45, 1.0, pale]]:
			var bend := 0.5 * sin(r * 2.1)
			Kit.panel(kit, Vector3(strand[0] * a[1] + bend, a[0], a[2] + 1.4), Vector3(strand[1] * a[1] + bend, a[0], a[2] + 1.4),
				Vector3(strand[1] * b[1] - bend, b[0], b[2] + 1.4), Vector3(strand[0] * b[1] - bend, b[0], b[2] + 1.4),
				Vector3.BACK, strand[2], Kit.LIT)
	for k in 14:
		var p := Vector3(rng.randf_range(-7.0, 7.0), rng.randf_range(0.0, 1.6), 5.0 + rng.randf())
		var r := rng.randf_range(0.5, 1.6)
		Kit.face(kit, p + Vector3(-r, 0, 0), p + Vector3(r, 0, 0), p + Vector3(0, r, 0), Vector3.BACK, white, Kit.LIT)


## 4: the circle of standing stones.
static func _stones(kit: MeshKit, rng: RandomNumberGenerator) -> void:
	var stone := Color("#9fb1a4")
	for k in 9:
		var a := TAU * k / 9.0 + 0.3
		var h := rng.randf_range(7.0, 11.0) + (5.0 if k == 6 else 0.0)
		Kit.prism(kit, Vector3(cos(a) * 11.0, -0.5, sin(a) * 6.0), rng.randf_range(1.1, 1.7), h, rng, stone, 0.6, 0.6)
	# Two uprights and their lintel, over all.
	for x: float in [-3.4, 3.4]:
		Kit.prism(kit, Vector3(x, -0.5, -1.0), 1.7, 14.0, rng, stone, 0.75, 0.1)
	Kit.box(kit, Vector3(0, 14.8, -1.0), Vector3(11.0, 2.2, 3.0), stone, Basis(Vector3.BACK, 0.05), Kit.BEDDED)


## 5: the ruined watchtower, its window lit.
static func _tower(kit: MeshKit, rng: RandomNumberGenerator) -> void:
	var stone := Color("#b08a66")
	for k in 8:
		var a := TAU * k / 8.0
		Kit.prism(kit, Vector3(cos(a) * 6.0, -3.0, sin(a) * 5.0), 3.0, rng.randf_range(5.0, 9.0), rng, CRAG, 0.45)
	Kit.box(kit, Vector3(0, 14.0, 0), Vector3(8.0, 22.0, 8.0), stone, Basis.IDENTITY, Kit.BEDDED)
	Kit.box(kit, Vector3(0, 25.6, 0), Vector3(9.4, 1.6, 9.4), stone.darkened(0.2))
	# What is left of the top: broken merlons and one tall corner.
	for k: Array in [[-3.9, -3.9, 7.0], [-3.9, 3.9, 3.0], [3.9, 3.9, 1.8], [0.0, 3.9, 1.2], [3.9, -3.9, 4.0]]:
		Kit.box(kit, Vector3(k[0], 26.0 + k[2] * 0.5, k[1]), Vector3(1.7, k[2], 1.7), stone, Basis.IDENTITY, Kit.BEDDED)
	for w: Array in [[0.0, 20.0, 2.0, 3.4], [-1.8, 9.0, 0.7, 1.8], [2.2, 13.0, 0.7, 1.8]]:
		Kit.box(kit, Vector3(w[0], w[1], 4.05), Vector3(w[2], w[3], 0.1), WINDOW, Basis.IDENTITY, Kit.LIT)


## 6: the rock arch.
static func _arch(kit: MeshKit, rng: RandomNumberGenerator) -> void:
	var stone := Color("#86a09b")
	var prev := Vector3.ZERO
	for k in 13:
		var a := PI * k / 12.0
		var p := Vector3(-cos(a) * 14.0, sin(a) * 19.0, 0)
		if k > 0:
			var mid := (p + prev) * 0.5
			var d := p - prev
			Kit.box(kit, mid, Vector3(d.length() * 1.18, rng.randf_range(3.2, 4.6) + absf(cos(a)) * 2.0, rng.randf_range(3.4, 4.6)),
				stone if k % 3 else stone.lightened(0.12), Basis(Vector3.BACK, atan2(d.y, d.x)), Kit.BEDDED)
		prev = p
	for x: float in [-15.0, 15.0]:
		Kit.prism(kit, Vector3(x, -3.0, 0), 4.0, 9.0, rng, stone, 0.6)
		Kit.prism(kit, Vector3(x * 1.3, -3.0, 1.0), 2.4, 14.0, rng, CRAG, 0.3, 1.0)


## 7: the pennant mast below the col.
static func _mast(kit: MeshKit, rng: RandomNumberGenerator) -> void:
	for k in 6:
		var a := TAU * k / 6.0
		Kit.prism(kit, Vector3(cos(a) * 2.6, -1.0, sin(a) * 2.6), 2.0, rng.randf_range(1.5, 3.0), rng, STONE, 0.4)
	Kit.box(kit, Vector3(0, 13.0, 0), Vector3(0.7, 26.0, 0.7), DARK)
	for x: float in [-1.0, 1.0]:
		# Lines of small flags down to the ground on both sides.
		for k in range(1, 12):
			var a := Vector3(0, 25.0, 0).lerp(Vector3(x * 14.0, 0.5, 0), k / 12.0) - Vector3(0, sin(PI * k / 12.0) * 2.5, 0)
			Kit.face(kit, a + Vector3(-0.9, 0, 0), a + Vector3(0.9, 0, 0), a + Vector3(0, -2.2, 0), Vector3.BACK,
				CORAL if k % 2 == 0 else Color("#f4d67c"), Kit.LIT)
	for y: Array in [[25.5, CORAL], [20.5, Color("#f4d67c")], [15.5, CORAL]]:
		Kit.face(kit, Vector3(0.3, y[0], 0), Vector3(0.3, y[0] - 3.6, 0), Vector3(9.0, y[0] - 1.2, 0), Vector3.BACK, y[1], Kit.LIT)
