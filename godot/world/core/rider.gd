class_name Rider
extends Node3D
## A road rider and bike, lofted from cross-sections. Local -z is forward, y up,
## the tyres touch y = 0. `advance` turns the wheels and pedals the legs; how he
## sits is RiderPose.
##
## Surfaces are named frame, black, shorts, jersey, stripe, skin, helmet, shoe,
## rim and shadow (a flat quad under the bike); the world supplies a material
## for each.

const WHEEL := RiderPose.WHEEL
const BB := RiderPose.BB
const REAR := RiderPose.REAR
const FRONT := RiderPose.FRONT
const PELVIS := RiderPose.PELVIS
const UPPER_ARM := RiderPose.UPPER_ARM
const FOREARM := RiderPose.FOREARM

## Share of the sides of every tube and ring: below 1 for a rider seen small.
var detail := 1.0

var pose := RiderPose.new()
## See RiderPose.
var cadence: float:
	get:
		return pose.cadence
	set(value):
		pose.cadence = value
var roll: float:
	get:
		return pose.roll
var throw: float:
	get:
		return pose.throw

var _hips: Node3D
var _arms: Array = []  # per side: [upper arm, forearm]
var _shadow_mat: ShaderMaterial
var _wheels: Array[Node3D] = []
var _legs: Array = []  # per side: [thigh, shin, foot, crank, pedal]
var _upper: Node3D  # everything above the pelvis, so it can sway
var _chainring: Node3D
var _cassette: Node3D
var _mats := {}
var _world: World


func _init(world: World) -> void:
	_world = world


func _ready() -> void:
	_bike()
	_body()
	_merge(self)
	_shadow_mat = _world.rider_shadow() as ShaderMaterial
	_silhouettes(self)
	advance(0.0, 0.0)


## The road under him: its gradient and its curvature (1/m, right positive).
func set_ride(grade: float, bend: float) -> void:
	pose.grade = grade
	pose.bend = bend


## Lays the shadow: `to_sun` in world space, on the road plane through
## `ground.origin` with `ground.basis.y` up, `amount` 0 in the shade.
func cast_shadow(to_sun: Vector3, ground: Transform3D, amount := 1.0) -> void:
	if not _shadow_mat:
		return
	_shadow_mat.set_shader_parameter("shadow_sun", shadow_sun(to_sun))
	_shadow_mat.set_shader_parameter("shadow_origin", ground.origin)
	_shadow_mat.set_shader_parameter("shadow_up", ground.basis.y.normalized())
	_shadow_mat.set_shader_parameter("shadow_amount", amount)


## Where shadows are cast from, for a sun at `to_sun`: neither so low that they
## leave the road nor so high that they hide under the wheels.
static func shadow_sun(to_sun: Vector3) -> Vector3:
	var flat := Vector2(to_sun.x, to_sun.z)
	var away := flat.normalized() if flat.length() > 0.01 else Vector2(0, 1)
	var long := clampf(flat.length() / maxf(to_sun.y, 0.05), 0.35, 1.5)
	return Vector3(away.x * long, 1.0, away.y * long).normalized()


func advance(distance: float, delta: float) -> void:
	for w in _wheels:
		w.rotation.x -= distance / WHEEL
	pose.advance(distance, delta)
	_chainring.rotation.x = -pose.angle
	var at := pose.parts()
	_hips.position = at[RiderPose.Part.HIPS].origin
	_upper.transform = at[RiderPose.Part.UPPER]
	for i in 2:
		for k in 2:
			(_arms[i][k] as Node3D).transform = at[RiderPose.Part.ARMS + 2 * i + k]
		for k in 4:
			(_legs[i][k] as Node3D).transform = at[RiderPose.Part.LEGS + 5 * i + k]
		(_legs[i][4] as Node3D).position = at[RiderPose.Part.LEGS + 5 * i + 4].origin


