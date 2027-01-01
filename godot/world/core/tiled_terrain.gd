extends Terrain
## The land in square tiles, fine near the road and coarse far from it, with a
## skirt that hides the cracks between tiles of different resolution. A world
## whose relief is not core's extends this: its _land() gives the jobs, each of
## one _tile() or more, _colour() paints the vertices and _beyond() adds what
## lies on the ground.


func _corridor() -> void:
	pass


func finish(parent: Node3D) -> void:
	_wait()
	_ground = world.ground_material(land)
	for r: Array in _built:
		_instance(parent, _mesh(r[0], r[1], r[2], PackedVector2Array(), r[3]), _ground)
	_road(parent)
	_beyond(parent)


## The vertex colour of the ground at a point.
func _colour(_x: float, _z: float) -> Color:
	return Color()


## What is built after the ground and the road.
func _beyond(_parent: Node3D) -> void:
	pass


## [vertices, normals, colours, indices] of the tile of `size` metres from `o`,
## a vertex every `step` metres, the skirt `skirt` steps deep.
func _tile(o: Vector2, size: float, step: float, skirt: float) -> Array:
	var n := int(size / step) + 1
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
			col.append(_colour(x, z))
	for j in n - 1:
		for i in n - 1:
			var a := j * n + i
			idx.append_array([a, a + 1, a + n + 1, a, a + n + 1, a + n])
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
		v.append(v[k] - Vector3(0, step * skirt, 0))
		nor.append(nor[k])
		col.append(col[k])
	for r in rim.size():
		var a: int = rim[r]
		var b: int = rim[(r + 1) % rim.size()]
		var c := first + r
		var d := first + (r + 1) % rim.size()
		idx.append_array([a, c, b, b, c, d])
	return [v, nor, col, idx]
