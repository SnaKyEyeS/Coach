class_name Planting
extends RefCounted
## The toolbox a world plants with. Everything is drawn with MultiMeshes in
## square cells, each with its own distance range.

var land: Landscape
var route: Route
var world: World
var detail := 1.0  ## density of ground plants, a cost knob
var reach := 1.0  ## scales how far things are drawn, a cost knob
var instances := 0
var rng := RandomNumberGenerator.new()

var _bins := {}  # [kind, variant, begin, end, cell] -> [[Transform3D, Color]]
var _meshes := {}


func _init(l: Landscape, p_world: World) -> void:
	land = l
	route = l.route
	world = p_world
	rng.seed = 1234


func xform(p: Vector3, scale: Vector3, yaw: float, lean := Vector3.ZERO) -> Transform3D:
	var b := Basis(Vector3.UP, yaw) * Basis.from_scale(scale)
	if lean != Vector3.ZERO:
		b = Basis(Vector3.UP.cross(lean).normalized(), lean.length()) * b
	return Transform3D(b, p)


## One instance of world.mesh(kind), drawn between `begin` and `end` metres from
## the camera, grouped in cells of `cell` metres. `custom` reaches the shader as
## INSTANCE_CUSTOM.
func put(kind: String, t: Transform3D, cell: int, begin: float, end: float, custom := Color(0.5, 0, 0, 0)) -> void:
	var key := [kind, rng.randi() % 2, begin, end,
		Vector3i(floori(t.origin.x / cell), cell, floori(t.origin.z / cell))]
	if not _bins.has(key):
		_bins[key] = []
	_bins[key].append([t, custom])


func at(s: float, side: float, d: float) -> Vector3:
	var p := route.point(s) + route.right(s) * side * d
	p.y = land.height(p.x, p.z)
	return p


func clear_of_road(p: Vector3, d: float) -> bool:
	return route.nearest(p.x, p.z, d + 4.0)[0] > d


func pick(list: Array) -> Variant:
	return list[rng.randi() % list.size()]


## The part of the map with something in it, `margin` metres inside its edge.
func area(margin: float) -> Rect2:
	var lo := land.origin + Vector2(margin, margin)
	var hi := land.origin + Vector2(land.size) * Landscape.GRID - Vector2(margin, margin)
	return Rect2(lo, hi - lo)


func multimesh(parent: Node3D, mesh: Mesh, mat: Material, list: Array[Transform3D], margin := 0.0) -> void:
	var mm := MultiMesh.new()
	mm.transform_format = MultiMesh.TRANSFORM_3D
	mm.mesh = mesh
	mm.instance_count = list.size()
	for i in list.size():
		mm.set_instance_transform(i, list[i])
	var node := MultiMeshInstance3D.new()
	node.multimesh = mm
	node.material_override = mat
	node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	node.extra_cull_margin = margin
	parent.add_child(node)


func flush(parent: Node3D) -> void:
	for key: Array in _bins:
		var mesh_key := "%s/%d" % [key[0], key[1]]
		if not _meshes.has(mesh_key):
			_meshes[mesh_key] = world.mesh(key[0], key[1])
		var cell: Vector3i = key[4]
		var list: Array = _bins[key]
		var centre := Vector3((cell.x + 0.5) * cell.y, 0, (cell.z + 0.5) * cell.y)
		for e: Array in list:
			centre.y += (e[0] as Transform3D).origin.y / list.size()
		var mm := MultiMesh.new()
		mm.transform_format = MultiMesh.TRANSFORM_3D
		mm.use_custom_data = true
		mm.mesh = _meshes[mesh_key]
		mm.instance_count = list.size()
		for i in list.size():
			var t: Transform3D = list[i][0]
			t.origin -= centre
			mm.set_instance_transform(i, t)
			mm.set_instance_custom_data(i, list[i][1])
		var node := MultiMeshInstance3D.new()
		node.multimesh = mm
		node.position = centre
		node.visibility_range_begin = key[2] * reach
		node.visibility_range_end = key[3] * (reach if key[3] < 400.0 else 1.0)
		node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		parent.add_child(node)
		instances += list.size()
	_bins.clear()
