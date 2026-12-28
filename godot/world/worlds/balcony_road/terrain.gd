extends Terrain
## The land behind the rock faces, the road, the river and the faces
## themselves (cliffs.gd).

const Cliffs := preload("cliffs.gd")
const TILE := 240.0

var cliffs: Cliffs
var _tiles: Array = []  # [origin, step]


func begin(cached: Array = []) -> void:
	# The cache holds [the tiles, the cliffs' meshes].
	if cached.size() == 2:
		_built = cached[0]
		cliffs.stash = cached[1]
		return
	var span := Vector2(land.size - Vector2i.ONE) * Landscape.GRID
	for cz in ceili(span.y / TILE):
		for cx in ceili(span.x / TILE):
			var o := land.origin + Vector2(cx, cz) * TILE
			var mid := o + Vector2(TILE, TILE) * 0.5
			var d: float = route.nearest(mid.x, mid.y, 700.0)[0]
			_tiles.append([o, 6.0 if d < 280.0 else 12.0 if d < 700.0 else 30.0])
	_built.resize(_tiles.size())
	_group = WorkerThreadPool.add_group_task(func(i: int) -> void: _built[i] = _tile(_tiles[i][0], _tiles[i][1]), _tiles.size())


func arrays() -> Array:
	return [_built, cliffs.stash]


func progress() -> float:
	if _group < 0:
		return 1.0
	return float(WorkerThreadPool.get_group_processed_element_count(_group)) / _tiles.size()


func finish(parent: Node3D) -> void:
	if _group >= 0:
		WorkerThreadPool.wait_for_group_task_completion(_group)
		_group = -1
	_ground = world.ground_material(land)
	for r: Array in _built:
		_instance(parent, _mesh(r[0], r[1], r[2], PackedVector2Array(), r[3]), _ground)
	_road(parent)
	_river(parent)
	cliffs.build(parent)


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
			col.append(Color(land.woodness(x, z), 0.0, 0.0))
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
		v.append(v[k] - Vector3(0, step * 0.7, 0))
		nor.append(nor[k])
		col.append(col[k])
	for r in rim.size():
		var a: int = rim[r]
		var b: int = rim[(r + 1) % rim.size()]
		var c := first + r
		var d := first + (r + 1) % rim.size()
		idx.append_array([a, c, b, b, c, d])
	return [v, nor, col, idx]


func _river(parent: Node3D) -> void:
	var w := land.water
	var v := PackedVector3Array()
	var nor := PackedVector3Array()
	var uv := PackedVector2Array()
	var idx := PackedInt32Array()
	var along := 0.0
	for i in w.size():
		var d := w[mini(i + 1, w.size() - 1)] - w[maxi(i - 1, 0)]
		var width := 13.0 + sin(i * 0.11) * 3.0 + sin(i * 0.037) * 2.5
		var side := Vector3(-d.z, 0, d.x).normalized() * width
		v.append(w[i] - side)
		v.append(w[i] + side)
		if i > 0:
			along += w[i].distance_to(w[i - 1])
		uv.append(Vector2(-1, along))
		uv.append(Vector2(1, along))
		nor.append(Vector3.UP)
		nor.append(Vector3.UP)
	for i in w.size() - 1:
		var a := i * 2
		idx.append_array([a, a + 3, a + 1, a, a + 2, a + 3])
	_instance(parent, _mesh(v, nor, PackedColorArray(), uv, idx), world.water_material())
