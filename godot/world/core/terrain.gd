class_name Terrain
extends RefCounted
## Meshes of the ground: the coarse land, the finely cut corridor along the
## road, the road itself, the stream and the far ridges.

const CHUNK := 192.0
const BLOCK := 384.0
const ROAD_HALF := 1.62  ## m, half the width of the road's ribbon

var land: Landscape
var route: Route
var world: World
var _ground: Material
var _jobs: Array[Callable] = []  ## array builders, run on worker threads
var _built: Array = []  ## their results, in job order
var _group := -1
var batch := true  ## off (--no-batch): the pieces are drawn as built


const UPLOAD_VERTICES := 40000  ## handed over between two pauses


func _init(l: Landscape, p_world: World) -> void:
	land = l
	route = l.route
	world = p_world


func build(parent: Node3D) -> void:
	begin()
	while not done():
		OS.delay_msec(5)
	finish(parent)


## The same in three steps, for a caller that wants to keep drawing meanwhile.
func begin(cached: Array = []) -> void:
	if not cached.is_empty():
		_built = cached
		return
	_land()
	_corridor()
	_built.resize(_jobs.size())
	_group = WorkerThreadPool.add_group_task(func(i: int) -> void: _built[i] = _jobs[i].call(), _jobs.size())


func done() -> bool:
	return _group < 0 or WorkerThreadPool.is_group_task_completed(_group)


func progress() -> float:
	if _group < 0:
		return 1.0
	return float(WorkerThreadPool.get_group_processed_element_count(_group)) / _jobs.size()


## The finished arrays, for the cache.
func arrays() -> Array:
	return _built


## Collects the jobs' group.
func _wait() -> void:
	if _group >= 0:
		WorkerThreadPool.wait_for_group_task_completion(_group)
		_group = -1  # spent: the pool forgets it, so nothing may ask after it


func finish(parent: Node3D) -> void:
	_wait()
	_ground = world.ground_material(land)
	# Off the main thread, the meshes are handed to the renderer a few at a
	# frame (see Planting.spawn).
	var paced := OS.get_thread_caller_id() != OS.get_main_thread_id()
	var sent := 0
	for r: Array in (_joined() if batch else _built):
		_instance(parent, _mesh(r[0], r[1], r[2], PackedVector2Array(), r[3]), _ground, r[4])
		sent += (r[0] as PackedVector3Array).size()
		if paced and sent > UPLOAD_VERTICES:
			sent = 0
			OS.delay_msec(12)
	_road(parent)
	_stream(parent)
	_ridges(parent)


## The built pieces gathered by BLOCK-sized squares, to draw them in a quarter
## of the calls. What casts shadows stays apart from what does not.
func _joined() -> Array:
	var blocks := {}  # [square x, square z, shadows] -> [v, n, c, idx, shadows]
	for r: Array in _built:
		var v: PackedVector3Array = r[0]
		var mid := v[v.size() / 2]
		var key := Vector3i(floori(mid.x / BLOCK), floori(mid.z / BLOCK), int(r[4]))
		if not blocks.has(key):
			blocks[key] = [PackedVector3Array(), PackedVector3Array(), PackedColorArray(), PackedInt32Array(), r[4]]
		var b: Array = blocks[key]
		var first: int = b[0].size()
		b[0].append_array(v)
		b[1].append_array(r[1])
		b[2].append_array(r[2])
		var idx: PackedInt32Array = r[3].duplicate()
		for i in idx.size():
			idx[i] += first
		b[3].append_array(idx)
	return blocks.values()


func _instance(parent: Node3D, mesh: Mesh, mat: Material, shadows := false) -> void:
	var mi := MeshInstance3D.new()
	mi.mesh = mesh
	mi.material_override = mat
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_ON if shadows else GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	parent.add_child(mi)


static func _mesh(v: PackedVector3Array, n: PackedVector3Array, c: PackedColorArray,
		u: PackedVector2Array, idx: PackedInt32Array, tangents := PackedFloat32Array()) -> ArrayMesh:
	var a := []
	a.resize(Mesh.ARRAY_MAX)
	a[Mesh.ARRAY_VERTEX] = v
	a[Mesh.ARRAY_NORMAL] = n
	if not c.is_empty():
		a[Mesh.ARRAY_COLOR] = c
	if not u.is_empty():
		a[Mesh.ARRAY_TEX_UV] = u
	if not tangents.is_empty():
		a[Mesh.ARRAY_TANGENT] = tangents
	a[Mesh.ARRAY_INDEX] = idx
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, a)
	return mesh


func _land() -> void:
	var span := Vector2(land.size - Vector2i.ONE) * Landscape.GRID
	var nx := ceili(span.x / CHUNK)
	var nz := ceili(span.y / CHUNK)
	for cz in nz:
		for cx in nx:
			var o := land.origin + Vector2(cx, cz) * CHUNK
			var mid := o + Vector2(CHUNK, CHUNK) * 0.5
			var near := route.nearest(mid.x, mid.y, 340.0)[0] < 340.0 as bool
			_jobs.append(_chunk.bind(o, 6.0 if near else 16.0))


