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
var rules := {}  ## World.quality_rules
var stats := {}  ## kind -> what spawn made of it
var batch := true  ## off (--no-batch): one draw call per cell and variant as put
var fades := true  ## off (--no-fades) to see what the hand-overs cost
var rng := RandomNumberGenerator.new()

var _bins := {}  # [kind, variant, begin, end, cell] -> [[Transform3D, Color]]
var _meshes := {}
var _fading := {}

## Half the width of a hand-over between levels, as a share of its distance.
const UPLOAD_BYTES := 2 << 20  ## of instances handed over between two pauses
const FADE := 0.08
## Fewer instances than this in a cell are not worth a draw call of their own.
const POOL := 48


## Whether every surface of the mesh is drawn by a shader that includes
## plants.gdshaderinc, and so can fade itself.
func _fades(mesh: Mesh) -> bool:
	if not _fading.has(mesh):
		var all := mesh.get_surface_count() > 0
		for i in mesh.get_surface_count():
			var m := mesh.surface_get_material(i) as ShaderMaterial
			all = all and m != null and m.shader.code.contains("plants.gdshaderinc")
		_fading[mesh] = all
	return _fading[mesh]


func _init(l: Landscape, p_world: World) -> void:
	land = l
	route = l.route
	world = p_world
	rng.seed = 1234


## A planting of its own for one job of World.plant_jobs, so that jobs can run
## on separate threads. `merge` puts their work together again.
func fork(job: int) -> Planting:
	var p := Planting.new(land, world)
	p.detail = detail
	p.reach = reach
	p.rng.seed = 1234 + job * 7919
	return p


func merge(other: Planting) -> void:
	for key: Array in other._bins:
		if not _bins.has(key):
			_bins[key] = []
		_bins[key].append_array(other._bins[key])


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
	spawn(parent, bake())


## Packs what was put into one buffer per cell: the form that is cached on disk
## and handed to the GPU.
func bake() -> Array:
	_clear_gantries()
	if batch:
		_pool_variants()
	if batch and fades:
		_coarsen()
	var cells := []
	for key: Array in _bins:
		var cell: Vector3i = key[4]
		var list: Array = _bins[key]
		var centre := Vector3((cell.x + 0.5) * cell.y, 0, (cell.z + 0.5) * cell.y)
		for e: Array in list:
			centre.y += (e[0] as Transform3D).origin.y / list.size()
		# Rows of the 3x4 transform, then the custom data.
		var buffer := PackedFloat32Array()
		buffer.resize(list.size() * 16)
		var o := 0
		for e: Array in list:
			var t: Transform3D = e[0]
			var p := t.origin - centre
			var c: Color = e[1]
			var row := [t.basis.x.x, t.basis.y.x, t.basis.z.x, p.x, t.basis.x.y, t.basis.y.y, t.basis.z.y, p.y,
				t.basis.x.z, t.basis.y.z, t.basis.z.z, p.z, c.r, c.g, c.b, c.a]
			for k in 16:
				buffer[o + k] = row[k]
			o += 16
		cells.append([key[0], key[1], key[2], key[3], centre, buffer, cell.y * 0.75])
	_bins.clear()
	return cells


## Takes out what stands where a race's gantries do, or hangs before them
## (Gantry.Space). What was put at one spot goes together: the levels of one
## crown, a bole and its head. Taken out in every ride, a race or not: a world
## is built once.
func _clear_gantries() -> void:
	var spaces: Array[Gantry.Space] = []
	for place: Array in Gantry.places(route):
		spaces.append(Gantry.Space.new(route, place[0], place[1], world.camera_rig().height))
	var triangles := {}  # mesh key -> its triangles' corners, three each
	var gone := {}  # origin -> true
	for key: Array in _bins:
		var mesh_key := "%s/%d" % [key[0], key[1]]
		if not _meshes.has(mesh_key):
			_meshes[mesh_key] = world.mesh(key[0], key[1])
		var mesh: Mesh = _meshes[mesh_key]
		if not mesh:
			continue
		var box := mesh.get_aabb()
		for e: Array in _bins[key]:
			var t: Transform3D = e[0]
			if gone.has(t.origin):
				continue
			for space in spaces:
				var into := space.into * t
				if not (into * box).intersects(space.around):
					continue
				if not triangles.has(mesh_key):
					triangles[mesh_key] = _corners(mesh)
				var v: PackedVector3Array = into * (triangles[mesh_key] as PackedVector3Array)
				for i in range(0, v.size(), 3):
					if space.holds(v[i], v[i + 1], v[i + 2]):
						gone[t.origin] = true
						break
	if gone.is_empty():
		return
	for key: Array in _bins.keys():
		var kept: Array = _bins[key].filter(func(e: Array) -> bool: return not gone.has((e[0] as Transform3D).origin))
		if kept.is_empty():
			_bins.erase(key)
		else:
			_bins[key] = kept


static func _corners(mesh: Mesh) -> PackedVector3Array:
	var out := PackedVector3Array()
	for k in mesh.get_surface_count():
		var a := mesh.surface_get_arrays(k)
		var v: PackedVector3Array = a[Mesh.ARRAY_VERTEX]
		var index: Variant = a[Mesh.ARRAY_INDEX]
		if index == null or index.is_empty():
			out.append_array(v)
		else:
			for i: int in index:
				out.append(v[i])
	return out


## A cell that holds only a few of both variants of a kind costs a draw call for
## each: it takes one variant, by its place.
func _pool_variants() -> void:
	for key: Array in _bins.keys():
		if key[1] != 0:
			continue
		var other := key.duplicate()
		other[1] = 1
		if not _bins.has(other) or _bins[key].size() + _bins[other].size() > POOL:
			continue
		var cell: Vector3i = key[4]
		var keeps := key if posmod(hash(Vector2i(cell.x, cell.z)), 2) == 0 else other
		var goes := other if keeps == key else key
		_bins[keeps].append_array(_bins[goes])
		_bins.erase(goes)


