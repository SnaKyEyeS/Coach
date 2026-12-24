extends Terrain
## Flat land instead of core's hills: a sheet to the horizon that follows the
## eye, the dyke and canal along the route, their water and the tree lines at
## the edge of the world. Built directly, without worker jobs.

const Section := preload("section.gd")
const ROW := 4.0
const CHUNK_ROWS := 40
const Batch := preload("../../kits/paintedsky/batch.gd")

var section: Section


func begin(_cached: Array = []) -> void:
	pass


func done() -> bool:
	return true


func progress() -> float:
	return 1.0


func arrays() -> Array:
	return []


func finish(parent: Node3D) -> void:
	_far_land(parent)
	var bank: Material = world.ground_material(land)
	var rows := ceili(route.length / ROW) + 1
	var start := 0
	while start < rows - 1:
		var count := mini(CHUNK_ROWS, rows - 1 - start) + 1
		for side: float in [-1.0, 1.0]:
			_strip_mesh(parent, bank, side, start, count)
		_water(parent, start, count)
		start += CHUNK_ROWS
	_road(parent)
	_side_channels(parent)
	# Built in short pieces, drawn in long ones: a draw call for each material
	# in each square, not for every 160 m of bank, water and road.
	Batch.weld(parent, parent.get_children().filter(func(n: Node) -> bool:
		return n is MeshInstance3D and n.material_override != null and n.mesh is ArrayMesh), 560.0)
	_horizon(parent)


func _far_land(parent: Node3D) -> void:
	var plane := PlaneMesh.new()
	plane.size = Vector2(9000, 9000)
	plane.subdivide_width = 24
	plane.subdivide_depth = 24
	plane.custom_aabb = AABB(Vector3(-1e5, -10, -1e5), Vector3(2e5, 20, 2e5))
	var mi := MeshInstance3D.new()
	mi.mesh = plane
	mi.material_override = world.far_material()
	mi.position.y = -0.06
	parent.add_child(mi)


## Rows run before the start and past the end, so the land does not stop there.
func _row_s(r: int) -> float:
	return r * ROW


func _strip_mesh(parent: Node3D, mat: Material, side: float, start: int, count: int) -> void:
	var v := PackedVector3Array()
	var nor := PackedVector3Array()
	var col := PackedColorArray()
	var uv := PackedVector2Array()
	var idx := PackedInt32Array()
	var w := 0
	for r in count:
		var s := minf(_row_s(start + r), route.length)
		var centre := route.point(s)
		var right := route.right(s) * side
		var rows := section.profile(s, side)
		w = rows.size()
		for row: Array in rows:
			var p := centre + right * float(row[0])
			p.y = row[1]
			v.append(p)
			nor.append(Vector3.UP)
			col.append(Color(row[2], row[3], 0, 1))
			uv.append(Vector2(row[0], s))
	for r in count - 1:
		for k in w - 1:
			var a := r * w + k
			if side > 0.0:
				idx.append_array([a, a + w, a + w + 1, a, a + w + 1, a + 1])
			else:
				idx.append_array([a, a + w + 1, a + w, a, a + 1, a + w + 1])
	_instance(parent, _mesh(v, nor, col, uv, idx), mat)


func _ribbon(parent: Node3D, mat: Material, a: PackedVector3Array, b: PackedVector3Array, along: PackedFloat32Array) -> void:
	var v := PackedVector3Array()
	var nor := PackedVector3Array()
	var uv := PackedVector2Array()
	var uv2 := PackedVector2Array()
	var idx := PackedInt32Array()
	for i in a.size():
		var width := a[i].distance_to(b[i])
		v.append(a[i])
		v.append(b[i])
		uv.append(Vector2(0, along[i]))
		uv.append(Vector2(width, along[i]))
		uv2.append(Vector2(width, 0))
		uv2.append(Vector2(width, 0))
		nor.append(Vector3.UP)
		nor.append(Vector3.UP)
	for i in a.size() - 1:
		var k := i * 2
		idx.append_array([k, k + 2, k + 3, k, k + 3, k + 1])
	# UV2.y: the compass heading of "across", for what the water mirrors.
	for i in a.size():
		var d := b[i] - a[i]
		var heading := Vector2(atan2(d.z, d.x), 0).x
		uv2[i * 2].y = heading
		uv2[i * 2 + 1].y = heading
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = v
	arrays[Mesh.ARRAY_NORMAL] = nor
	arrays[Mesh.ARRAY_TEX_UV] = uv
	arrays[Mesh.ARRAY_TEX_UV2] = uv2
	arrays[Mesh.ARRAY_INDEX] = idx
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	var mi := MeshInstance3D.new()
	mi.mesh = mesh
	mi.material_override = mat
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	parent.add_child(mi)