## The geometry alone, unmerged and in no tree, for riders drawn as a field:
## the node of each part in the order of RiderPose.Part, its meshes its
## children, their materials named by surface. The caller frees this rider.
func shape() -> Array[Node3D]:
	_bike()
	_body()
	var body := Node3D.new()
	for child in get_children():
		if child is MeshInstance3D:
			remove_child(child)
			body.add_child(child)
	# The cassette is a part of its own only for the sake of its place.
	for child: MeshInstance3D in _cassette.get_children():
		_cassette.remove_child(child)
		child.position += _cassette.position
		body.add_child(child)
	add_child(body)
	var parts: Array[Node3D] = [body, _wheels[0], _wheels[1], _chainring, _hips, _upper]
	for arm: Array in _arms:
		parts.append_array(arm)
	for leg: Array in _legs:
		parts.append_array(leg)
	return parts


# --- the bike ---------------------------------------------------------------

func _bike() -> void:
	for hub: Vector3 in [REAR, FRONT]:
		_wheels.append(_wheel(hub))
	var seat := Vector3(0, 0.80, 0.19)
	var head_top := Vector3(0, 0.83, -0.40)
	var head_low := Vector3(0, 0.69, -0.45)
	_rod(BB, seat, 0.022, 0.019, "frame")
	_rod(BB, head_low, 0.032, 0.026, "frame")
	_rod(seat + Vector3(0, -0.02, 0), head_top + Vector3(0, -0.02, 0), 0.017, 0.02, "frame")
	_rod(head_low, head_top, 0.028, 0.026, "frame")
	for x in [-1.0, 1.0]:
		var side := Vector3(0.05 * x, 0, 0)
		_rod(BB + side * 0.5, REAR + side, 0.014, 0.01, "frame")
		_rod(seat + Vector3(0.012 * x, -0.04, 0), REAR + side, 0.011, 0.009, "frame")
		_rod(head_low + Vector3(0.028 * x, 0, 0), FRONT + side, 0.019, 0.01, "frame")
		# Bars: tops, hoods and the drop.
		var top := Vector3(0.19 * x, 0.90, -0.49)
		var hood := Vector3(0.195 * x, 0.915, -0.57)
		_path([Vector3(0, 0.90, -0.49), top, hood, Vector3(0.20 * x, 0.83, -0.60),
			Vector3(0.20 * x, 0.78, -0.55), Vector3(0.20 * x, 0.775, -0.47)], 0.013, "black")
		_rod(hood + Vector3(0, -0.005, 0), hood + Vector3(0, 0.04, -0.035), 0.022, 0.016, "black")
	_rod(head_top, Vector3(0, 0.90, -0.49), 0.018, 0.016, "black")
	_rod(seat, Vector3(0, 0.93, 0.225), 0.014, 0.014, "black")
	# Saddle: wide behind, a long narrow nose.
	_loft(self, "black", [[Vector3(0, 0.945, 0.34), 0.03, 0.012], [Vector3(0, 0.95, 0.31), 0.07, 0.022],
		[Vector3(0, 0.948, 0.24), 0.052, 0.022], [Vector3(0, 0.945, 0.15), 0.022, 0.018],
		[Vector3(0, 0.94, 0.06), 0.012, 0.012]], 10)
	# Bottle, chainring, cassette, chain, rear mech.
	_rod(BB.lerp(head_low, 0.3) + Vector3(0, 0.075, 0.01), BB.lerp(head_low, 0.68) + Vector3(0, 0.075, 0.01), 0.038, 0.034, "stripe")
	_chainring = Node3D.new()
	_chainring.position = RiderPose.CHAINRING_AT
	add_child(_chainring)
	_disc(_chainring, 0.078, 0.1, "black")
	for k in 4:
		var a := PI * 0.5 * k
		_rod(Vector3.ZERO, Vector3(0, cos(a), sin(a)) * 0.085, 0.009, 0.008, "black", _chainring)
	_cassette = Node3D.new()
	_cassette.position = REAR + Vector3(0.05, 0, 0)
	add_child(_cassette)
	_disc(_cassette, 0.02, 0.055, "rim")
	for y in [1.0, -1.0]:
		_rod(BB + Vector3(0.055, 0.098 * y, 0), REAR + Vector3(0.05, 0.05 * y - (0.05 if y < 0 else 0.0), 0), 0.005, 0.005, "black")
	_rod(REAR + Vector3(0.05, -0.02, 0.0), REAR + Vector3(0.055, -0.14, 0.01), 0.014, 0.012, "black")