## A kind planted thinly in cells that are small beside the distance it is drawn
## at gets cells twice as wide, as often as that holds: fewer draw calls for a
## few more vertices. Only for meshes that fade themselves instance by
## instance, where the cell's size does not move the hand-overs.
func _coarsen() -> void:
	var groups := {}  # [kind, variant, begin, end, size] -> its keys
	for key: Array in _bins:
		var group := [key[0], key[1], key[2], key[3], (key[4] as Vector3i).y]
		if not groups.has(group):
			groups[group] = []
		groups[group].append(key)
	for group: Array in groups:
		var mesh_key := "%s/%d" % [group[0], group[1]]
		if not _meshes.has(mesh_key):
			_meshes[mesh_key] = world.mesh(group[0], group[1])
		if not _meshes[mesh_key] or not _fades(_meshes[mesh_key]):
			continue
		var keys: Array = groups[group]
		var count := 0
		for key: Array in keys:
			count += _bins[key].size()
		var end: float = group[3]
		var size: int = group[4]
		while keys.size() > 1:
			var wider := size * 2
			if not (wider <= end / 5.0 or (wider <= end / 3.0 and count < keys.size() * POOL)):
				break
			var joined := {}
			for key: Array in keys:
				var cell: Vector3i = key[4]
				var into := [key[0], key[1], key[2], key[3], Vector3i(cell.x >> 1, wider, cell.z >> 1)]
				var list: Array = _bins[key]
				_bins.erase(key)
				if joined.has(into):
					joined[into].append_array(list)
				else:
					joined[into] = list
			keys = joined.keys()
			_bins.merge(joined)
			size = wider


func spawn(parent: Node3D, cells: Array) -> void:
	var dropped: Array = rules.get("drop", [])
	# Off the main thread, the buffers are handed to the renderer a few MB a
	# frame: it takes in one frame all that waits for it.
	var paced := OS.get_thread_caller_id() != OS.get_main_thread_id()
	var sent := 0
	for e: Array in cells:
		if dropped.any(func(p: String) -> bool: return (e[0] as String).match(p)):
			continue
		var mesh_key := "%s/%d" % [e[0], e[1]]
		if not _meshes.has(mesh_key):
			_meshes[mesh_key] = world.mesh(e[0], e[1])
		if not _meshes[mesh_key]:
			continue
		var buffer: PackedFloat32Array = e[5]
		var keep := _rule("keep", e[0])
		if keep < 1.0:
			buffer = _thin(buffer, keep)
			if buffer.is_empty():
				continue
		var mm := MultiMesh.new()
		mm.transform_format = MultiMesh.TRANSFORM_3D
		mm.use_custom_data = true
		mm.mesh = _meshes[mesh_key]
		mm.instance_count = buffer.size() / 16
		mm.buffer = buffer
		sent += buffer.size() * 4
		if paced and sent > UPLOAD_BYTES:
			sent = 0
			OS.delay_msec(12)
		var node := MultiMeshInstance3D.new()
		node.multimesh = mm
		node.set_meta("kind", e[0])
		node.position = e[4]
		var far := _rule("range", e[0])
		var begin: float = e[2] * reach * far
		var end: float = e[3] * (reach if e[3] < 400.0 else 1.0) * far
		if fades and _fades(mm.mesh):
			# Each instance fades for itself in the shader, so the cell must be
			# drawn as long as any of its instances shows.
			var slack: float = e[6] if e.size() > 6 else 24.0
			node.set_instance_shader_parameter("lod_range", Vector4(begin * (1.0 - FADE), begin * (1.0 + FADE),
				end * (1.0 - FADE), end * (1.0 + FADE)))
			begin = maxf(begin * (1.0 - FADE) - slack, 0.0)
			end = end * (1.0 + FADE) + slack
		node.visibility_range_begin = begin
		node.visibility_range_end = end
		node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		parent.add_child(node)
		instances += mm.instance_count
		_count(e[0], mm)


func _rule(name: String, kind: String) -> float:
	var table: Dictionary = rules.get(name, {})
	for pattern: String in table:
		if kind.match(pattern):
			return table[pattern]
	return 1.0


## An even share of the instances of one cell.
func _thin(buffer: PackedFloat32Array, keep: float) -> PackedFloat32Array:
	var out := PackedFloat32Array()
	var due := 0.5
	for o in range(0, buffer.size(), 16):
		due += keep
		if due >= 1.0:
			due -= 1.0
			out.append_array(buffer.slice(o, o + 16))
	return out


func _count(kind: String, mm: MultiMesh) -> void:
	if not stats.has(kind):
		stats[kind] = {"cells": 0, "instances": 0, "surfaces": mm.mesh.get_surface_count(), "mesh": mm.mesh}
	var s: Dictionary = stats[kind]
	s.cells += 1
	s.instances += mm.instance_count


## `stats` with each kind's vertices and triangles. Reading a mesh back waits
## for the renderer, so it is left out of the building.
func table() -> Dictionary:
	for s: Dictionary in stats.values():
		var mesh: Mesh = s.mesh
		var verts := 0
		var tris := 0
		for i in mesh.get_surface_count():
			var a := mesh.surface_get_arrays(i)
			verts += (a[Mesh.ARRAY_VERTEX] as PackedVector3Array).size()
			var index: Variant = a[Mesh.ARRAY_INDEX]
			tris += (index.size() if index != null and index.size() > 0 else a[Mesh.ARRAY_VERTEX].size()) / 3
		s.verts = verts
		s.tris = tris * s.instances
	return stats
