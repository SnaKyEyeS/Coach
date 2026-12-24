extends Terrain
## The ground in square tiles, finer near the road, the tarns' water and the road.

const TILE := 192.0

## Tiles to a side of the squares that are drawn in one piece: tile by tile the
## ground is far more draw calls than triangles.
const JOIN := 3

var _squares: Array = []  # each a list of [origin, step]


func begin(cached: Array = []) -> void:
	if not cached.is_empty():
		_built = cached
		return
	var reach: float = land.REACH
	var side := ceili(reach * 2.0 / TILE)
	var squares := {}
	for cz in side:
		for cx in side:
			var o := land.origin + Vector2(cx, cz) * TILE
			var mid := o + Vector2(TILE, TILE) * 0.5
			var d: float = route.nearest(mid.x, mid.y, 620.0)[0]
			var key := Vector2i(cx / JOIN, cz / JOIN)
			if not squares.has(key):
				squares[key] = []
			squares[key].append([o, 3.0 if d < 165.0 else 8.0 if d < 560.0 else 32.0])
	_squares = squares.values()
	_built.resize(_squares.size())
	_group = WorkerThreadPool.add_group_task(func(i: int) -> void: _built[i] = _square(_squares[i]), _squares.size())


func progress() -> float:
	if _group < 0:
		return 1.0
	return float(WorkerThreadPool.get_group_processed_element_count(_group)) / _squares.size()


func arrays() -> Array:
	return _built


func finish(parent: Node3D) -> void:
	if _group >= 0:
		WorkerThreadPool.wait_for_group_task_completion(_group)
		_group = -1  # spent: nothing may ask after it again
	_ground = world.ground_material(land)
	for r: Array in _built:
		_instance(parent, _mesh(r[0], r[1], r[2], PackedVector2Array(), r[3]), _ground)
	_road(parent)
	for n in land.lakes.size():
		var lake: Array = land.lakes[n]
		var plane := PlaneMesh.new()
		plane.size = Vector2.ONE * maxf(lake[2], lake[3]) * 2.6
		var mi := MeshInstance3D.new()
		mi.mesh = plane
		mi.material_override = world.lake_material(n)
		mi.position = Vector3(lake[0], lake[4], lake[1])
		parent.add_child(mi)
	for t: Dictionary in land.torrents:
		_torrent(parent, t.line)


## The water of a torrent: a ribbon lying in its bed. UV = (across -1..1, m down).
func _torrent(parent: Node3D, line: Array) -> void:
	var v := PackedVector3Array()
	var uv := PackedVector2Array()
	var idx := PackedInt32Array()
	var run := 0.0
	var last := Vector2(line[0][0], line[0][1])
	for i in line.size() - 1:
		var a := Vector2(line[i][0], line[i][1])
		var b := Vector2(line[i + 1][0], line[i + 1][1])
		var side := (b - a).normalized().orthogonal()
		for k in 8:
			var p := a.lerp(b, k / 8.0)
			run += p.distance_to(last)
			last = p
			var y: float = land.height(p.x, p.y) + 0.45
			for e in [-1.0, 1.0]:
				var q: Vector2 = p + side * e * 4.2
				v.append(Vector3(q.x, y, q.y))
				uv.append(Vector2(e, run))
	for i in v.size() / 2 - 1:
		var a := i * 2
		idx.append_array([a, a + 1, a + 3, a, a + 3, a + 2])
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = v
	arrays[Mesh.ARRAY_TEX_UV] = uv
	arrays[Mesh.ARRAY_INDEX] = idx
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	var mi := MeshInstance3D.new()
	mi.mesh = mesh
	mi.material_override = world.torrent_material()
	parent.add_child(mi)


func _square(tiles: Array) -> Array:
	var v := PackedVector3Array()
	var nor := PackedVector3Array()
	var col := PackedColorArray()
	var idx := PackedInt32Array()
	for t: Array in tiles:
		var tile := _tile(t[0], t[1])
		var first := v.size()
		v.append_array(tile[0])
		nor.append_array(tile[1])
		col.append_array(tile[2])
		for k: int in tile[3]:
			idx.append(first + k)
	return [v, nor, col, idx]


## Vertex colour: r scree, g closeness to a lake shore.
func _tile(o: Vector2, step: float) -> Array:
	var n := int(TILE / step) + 1
	var w := n + 2
	var h := PackedFloat32Array()
	h.resize(w * w)
	for j in w:
		for i in w:
			h[j * w + i] = land.height(o.x + (i - 1) * step, o.y + (j - 1) * step)
	var v := PackedVector3Array()
	var nor := PackedVector3Array()
	var col := PackedColorArray()
	var idx := PackedInt32Array()
	for j in n:
		for i in n:
			var k := (j + 1) * w + i + 1
			var x := o.x + i * step
			var z := o.y + j * step
			v.append(Vector3(x, h[k], z))
			nor.append(Vector3(h[k - 1] - h[k + 1], 2.0 * step, h[k - w] - h[k + w]).normalized())
			var wet := 0.0
			for lake: Array in land.lakes:
				wet = maxf(wet, 1.0 - smoothstep(1.0, 1.18, land.shore(x, z, lake)))
			col.append(Color(land.scree(x, z).x, wet, 1.0 - smoothstep(5.0, 13.0, land.torrent(x, z))))
	for j in n - 1:
		for i in n - 1:
			var a := j * n + i
			idx.append_array([a, a + 1, a + n + 1, a, a + n + 1, a + n])
	# A skirt hides the cracks between tiles of different resolution.
	var rim: Array[int] = []
	for i in n:
		rim.append(i)
	for j in range(1, n):
		rim.append(j * n + n - 1)
	for i in range(n - 2, -1, -1):
		rim.append((n - 1) * n + i)
	for j in range(n - 2, 0, -1):
		rim.append(j * n)
	var first := v.size()
	for k in rim:
		v.append(v[k] - Vector3(0, step * 0.5, 0))
		nor.append(nor[k])
		col.append(col[k])
	for r in rim.size():
		var a: int = rim[r]
		var b: int = rim[(r + 1) % rim.size()]
		var c := first + r
		var d := first + (r + 1) % rim.size()
		idx.append_array([a, c, b, b, c, d])
	return [v, nor, col, idx]
