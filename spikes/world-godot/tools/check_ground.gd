extends SceneTree
## Looks along every world's whole route (or those named) for ground over the
## road or over the camera: each terrain triangle above the road, above the
## eye, or between the rider and the eye. What a world builds as extras (rocks,
## walls, houses) is not looked at, and an overhang on purpose is listed too:
## look at the place. Exit code 1 if anything is found.
##
## Not covered, and how it could be: it reads what `terrain.arrays()` keeps.
## Extras, and a terrain that builds its meshes directly (Flemish Sky, reported
## as NOT LOOKED AT), could be taken by building them into a spare Node3D
## (terrain.finish, world.extras) and indexing the surface arrays of every
## MeshInstance3D and MultiMesh under it; untried.
##
## Usage: godot --headless --path . -s tools/check_ground.gd -- [--step 2] [--where] [world...]
## --where prints, for the start of each stretch, the triangle found there.

const CELL := 16.0
const HALF := 1.0  ## m either side of the road's middle that must be clear
const CHEST := 1.0  ## m over the road from which the eye must be seen

var _v := PackedVector3Array()  ## three per triangle
var _cells := {}  ## Vector2i -> PackedInt32Array of triangles
var _where := false
var _hit := -1  ## the triangle _above() last found


func _init() -> void:
	_run.call_deferred()


func _run() -> void:
	var step := 2.0
	var names: Array[String] = []
	var args := OS.get_cmdline_user_args()
	var i := 0
	while i < args.size():
		if args[i] == "--step":
			step = float(args[i + 1])
			i += 2
			continue
		if args[i] == "--where":
			_where = true
			i += 1
			continue
		names.append(args[i])
		i += 1
	var bad := 0
	for id: String in (names if names else World.ids()):
		bad += _check(id, step)
	quit(1 if bad else 0)


func _check(id: String, step: float) -> int:
	var world := World.load_world(id)
	if not world:
		print("%s: cannot load" % id)
		return 1
	var route := Route.load_file(world.route_path())
	var land := world.make_land(route)
	if not land:
		print("%s: FAILED: the land does not build" % id)
		return 1
	var terrain := world.make_terrain(land)
	terrain.begin()
	while not terrain.done():
		OS.delay_msec(5)
	if terrain._group >= 0:
		WorkerThreadPool.wait_for_group_task_completion(terrain._group)
		terrain._group = -1
	var pieces: Array = []
	_gather(terrain.arrays(), pieces)
	# What a world builds beside its terrain and could stand in the way.
	if world.has_method("solids"):
		_gather(world.call("solids", land), pieces)
	if pieces.is_empty():
		print("%s: NOT LOOKED AT: its terrain keeps no arrays to read" % id)
		return 0
	_index(route, pieces)

	var settings := world.settings("")
	var frame := RideCamera.new()
	var found := {}  # kind -> [[from, to, worst]]
	var s := 0.0
	while s < route.length:
		var p := route.point(s)
		var right := route.right(s)
		for off: float in [-HALF, 0.0, HALF]:
			var q := p + right * off
			var over := _above(q + Vector3(0, 0.2, 0))
			if over < INF:
				_note(found, "ground over the road", s, over + 0.2, step)
				if _where and found["ground over the road"][-1][0] == s:
					print("  %.0f m: road %s, triangle %s %s %s" % [s, q, _v[_hit * 3], _v[_hit * 3 + 1], _v[_hit * 3 + 2]])
		var vista := 0.0
		for k in range(-2, 3):
			vista += settings.get("vista", {}).get(route.scenery(s + k * 20.0), 0.0) / 5.0
		frame.place(route, s, world.camera_rig(), settings.get("fov", 62.0), vista,
			land.open_side(s) if vista > 0.0 else 0.0, world.camera, 0.0, true)
		var lid := _above(frame.eye)
		if lid < INF:
			_note(found, "ground over the camera", s, lid, step)
		if _blocked(p + right * RideCamera.LATERAL + Vector3(0, CHEST, 0), frame.eye):
			_note(found, "ground between rider and camera", s, 0.0, step)
		s += step

	var count := 0
	for kind: String in found:
		var spans: Array = found[kind]
		count += spans.size()
		var text := PackedStringArray()
		for e: Array in spans.slice(0, 12):
			text.append("%.0f-%.0f m%s" % [e[0], e[1], " (up to %.1f m over)" % e[2] if e[2] > 0.0 else ""])
		print("%s: %s: %d stretches: %s%s" % [id, kind, spans.size(), ", ".join(text),
			", ..." if spans.size() > 12 else ""])
	if count == 0:
		print("%s: road and camera clear of the ground over %.0f m, every %.0f m" % [id, route.length, step])
	return count