func _wheel(hub: Vector3) -> Node3D:
	var node := Node3D.new()
	node.position = hub
	add_child(node)
	_ring(node, WHEEL - 0.036, WHEEL, 0.015, "black")
	_ring(node, WHEEL - 0.078, WHEEL - 0.032, 0.011, "rim")
	_rod(Vector3(-0.05, 0, 0), Vector3(0.05, 0, 0), 0.016, 0.016, "black", node)
	for i in 16:
		var a := TAU * i / 16
		var flange := Vector3(0.028 if i % 2 == 0 else -0.028, 0, 0)
		_rod(flange, Vector3(0, cos(a), sin(a)) * (WHEEL - 0.07), 0.0022, 0.0022, "rim", node, 4)
	return node


# --- the rider ----------------------------------------------------------------

func _body() -> void:
	# Saddle contact and hips stay put; the trunk above sways.
	_hips = Node3D.new()
	add_child(_hips)
	_loft(_hips, "shorts", [[PELVIS + Vector3(0, -0.075, 0.035), 0.05, 0.03], [PELVIS + Vector3(0, -0.035, 0.045), 0.118, 0.072],
		[PELVIS + Vector3(0, 0.035, 0.02), 0.126, 0.092], [PELVIS + Vector3(0, 0.085, -0.03), 0.114, 0.09]], 20)
	_upper = Node3D.new()
	add_child(_upper)
	# The back, hips to neck: [centre, half width, half depth].
	var spine := [
		[Vector3(0, 1.075, 0.165), 0.122, 0.09], [Vector3(0, 1.135, 0.085), 0.112, 0.083],
		[Vector3(0, 1.165, 0.045), 0.114, 0.082], [Vector3(0, 1.185, 0.015), 0.12, 0.085],
		[Vector3(0, 1.245, -0.075), 0.145, 0.097], [Vector3(0, 1.31, -0.17), 0.178, 0.098],
		[Vector3(0, 1.345, -0.245), 0.188, 0.08], [Vector3(0, 1.365, -0.29), 0.13, 0.062],
		[Vector3(0, 1.375, -0.315), 0.058, 0.05]]
	_loft(_upper, "jersey", spine.slice(0, 3), 24)
	_loft(_upper, "stripe", spine.slice(2, 4), 24)
	_loft(_upper, "jersey", spine.slice(3, 8), 24)
	_loft(_upper, "stripe", spine.slice(7, 9), 24)  # collar
	# Neck, head, ears, hair under the helmet.
	_loft(_upper, "skin", [[Vector3(0, 1.36, -0.30), 0.052, 0.052], [Vector3(0, 1.44, -0.365), 0.047, 0.05],
		[Vector3(0, 1.49, -0.39), 0.06, 0.062]], 14)
	_ball(_upper, Vector3(0, 1.505, -0.405), Vector3(0.078, 0.09, 0.092), "skin")
	_ball(_upper, Vector3(0, 1.51, -0.385), Vector3(0.08, 0.072, 0.078), "black")
	for x in [-1.0, 1.0]:
		_ball(_upper, Vector3(0.078 * x, 1.495, -0.39), Vector3(0.014, 0.026, 0.018), "skin")
		_rod(Vector3(0.082 * x, 1.52, -0.45), Vector3(0.084 * x, 1.51, -0.385), 0.006, 0.005, "black", _upper, 5)
	# Helmet: a tapered shell, a dark rim below, vents along the top.
	var shell := [[Vector3(0, 1.545, -0.505), 0.02, 0.012], [Vector3(0, 1.557, -0.48), 0.088, 0.05],
		[Vector3(0, 1.572, -0.43), 0.114, 0.07], [Vector3(0, 1.57, -0.37), 0.108, 0.068],
		[Vector3(0, 1.55, -0.32), 0.07, 0.042], [Vector3(0, 1.532, -0.285), 0.012, 0.008]]
	_loft(_upper, "helmet", shell, 20)
	for x: float in [-0.052, 0.0, 0.052]:
		var lift := 0.0 if x == 0.0 else -0.014
		_path([Vector3(x * 0.8, 1.600 + lift, -0.465), Vector3(x, 1.631 + lift, -0.42), Vector3(x, 1.627 + lift, -0.365),
			Vector3(x * 0.75, 1.590 + lift, -0.32)], 0.012, "black", _upper)
	_path([Vector3(-0.092, 1.53, -0.43), Vector3(-0.088, 1.525, -0.355), Vector3(0, 1.525, -0.29),
		Vector3(0.088, 1.525, -0.355), Vector3(0.092, 1.53, -0.43)], 0.009, "black", _upper)
	for x in [-1.0, 1.0]:
		var upper := Node3D.new()
		var fore := Node3D.new()
		add_child(upper)
		add_child(fore)
		_loft(upper, "jersey", [_at(-0.05, 0.045, 0.045), _at(0.0, 0.064, 0.062), _at(0.09, 0.048, 0.048),
			_at(0.165, 0.043, 0.043)], 14)
		_loft(upper, "stripe", [_at(0.165, 0.045, 0.045), _at(0.19, 0.043, 0.043)], 14)
		_loft(upper, "skin", [_at(0.185, 0.04, 0.04), _at(UPPER_ARM, 0.036, 0.036), _at(UPPER_ARM + 0.02, 0.02, 0.02)], 12)
		_loft(fore, "skin", [_at(-0.015, 0.025, 0.025), _at(0.07, 0.041, 0.041), _at(FOREARM * 0.85, 0.024, 0.026)], 12)
		_loft(fore, "black", [_at(FOREARM * 0.82, 0.028, 0.03), _at(FOREARM, 0.036, 0.04), _at(FOREARM + 0.045, 0.02, 0.022)], 10)
		_arms.append([upper, fore])
	for i in 2:
		var thigh := Node3D.new()
		var shin := Node3D.new()
		var foot := Node3D.new()
		var crank := Node3D.new()
		var pedal := Node3D.new()
		for n: Node3D in [thigh, shin, foot, crank, pedal]:
			add_child(n)
		# Limbs run along local +y from their upper joint.
		_loft(thigh, "shorts", [_at(-0.03, 0.07, 0.072), _at(0.08, 0.08, 0.086), _at(0.22, 0.066, 0.072),
			_at(0.34, 0.052, 0.056)], 16)
		_loft(thigh, "stripe", [_at(0.34, 0.054, 0.058), _at(0.37, 0.052, 0.056)], 16)
		_loft(thigh, "skin", [_at(0.37, 0.048, 0.052), _at(0.45, 0.042, 0.048), _at(0.475, 0.02, 0.022)], 14)
		_loft(shin, "skin", [_at(-0.025, 0.022, 0.025), _at(0.02, 0.042, 0.047), _at(0.11, 0.05, 0.06, 0.012),
			_at(0.21, 0.041, 0.048, 0.008), _at(0.32, 0.027, 0.029)], 14)
		_loft(shin, "stripe", [_at(0.32, 0.031, 0.033), _at(0.45, 0.029, 0.031)], 14)  # sock
		_loft(foot, "shoe", [[Vector3(0, 0.07, 0.125), 0.02, 0.02], [Vector3(0, 0.068, 0.095), 0.044, 0.045],
			[Vector3(0, 0.052, 0.02), 0.047, 0.036], [Vector3(0, 0.035, -0.055), 0.046, 0.022],
			[Vector3(0, 0.028, -0.115), 0.02, 0.012]], 14)
		_loft(foot, "black", [[Vector3(0, 0.022, 0.1), 0.036, 0.008], [Vector3(0, 0.02, -0.1), 0.038, 0.007]], 10)
		_rod(Vector3.ZERO, Vector3(0, 1, 0), 0.015, 0.012, "black", crank)
		_rod(Vector3(-0.045, 0, 0), Vector3(0.045, 0, 0), 0.012, 0.012, "rim", pedal)
		_legs.append([thigh, shin, foot, crank, pedal])