func _chunk(o: Vector2, step: float) -> Array:
	var n := int(CHUNK / step) + 1
	var v := PackedVector3Array()
	var nor := PackedVector3Array()
	var col := PackedColorArray()
	var idx := PackedInt32Array()
	var h := PackedFloat32Array()
	h.resize((n + 2) * (n + 2))
	for j in n + 2:
		for i in n + 2:
			var x := o.x + (i - 1) * step
			var z := o.y + (j - 1) * step
			var near := route.nearest(x, z, Landscape.CORRIDOR)
			var y := land.height(x, z)
			# Keep below the corridor mesh.
			if near[0] < Landscape.CORRIDOR - 1.0:
				y = minf(y, route.point(near[1]).y) - 0.9
			elif near[0] < Landscape.CORRIDOR + step:
				y -= 0.25
			h[j * (n + 2) + i] = y
	var w := n + 2
	for j in n:
		for i in n:
			var k := (j + 1) * w + i + 1
			var x := o.x + i * step
			var z := o.y + j * step
			v.append(Vector3(x, h[k], z))
			nor.append(Vector3(h[k - 1] - h[k + 1], 2.0 * step, h[k - w] - h[k + w]).normalized())
			col.append(Color(land.woodness(x, z), 0.0, 0.0, 0.0))
	for j in n - 1:
		for i in n - 1:
			var a := j * n + i
			idx.append_array([a, a + 1, a + n + 1, a, a + n + 1, a + n])
	# Skirt, hiding the cracks between chunks of different resolution.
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
	return [v, nor, col, idx, false]


func _corridor() -> void:
	var total := int(route.length / Route.STEP)
	for side: float in [-1.0, 1.0]:
		for start in range(0, total, 40):
			_jobs.append(_strip.bind(side, start, total))


func _strip(side: float, start: int, total: int) -> Array:
	var offsets := [1.45, 1.75, 2.05, 2.4, 2.9, 3.5, 4.2, 5.0, 5.9, 7.0, 8.5, 10.5, 13.0, 14.0]
	var rows_per_chunk := 40
	var count := mini(rows_per_chunk, total - start) + 1
	var v := PackedVector3Array()
	var col := PackedColorArray()
	var nor := PackedVector3Array()
	var idx := PackedInt32Array()
	for r in count:
		var s := (start + r) * Route.STEP
		var centre := route.point(s)
		var right := route.right(s) * side
		for k in offsets.size():
			var d: float = offsets[k]
			var p := centre + right * d
			var y := land.profile(d, s, side)
			if d > 6.5:
				y = lerpf(y, land.base_height(p.x, p.z), smoothstep(6.5, Landscape.CORRIDOR, d))
			if route.scenery(s) == "stream":
				y = land.into_stream(y, p.x, p.z, d)
			if k == offsets.size() - 1:
				y -= 1.2
			elif k > 2:
				y += sin(s * 0.9 + d * 2.3) * 0.05 + sin(s * 0.23 + d) * 0.08
			v.append(Vector3(p.x, y, p.z))
			var steep := 1.0 if land.bank(s, side) > 1.0 and d < 6.0 else 0.0
			col.append(Color(land.woodness(p.x, p.z) * smoothstep(3.5, 6.0, d), 1.0 - smoothstep(4.5, 9.0, d), steep,
				land.canopy(s) * (1.0 - smoothstep(6.0, 12.0, d))))
	var w := offsets.size()
	for r in count:
		for k in w:
			var along := v[mini(r + 1, count - 1) * w + k] - v[maxi(r - 1, 0) * w + k]
			var across := v[r * w + mini(k + 1, w - 1)] - v[r * w + maxi(k - 1, 0)]
			var n := across.cross(along).normalized()
			nor.append(n if n.y > 0.0 else -n)
	for r in count - 1:
		for k in w - 1:
			var a := r * w + k
			if side > 0.0:
				idx.append_array([a, a + w, a + w + 1, a, a + w + 1, a + 1])
			else:
				idx.append_array([a, a + w + 1, a + w, a, a + 1, a + w + 1])
	return [v, nor, col, idx, true]


