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
	for k in 16:
		var a := TAU * k / 16.0
		var out := 17.0 if k % 2 == 0 else 10.0
		Kit.prism(kit, Vector3(cos(a) * out, -6.0, sin(a) * out * 0.8), rng.randf_range(6.0, 9.0),
			rng.randf_range(36.0, 56.0) + (16.0 if k % 2 == 1 else 0.0), rng, CRAG)
	Kit.prism(kit, Vector3(0, -6.0, 0), 15.0, 67.0, rng, CRAG)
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
	# The hairpins, one by one: a thing on the outside of each turn.
	var turn := 0
	for i in 7:
		var east := 1.0 if i % 2 == 0 else -1.0
		var half: float = [330.0, 320.0, 300.0, 310.0, 285.0, 265.0, 240.0][i]
		var apex := Vector2(east * (half * 0.86 + 52.0), -255.0 - i * 145.0 - 72.5)
		s = _s_of(land, apex.x, apex.y)
		# Outside of the bend is away from the next leg: further east or west.
		var out := 1.0 if land.route.right(s).x * east > 0.0 else -1.0
		spot = _spot(land, s, out, 13.0)
		kit = MeshKit.new()
		match turn % 7:
			0:  # A wayside cross.
				Kit.box(kit, Vector3(0, 3.0, 0), Vector3(0.45, 6.4, 0.45), GOLD)
				Kit.box(kit, Vector3(0, 4.6, 0), Vector3(2.6, 0.45, 0.45), GOLD)
				Kit.cone(kit, Vector3(0, -0.2, 0), 1.6, 1.2, 6, STONE, Kit.BEDDED)
			1:  # A lit hut.
				Kit.house(kit, Vector3.ZERO, 0.0, 8.0, 5.5, 3.4, STONE, ROOF, WINDOW)
			2:  # The old fir, far taller than its neighbours.
				var fir := Kit.fir(Color("#12303a"), 17, 11, 7)
				_add(parent, fir, mat, spot[0] + Vector3(0, -0.5, 0))
				(parent.get_child(parent.get_child_count() - 1) as MeshInstance3D).scale = Vector3(30, 26, 30)
			3:  # A chapel with a needle spire.
				Kit.house(kit, Vector3.ZERO, 0.0, 6.0, 4.5, 3.6, STONE, ROOF, WINDOW)
				Kit.box(kit, Vector3(-4.0, 3.5, 0), Vector3(2.2, 7.6, 2.2), PALE)
				Kit.cone(kit, Vector3(-4.0, 7.2, 0), 1.7, 6.0, 4, ROOF, Kit.PLAIN, PI / 4)
				Kit.box(kit, Vector3(-4.0, 5.8, 1.14), Vector3(0.7, 1.2, 0.05), WINDOW, Basis.IDENTITY, Kit.LIT)
			4:  # Standing stones.
				for k in 5:
					var h := rng.randf_range(2.0, 4.8)
					Kit.box(kit, Vector3(k * 2.4 - 5.0, h * 0.5 - 0.4, rng.randf_range(-1.0, 1.0)), Vector3(1.0, h, 0.6), STONE,
						Basis(Vector3.UP, rng.randf_range(-0.5, 0.5)) * Basis(Vector3.BACK, rng.randf_range(-0.14, 0.14)), Kit.BEDDED)
			5:  # A tall cairn with a line of pennants.
				var y := 0.0
				for r: float in [2.2, 1.7, 1.3, 0.9, 0.6]:
					Kit.box(kit, Vector3(0, y + r * 0.3, 0), Vector3(r * 1.6, r * 0.62, r * 1.5), STONE,
						Basis(Vector3.UP, rng.randf() * TAU), Kit.BEDDED)
					y += r * 0.6
				Kit.box(kit, Vector3(0, y + 1.5, 0), Vector3(0.2, 3.0, 0.2), DARK)
				for k in 8:
					var a := Vector3(0, y + 3.0, 0).lerp(Vector3(7.0, 0.6, 1.0), k / 8.0)
					Kit.face(kit, a, a + Vector3(0.6, -0.08, 0), a + Vector3(0.3, -0.75, 0), Vector3.BACK,
						CORAL if k % 2 == 0 else GOLD)
			6:  # An arch of stone beside the road.
				for x: float in [-3.0, 3.0]:
					Kit.box(kit, Vector3(x, 2.4, 0), Vector3(1.4, 5.4, 1.4), STONE, Basis.IDENTITY, Kit.BEDDED)
				Kit.box(kit, Vector3(0, 5.6, 0), Vector3(8.2, 1.2, 1.6), PALE)
				Kit.box(kit, Vector3(0, 6.6, 0), Vector3(0.9, 0.9, 0.9), WINDOW, Basis.IDENTITY, Kit.LIT)
		if turn % 7 != 2:
			_add(parent, kit, mat, spot[0], spot[1])
			(parent.get_child(parent.get_child_count() - 1) as MeshInstance3D).scale = Vector3.ONE * 1.15
		turn += 1