## A ring of a limb, `y` down it; `back` shifts the muscle behind the bone.
func _at(y: float, rx: float, rz: float, back := 0.0) -> Array:
	return [Vector3(0, y, back), rx, rz]


# --- meshes -------------------------------------------------------------------

func _mat(name: String) -> Material:
	if not _mats.has(name):
		_mats[name] = _world.rider_material(name)
	return _mats[name]


func _mesh(mesh: Mesh, mat: String, parent: Node3D) -> MeshInstance3D:
	var mi := MeshInstance3D.new()
	mi.mesh = mesh
	mi.material_override = _mat(mat)
	parent.add_child(mi)
	return mi


func _sides(full: int) -> int:
	return full if detail >= 1.0 else maxi(roundi(full * detail), 3)


## A skin over elliptical rings [centre, half width, half depth], each square to
## the path through the centres, closed at both ends.
func _loft(parent: Node3D, mat: String, rings: Array, sides: int) -> MeshInstance3D:
	sides = _sides(sides)
	var v := PackedVector3Array()
	var nor := PackedVector3Array()
	var idx := PackedInt32Array()
	var all := [[rings[0][0], 0.0, 0.0]] + rings + [[rings[-1][0], 0.0, 0.0]]
	var n := rings.size()
	for j in all.size():
		var r := clampi(j - 1, 0, n - 1)
		var t: Vector3 = (rings[mini(r + 1, n - 1)][0] - rings[maxi(r - 1, 0)][0]).normalized()
		var side := Vector3.RIGHT - t * t.x
		side = side.normalized() if side.length() > 0.1 else (Vector3.UP - t * t.y).normalized()
		var deep := side.cross(t)
		# How fast the radius grows along the path tilts the normal.
		var run: float = maxf(rings[mini(r + 1, n - 1)][0].distance_to(rings[maxi(r - 1, 0)][0]), 0.001)
		var grow: float = (rings[mini(r + 1, n - 1)][1] + rings[mini(r + 1, n - 1)][2]
			- rings[maxi(r - 1, 0)][1] - rings[maxi(r - 1, 0)][2]) * 0.5 / run
		for k in sides:
			var a := TAU * k / sides
			var c: Vector3 = all[j][0]
			v.append(c + side * cos(a) * all[j][1] + deep * sin(a) * all[j][2])
			var out: Vector3 = (side * cos(a) / maxf(rings[r][1], 0.001) + deep * sin(a) / maxf(rings[r][2], 0.001)).normalized()
			if j == 0:
				nor.append(-t)
			elif j == all.size() - 1:
				nor.append(t)
			else:
				nor.append((out - t * grow).normalized())
	for j in all.size() - 1:
		for k in sides:
			var a := j * sides + k
			var b := j * sides + (k + 1) % sides
			idx.append_array([a, b, b + sides, a, b + sides, a + sides])
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = v
	arrays[Mesh.ARRAY_NORMAL] = nor
	arrays[Mesh.ARRAY_INDEX] = idx
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	return _mesh(mesh, mat, parent)