func _water(parent: Node3D, start: int, count: int) -> void:
	var a := PackedVector3Array()
	var b := PackedVector3Array()
	var along := PackedFloat32Array()
	var da := PackedVector3Array()
	var db := PackedVector3Array()
	var dalong := PackedFloat32Array()
	var water: Material = world.water_material()
	var ditch: Material = world.ditch_material()
	var last_side := section.canal_side(minf(_row_s(start), route.length))
	for r in count:
		var s := minf(_row_s(start + r), route.length)
		var centre := route.point(s)
		centre.y = 0.0
		var side := section.canal_side(s)
		var right := route.right(s) * side
		var c := section.canal(s)
		# Where the canal crosses over, the side channel takes it under the road.
		if side != last_side:
			if a.size() > 1:
				_ribbon(parent, water, a, b, along)
			if da.size() > 1:
				_ribbon(parent, ditch, da, db, dalong)
			a = PackedVector3Array()
			b = PackedVector3Array()
			along = PackedFloat32Array()
			da = PackedVector3Array()
			db = PackedVector3Array()
			dalong = PackedFloat32Array()
			last_side = side
		a.append(centre + right * (c.x - 0.1) + Vector3(0, Section.WATER, 0))
		b.append(centre + right * (c.x + c.y + 0.1) + Vector3(0, Section.WATER, 0))
		along.append(s)
		var f := section.foot(s)
		if section.has_ditch(s):
			da.append(centre - right * (f + 2.85) + Vector3(0, Section.DITCH, 0))
			db.append(centre - right * (f + 1.1) + Vector3(0, Section.DITCH, 0))
			dalong.append(s)
		elif da.size() > 1:
			_ribbon(parent, ditch, da, db, dalong)
			da = PackedVector3Array()
			db = PackedVector3Array()
			dalong = PackedFloat32Array()
		else:
			da.clear()
			db.clear()
			dalong.clear()
	if a.size() > 1:
		_ribbon(parent, water, a, b, along)
	if da.size() > 1:
		_ribbon(parent, ditch, da, db, dalong)


## The channel under each bridge, running off across the polder between low
## banks, to join the canal.
func _side_channels(parent: Node3D) -> void:
	var water: Material = world.water_material()
	var bank: Material = world.ground_material(land)
	for bridge: float in route.data.bridges:
		var centre := route.point(bridge)
		centre.y = 0.0
		var side := section.canal_side(bridge - 8.0)
		var crossing := side != section.canal_side(bridge + 8.0)
		var right := route.right(bridge) * side
		var fwd := route.forward(bridge)
		var a := PackedVector3Array()
		var b := PackedVector3Array()
		var along := PackedFloat32Array()
		var c := section.canal(bridge)
		# To the canal on its side; to both where the canal crosses the road.
		var reach := c.x + c.y if crossing else c.x + 0.5
		var x := -(c.x + c.y) if crossing else -220.0
		while true:
			var at := centre + right * x + Vector3(0, Section.WATER - 0.02, 0)
			a.append(at - fwd * 5.0)
			b.append(at + fwd * 5.0)
			along.append(x)
			if x >= reach:
				break
			x = minf(x + 10.0, reach)
		_ribbon(parent, water, a, b, along)
		if crossing:
			continue
		for edge: float in [-1.0, 1.0]:
			var v := PackedVector3Array()
			var nor := PackedVector3Array()
			var col := PackedColorArray()
			var uv := PackedVector2Array()
			var idx := PackedInt32Array()
			var cross := [[4.7, 0.0, 1.0], [5.4, 0.85, 0.0], [7.0, 0.8, 0.0], [9.5, -0.04, 0.0]]
			var n := 0
			x = -220.0
			while x <= -5.0:
				for row: Array in cross:
					var p := centre + right * x + fwd * edge * float(row[0])
					p.y = row[1]
					v.append(p)
					nor.append(Vector3.UP)
					col.append(Color(1, row[2], 0, 1))
					uv.append(Vector2(row[0], x))
				n += 1
				x += 5.0
			for r in n - 1:
				for k in 3:
					var i := r * 4 + k
					idx.append_array([i, i + 4, i + 5, i, i + 5, i + 1])
			_instance(parent, _mesh(v, nor, col, uv, idx), bank)


func _horizon(parent: Node3D) -> void:
	# [radius, height, colour, dark, share of crest that is wood]
	var layers := [
		[1100.0, 17.0, "#52683f", "#3f5434", 0.34], [2000.0, 28.0, "#5f7c66", "#52705f", 0.5],
		[3600.0, 46.0, "#7d9697", "#738d91", 0.7]]
	for l in layers.size():
		var radius: float = layers[l][0]
		var v := PackedVector3Array()
		var nor := PackedVector3Array()
		var uv := PackedVector2Array()
		var idx := PackedInt32Array()
		var segs := 180
		for i in segs + 1:
			var a := TAU * i / segs
			var p := Vector3(cos(a), 0, sin(a)) * radius
			v.append(p + Vector3(0, -6, 0))
			v.append(p + Vector3(0, layers[l][1], 0))
			uv.append(Vector2(float(i) / segs, 0))
			uv.append(Vector2(float(i) / segs, 1))
			nor.append(Vector3.UP)
			nor.append(Vector3.UP)
		for i in segs:
			var a := i * 2
			idx.append_array([a, a + 1, a + 3, a, a + 3, a + 2])
		var mat: ShaderMaterial = world.horizon_material(Color(layers[l][2]), Color(layers[l][3]), l, layers[l][4])
		var mesh := _mesh(v, nor, PackedColorArray(), uv, idx)
		mesh.custom_aabb = AABB(Vector3(-1e5, -10, -1e5), Vector3(2e5, 200, 2e5))
		_instance(parent, mesh, mat)