func _note(found: Dictionary, kind: String, s: float, how: float, step: float) -> void:
	if not found.has(kind):
		found[kind] = []
	var spans: Array = found[kind]
	if not spans.is_empty() and s - spans[-1][1] <= step * 3.0:
		spans[-1][1] = s
		spans[-1][2] = maxf(spans[-1][2], how)
	else:
		spans.append([s, s, how])


## Every [vertices, normals, colours, indices, ...] in what a terrain keeps,
## however deep: worlds lay their arrays out their own way.
func _gather(from: Variant, into: Array) -> void:
	if not from is Array:
		return
	if from.size() >= 4 and from[0] is PackedVector3Array and from[3] is PackedInt32Array:
		into.append(from)
		return
	for e: Variant in from:
		_gather(e, into)


## The triangles near the route, by squares of the map.
func _index(route: Route, pieces: Array) -> void:
	var near := {}
	var s := 0.0
	while s < route.length:
		var p := route.point(s)
		var at := Vector2i(floori(p.x / CELL), floori(p.z / CELL))
		for dz in range(-1, 2):
			for dx in range(-1, 2):
				near[at + Vector2i(dx, dz)] = true
		s += 4.0
	_v = PackedVector3Array()
	_cells = {}
	for piece: Array in pieces:
		var v: PackedVector3Array = piece[0]
		var idx: PackedInt32Array = piece[3]
		for t in range(0, idx.size(), 3):
			var a := v[idx[t]]
			var b := v[idx[t + 1]]
			var c := v[idx[t + 2]]
			var x0 := floori(minf(a.x, minf(b.x, c.x)) / CELL)
			var x1 := floori(maxf(a.x, maxf(b.x, c.x)) / CELL)
			var z0 := floori(minf(a.z, minf(b.z, c.z)) / CELL)
			var z1 := floori(maxf(a.z, maxf(b.z, c.z)) / CELL)
			var id := -1
			for cz in range(z0, z1 + 1):
				for cx in range(x0, x1 + 1):
					var key := Vector2i(cx, cz)
					if not near.has(key):
						continue
					if id < 0:
						id = _v.size() / 3
						_v.append(a)
						_v.append(b)
						_v.append(c)
					if not _cells.has(key):
						_cells[key] = []
					_cells[key].append(id)


## How far above `q` the lowest triangle over it is; INF if there is none.
func _above(q: Vector3) -> float:
	var best := INF
	for id: int in _cells.get(Vector2i(floori(q.x / CELL), floori(q.z / CELL)), []):
		var a := _v[id * 3]
		var b := _v[id * 3 + 1]
		var c := _v[id * 3 + 2]
		var det := (b.z - c.z) * (a.x - c.x) + (c.x - b.x) * (a.z - c.z)
		if absf(det) < 1e-6:
			continue
		var u := ((b.z - c.z) * (q.x - c.x) + (c.x - b.x) * (q.z - c.z)) / det
		var w := ((c.z - a.z) * (q.x - c.x) + (a.x - c.x) * (q.z - c.z)) / det
		if u < 0.0 or w < 0.0 or u + w > 1.0:
			continue
		var y := u * a.y + w * b.y + (1.0 - u - w) * c.y
		if y > q.y and y - q.y < best:
			best = y - q.y
			_hit = id
	return best


func _blocked(from: Vector3, to: Vector3) -> bool:
	var seen := {}
	for k in 3:
		var p := from.lerp(to, k / 2.0)
		var key := Vector2i(floori(p.x / CELL), floori(p.z / CELL))
		if seen.has(key):
			continue
		seen[key] = true
		for id: int in _cells.get(key, []):
			if Geometry3D.segment_intersects_triangle(from, to, _v[id * 3], _v[id * 3 + 1], _v[id * 3 + 2]) != null:
				return true
	return false