## A straight tube.
func _rod(a: Vector3, b: Vector3, ra: float, rb: float, mat: String, parent: Node3D = self, sides := 10) -> void:
	_loft(parent, mat, [[a, ra, ra], [b, rb, rb]], sides)


func _path(points: Array, radius: float, mat: String, parent: Node3D = self) -> void:
	var rings := []
	for p: Vector3 in points:
		rings.append([p, radius, radius])
	_loft(parent, mat, rings, 8)


func _ball(parent: Node3D, at: Vector3, radius: Vector3, mat: String) -> void:
	var m := SphereMesh.new()
	m.radius = 1.0
	m.height = 2.0
	m.radial_segments = _sides(16)
	m.rings = _sides(10)
	var mi := _mesh(m, mat, parent)
	mi.position = at
	mi.scale = radius


func _disc(parent: Node3D, inner: float, outer: float, mat: String) -> void:
	_ring(parent, inner, outer, 0.004, mat)


## A flat or deep ring in the y-z plane.
func _ring(parent: Node3D, inner: float, outer: float, half: float, mat: String) -> void:
	var v := PackedVector3Array()
	var nor := PackedVector3Array()
	var idx := PackedInt32Array()
	var mid := (inner + outer) * 0.5
	var profile := [Vector2(outer, 0), Vector2(mid, half), Vector2(inner, 0), Vector2(mid, -half)]
	var seg := _sides(48)
	for i in seg:
		var a := TAU * i / seg
		var d := Vector3(0, cos(a), sin(a))
		for p: Vector2 in profile:
			v.append(d * p.x + Vector3(p.y, 0, 0))
			nor.append((d * (p.x - mid) + Vector3(p.y * 2.0, 0, 0)).normalized())
	for i in seg:
		for k in 4:
			var a := i * 4 + k
			var b := i * 4 + (k + 1) % 4
			var c := ((i + 1) % seg) * 4 + (k + 1) % 4
			var e := ((i + 1) % seg) * 4 + k
			idx.append_array([a, b, c, a, c, e])
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = v
	arrays[Mesh.ARRAY_NORMAL] = nor
	arrays[Mesh.ARRAY_INDEX] = idx
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	_mesh(mesh, mat, parent)