func _road(parent: Node3D) -> void:
	var kinds := {"tarmac": 0, "earth": 1, "cobbles": 2}
	var roads := [world.road_material(0), world.road_material(1), world.road_material(2)]
	var across := [-ROAD_HALF, -1.25, -0.7, 0.0, 0.7, 1.25, ROAD_HALF]
	var s := 0.0
	var last := route.length if route.loop else route.length - 1.0
	while s < last:
		var kind := route.surface(s)
		var end := s
		while end < minf(s + 160.0, last) and route.surface(end) == kind:
			end += 1.0
		var v := PackedVector3Array()
		var nor := PackedVector3Array()
		var uv := PackedVector2Array()
		var tan := PackedFloat32Array()
		var col := PackedColorArray()
		var idx := PackedInt32Array()
		var rows := int(end - s) + 1
		for r in rows:
			var at := s + r
			var centre := route.point(at)
			var right := route.right(at)
			var up := right.cross(route.point(at + 1.0) - route.point(at - 1.0)).normalized()
			var canopy := land.canopy(at)
			for x: float in across:
				var p := centre + right * x
				p.y += 0.035 * (1.0 - pow(x / ROAD_HALF, 2.0)) - (0.05 if absf(x) > 1.5 else 0.0)
				v.append(p)
				nor.append(up)
				uv.append(Vector2(x, at))
				col.append(Color(canopy, 0, 0))
				tan.append_array([right.x, right.y, right.z, 1.0])
		var w := across.size()
		for r in rows - 1:
			for k in w - 1:
				var a := r * w + k
				idx.append_array([a, a + w, a + w + 1, a, a + w + 1, a + 1])
		_instance(parent, _mesh(v, nor, col, uv, idx, tan), roads[kinds[kind]])
		# What tools/check_support.gd must not take for ground under the road.
		parent.get_child(-1).set_meta("road", true)
		s = end


func _stream(parent: Node3D) -> void:
	var w := land.water
	if w.size() < 2:
		return
	var v := PackedVector3Array()
	var nor := PackedVector3Array()
	var uv := PackedVector2Array()
	var idx := PackedInt32Array()
	for i in w.size():
		var d := w[mini(i + 1, w.size() - 1)] - w[maxi(i - 1, 0)]
		var width := 5.0 + sin(i * 0.11) * 1.6 + sin(i * 0.037) * 1.2
		var side := Vector3(-d.z, 0, d.x).normalized() * width
		v.append(w[i] - side)
		v.append(w[i] + side)
		uv.append(Vector2(0, i))
		uv.append(Vector2(1, i))
		nor.append(Vector3.UP)
		nor.append(Vector3.UP)
	for i in w.size() - 1:
		var a := i * 2
		idx.append_array([a, a + 3, a + 1, a, a + 2, a + 3])
	_instance(parent, _mesh(v, nor, PackedColorArray(), uv, idx), world.water_material())


func _ridges(parent: Node3D) -> void:
	var noise := FastNoiseLite.new()
	noise.seed = 5
	noise.frequency = 1.0
	var floor_y := 1e9
	for w in land.water:
		floor_y = minf(floor_y, w.y)
	for p in route.pos:
		floor_y = minf(floor_y, p.y)
	floor_y -= 14.0
	var layers: Array = land.rules.ridges
	for l in layers.size():
		var radius: float = layers[l][0]
		var v := PackedVector3Array()
		var nor := PackedVector3Array()
		var col := PackedColorArray()
		var idx := PackedInt32Array()
		var segs := 720
		for i in segs + 1:
			var a := TAU * i / segs
			var dir := Vector3(cos(a), 0, sin(a))
			var p := land.centre + dir * radius
			var h: float = layers[l][1] + noise.get_noise_3d(cos(a) * 3.0 + l * 7.0, sin(a) * 3.0, l) * layers[l][2]
			h += noise.get_noise_2d(cos(a) * 14.0, sin(a) * 14.0 + l * 3.0) * layers[l][2] * 0.22
			# Tree lines along the crests.
			var teeth := maxf(0.0, noise.get_noise_2d(a * 160.0, l * 11.0)) * (14.0 if l < 2 else 7.0)
			var wood := noise.get_noise_2d(a * 40.0, l * 5.0)
			v.append(Vector3(p.x, floor_y - 30.0, p.z))
			v.append(Vector3(p.x, h + (teeth if wood > 0.0 else 0.0), p.z))
			col.append(Color(0, wood, 0))
			col.append(Color(1, wood, 0))
			nor.append(-dir)
			nor.append(-dir)
		for i in segs:
			var a := i * 2
			idx.append_array([a, a + 1, a + 3, a, a + 3, a + 2])
		_instance(parent, _mesh(v, nor, col, PackedVector2Array(), idx), world.ridge_material(l))
	# Ground under the haze, between the land and the first ridge.
	var c := land.centre + Vector3(0, floor_y, 0)
	var q := 6000.0
	_instance(parent, _mesh(
		PackedVector3Array([c + Vector3(-q, 0, -q), c + Vector3(q, 0, -q), c + Vector3(q, 0, q), c + Vector3(-q, 0, q)]),
		PackedVector3Array([Vector3.UP, Vector3.UP, Vector3.UP, Vector3.UP]),
		PackedColorArray([Color(1, 0, 0), Color(1, 0, 0), Color(1, 0, 0), Color(1, 0, 0)]),
		PackedVector2Array(), PackedInt32Array([0, 1, 2, 0, 2, 3])), world.ridge_material(0))
