extends Terrain
## The ground in square tiles, finer near the road, the tarns' water and the road.

const TILE := 192.0

var _tiles: Array = []  # [origin, step]


func begin(_cached: Array = []) -> void:
	var reach: float = land.REACH
	var side := ceili(reach * 2.0 / TILE)
	for cz in side:
		for cx in side:
			var o := land.origin + Vector2(cx, cz) * TILE
			var mid := o + Vector2(TILE, TILE) * 0.5
			var d: float = route.nearest(mid.x, mid.y, 620.0)[0]
			_tiles.append([o, 3.0 if d < 165.0 else 8.0 if d < 560.0 else 32.0])
	_built.resize(_tiles.size())
	_group = WorkerThreadPool.add_group_task(func(i: int) -> void: _built[i] = _tile(_tiles[i][0], _tiles[i][1]), _tiles.size())


func progress() -> float:
	return float(WorkerThreadPool.get_group_processed_element_count(_group)) / _tiles.size()


func arrays() -> Array:
	return []


func finish(parent: Node3D) -> void:
	WorkerThreadPool.wait_for_group_task_completion(_group)
	_group = -1  # spent: nothing may ask after it again
	_ground = world.ground_material(land)
	for r: Array in _built:
		_instance(parent, _mesh(r[0], r[1], r[2], PackedVector2Array(), r[3]), _ground)
	_road(parent)
	var water: Material = world.water_material()
	for lake: Array in land.lakes:
		var plane := PlaneMesh.new()
		plane.size = Vector2.ONE * maxf(lake[2], lake[3]) * 2.6
		var mi := MeshInstance3D.new()
		mi.mesh = plane
		mi.material_override = water
		mi.position = Vector3(lake[0], lake[4], lake[1])
		parent.add_child(mi)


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
			col.append(Color(land.scree(x, z).x, wet, 0.0))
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