## One mesh instance per moving part, with one surface per material, instead of
## one for every rod and ball: a third of the draw calls.
func _merge(part: Node3D) -> void:
	var groups := {}  # material -> [vertices, normals, indices]
	for child in part.get_children():
		if not child is MeshInstance3D:
			_merge(child)
			continue
		var mi := child as MeshInstance3D
		if not groups.has(mi.material_override):
			groups[mi.material_override] = [PackedVector3Array(), PackedVector3Array(), PackedInt32Array()]
		var g: Array = groups[mi.material_override]
		var source: Array = (mi.mesh.get_mesh_arrays() if mi.mesh is PrimitiveMesh else mi.mesh.surface_get_arrays(0))
		var first: int = g[0].size()
		var turn := mi.transform.basis.inverse().transposed()
		for p: Vector3 in source[Mesh.ARRAY_VERTEX]:
			g[0].append(mi.transform * p)
		for n: Vector3 in source[Mesh.ARRAY_NORMAL]:
			g[1].append((turn * n).normalized())
		for i: int in source[Mesh.ARRAY_INDEX]:
			g[2].append(first + i)
		part.remove_child(mi)
		mi.free()
	if groups.is_empty():
		return
	var mesh := ArrayMesh.new()
	for material: Material in groups:
		var arrays := []
		arrays.resize(Mesh.ARRAY_MAX)
		arrays[Mesh.ARRAY_VERTEX] = groups[material][0]
		arrays[Mesh.ARRAY_NORMAL] = groups[material][1]
		arrays[Mesh.ARRAY_INDEX] = groups[material][2]
		mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
		mesh.surface_set_material(mesh.get_surface_count() - 1, material)
	var merged := MeshInstance3D.new()
	merged.mesh = mesh
	part.add_child(merged)
	part.move_child(merged, 0)
	var all := PackedVector3Array()
	var index := PackedInt32Array()
	for material: Material in groups:
		var first := all.size()
		all.append_array(groups[material][0])
		for i: int in groups[material][2]:
			index.append(first + i)
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = all
	arrays[Mesh.ARRAY_INDEX] = index
	var flat := ArrayMesh.new()
	flat.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	merged.set_meta("silhouette", flat)


## A second instance of every part's mesh, drawn by the shadow's material.
func _silhouettes(part: Node3D) -> void:
	if not _shadow_mat:
		return
	for child in part.get_children():
		if child.has_meta("silhouette"):
			var shade := MeshInstance3D.new()
			shade.mesh = child.get_meta("silhouette")
			shade.material_override = _shadow_mat
			shade.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
			shade.extra_cull_margin = 4.0  # it lies away from its mesh
			# Beside the mesh, after it, and moving with its part.
			part.add_child(shade)
		elif child is Node3D and not child is MeshInstance3D:
			_silhouettes(child)
