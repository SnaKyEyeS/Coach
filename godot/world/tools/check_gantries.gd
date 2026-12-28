extends SceneTree
## Looks at a race's gantries (core/gantry.gd) in every world (or those named), at
## the two places where they stand on a lap: the line and one kilometre before it.
## For each:
##   - under both posts lies ground (the terrain as meshed, or World.solids()),
##     no lower than the posts reach and not high up them;
##   - nothing of the ground cuts through where the posts, the beam and the board
##     are;
##   - nothing planted stands through the posts, the beam, the board or the
##     pennant, or hangs between them and the eye of who rides up to them;
##   - the eye of a race passes under it;
##   - what it costs: one mesh of one surface, and its triangles.
## The ground, and with --planted what is planted (World.plant_jobs, read as it is
## baked, which needs no renderer): every world is scattered for it, some minutes
## in all, so the gate leaves it out. The rocks, walls and houses of extras() are
## looked at by tools/check_ground.sh, which needs a renderer.
##
## Exit code 0: all stand. 1: one does not. Headless is enough:
## godot --headless --path harness -s tools/check_gantries.gd [-- [--planted] world...]

const Built := preload("built.gd")
const CELL := 8.0
const BURIED := 0.05  ## m of post that must be under ground
const BANK := 0.5  ## m the ground may stand up a post, over the road's level
## m right of the middle of the road where a race's eye is, at the least and most.
const EYE_ASIDE: Array[float] = [-2.0, 0.6]
## Metres before a gantry from which its beam, board and pennant are looked at.
## Not those that core/planting.gd clears for (Gantry.SEEN_FROM).
const SIGHTS: Array[float] = [12.0, 22.0, 32.0, 42.0]

var _cells := {}  ## Vector2i -> Array of [a, b, c], only where a gantry is
var _failed := 0
var _with_plants := false


func _initialize() -> void:
	var args := Array(OS.get_cmdline_user_args())
	_with_plants = args.has("--planted")
	args.erase("--planted")
	for id: String in (args if args else Array(World.ids())):
		_world(id)
	print("gantries: %d faults" % _failed)
	quit(1 if _failed else 0)


func _world(id: String) -> void:
	_cells = {}
	var world := World.load_world(id)
	var route := Route.load_file(world.route_path())
	var land := world.make_land(route)
	var places := {}
	for place: Array in Gantry.places(route):
		places[place[0]] = place[1]
	for kind: String in places:
		var at := Gantry.placed(route, places[kind])
		for x in range(-4, 5):
			_cells[_cell(at * Vector3(x, 0, 0))] = []
	var terrain := world.make_terrain(land)
	terrain.begin()
	# Waited for, or the pool complains at exit.
	if terrain._group >= 0:
		WorkerThreadPool.wait_for_group_task_completion(terrain._group)
	if terrain.arrays().is_empty():
		# A world that builds its ground straight into meshes (Flemish Sky).
		var built := Node3D.new()
		terrain.finish(built)
		for node: Node in built.find_children("*", "MeshInstance3D", true, false):
			_gather_mesh(node as MeshInstance3D)
		built.free()
	else:
		_gather(terrain.arrays())
	if world.has_method("solids"):
		_gather(world.call("solids", land))
	var style := world.gantry_style()
	var cells := _planted(world, land) if _with_plants else []
	for kind: String in places:
		_gantry(id, world, route, kind, places[kind], style, cells)


## Everything the world plants, as core/world_build.gd has it made and baked:
## [[kind, variant, begin, end, centre, buffer, slack]].
func _planted(world: World, land: Landscape) -> Array:
	world.sky_material()
	var planting := Planting.new(land, world)
	var jobs := world.plant_jobs()
	var forks: Array[Planting] = []
	for k in jobs.size():
		forks.append(planting.fork(k))
	var group := WorkerThreadPool.add_group_task(func(k: int) -> void: jobs[k].call(forks[k]), jobs.size())
	WorkerThreadPool.wait_for_group_task_completion(group)
	for f in forks:
		planting.merge(f)
	return planting.bake()


## The lines that nothing planted may cross, in the gantry's space.
func _lines(world: World, route: Route, kind: String, s: float, at: Transform3D) -> Array:
	var lines := []
	var top := Gantry.top(kind)
	for side: float in [-1.0, 1.0]:
		for off: float in [-0.1, 0.1]:
			var x := side * Gantry.POST_AT + off
			lines.append([Vector3(x, 0.45, 0), Vector3(x, top, 0)])
	for y: float in [Gantry.UNDER, (Gantry.UNDER + top) / 2.0, top]:
		for z: float in [-0.1, 0.0, 0.1]:
			lines.append([Vector3(-Gantry.POST_AT, y, z), Vector3(Gantry.POST_AT, y, z)])
	var marks: Array[Vector3] = []
	for x: float in [-2.2, -1.5, -0.75, 0.0, 0.75, 1.5, 2.2]:
		marks.append(Vector3(x, Gantry.UNDER + 0.05, 0))
		marks.append(Vector3(x, top - 0.05, 0))
	if kind == Gantry.FLAMME_ROUGE:
		var head := Gantry.UNDER - Gantry.CORD
		lines.append([Vector3(0, head - Gantry.PENNANT_HIGH, 0), Vector3(0, Gantry.UNDER, 0)])
		for x: float in [-0.3, 0.3]:
			lines.append([Vector3(x, head - 0.3, 0), Vector3(x, Gantry.UNDER, 0)])
			marks.append(Vector3(x, head - 0.15, 0))
		marks.append(Vector3(0, head - 0.6, 0))
	var into := at.affine_inverse()
	var height: float = world.camera_rig().height
	for back: float in SIGHTS:
		var eye := into * (route.point(fposmod(s - back, route.length)) + Vector3(0, height, 0))
		for mark in marks:
			lines.append([eye, mark])
	return lines


## A fault for each kind of plant that crosses one of the lines.
func _leaves(faults: PackedStringArray, world: World, route: Route, kind: String, s: float, at: Transform3D,
		cells: Array) -> void:
	var lines := _lines(world, route, kind, s, at)
	var around := AABB(lines[0][0], Vector3.ZERO)
	for line: Array in lines:
		around = around.expand(line[0]).expand(line[1])
	var into := at.affine_inverse()
	var found := {}  # kind of plant -> how many of it
	var meshes := {}
	for cell: Array in cells:
		var key := "%s/%d" % [cell[0], cell[1]]
		if not meshes.has(key):
			var mesh := world.mesh(cell[0], cell[1])
			var corners := PackedVector3Array()
			var box := AABB()
			if mesh:
				box = mesh.get_aabb()
				for surface: Array in Built.surfaces(mesh):
					for i: int in surface[1]:
						corners.append(surface[0][i])
			meshes[key] = [box, corners]
		var buffer: PackedFloat32Array = cell[5]
		for o in range(0, buffer.size(), 16):
			var t := into * Transform3D(
				Vector3(buffer[o], buffer[o + 4], buffer[o + 8]), Vector3(buffer[o + 1], buffer[o + 5], buffer[o + 9]),
				Vector3(buffer[o + 2], buffer[o + 6], buffer[o + 10]),
				(cell[4] as Vector3) + Vector3(buffer[o + 3], buffer[o + 7], buffer[o + 11]))
			var bounds: AABB = t * (meshes[key][0] as AABB)
			if not bounds.intersects(around):
				continue
			var near := lines.filter(func(line: Array) -> bool: return bounds.intersects_segment(line[0], line[1]) != null)
			if near and _crosses(t * (meshes[key][1] as PackedVector3Array), near):
				found[cell[0]] = found.get(cell[0], 0) + 1
	for plant: String in found:
		faults.append("%s stands in it or before it (%d of them)" % [plant, found[plant]])


func _crosses(v: PackedVector3Array, lines: Array) -> bool:
	for i in range(0, v.size(), 3):
		for line: Array in lines:
			if Geometry3D.segment_intersects_triangle(line[0], line[1], v[i], v[i + 1], v[i + 2]) != null:
				return true
	return false


func _gantry(id: String, world: World, route: Route, kind: String, s: float, style: Dictionary,
		cells: Array) -> void:
	var at := Gantry.placed(route, s)
	var faults := PackedStringArray()
	var mesh := Gantry.mesh(kind, style, world.gantry_material())
	var triangles := 0
	for k in mesh.get_surface_count():
		triangles += mesh.surface_get_arrays(k)[Mesh.ARRAY_INDEX].size() / 3
	if mesh.get_surface_count() != 1:
		faults.append("%d draws" % mesh.get_surface_count())
	var box := mesh.get_aabb()
	if box.position.y > -Gantry.FOOT + 0.01 or absf(box.end.y - Gantry.top(kind)) > 0.25:
		faults.append("not from its foot to its top: %s" % box)

	var ground := PackedStringArray()
	for side: float in [-1.0, 1.0]:
		var foot := at * Vector3(side * Gantry.POST_AT, 0, 0)
		var height := _ground_at(foot)
		ground.append("%+.2f" % (height - foot.y))
		if is_nan(height):
			faults.append("no ground under the post at %+.0f" % side)
		elif height - foot.y < -(Gantry.FOOT - BURIED):
			faults.append("the post at %+.0f floats %.2f m over the ground" % [side, foot.y - Gantry.FOOT - height])
		elif height - foot.y > BANK:
			faults.append("the post at %+.0f stands %.2f m in the ground" % [side, height - foot.y])
		# Up the post, and along the beam and the board from post to post.
		_cut(faults, "the post", at * Vector3(side * Gantry.POST_AT, BANK, 0),
			at * Vector3(side * Gantry.POST_AT, Gantry.top(kind), 0))
	for y: float in [Gantry.UNDER, Gantry.top(kind)]:
		_cut(faults, "the beam", at * Vector3(-Gantry.POST_AT - 0.2, y, 0), at * Vector3(Gantry.POST_AT + 0.2, y, 0))
	_eye(faults, world, route, kind, s, at)
	if _with_plants:
		_leaves(faults, world, route, kind, s, at, cells)
	if faults:
		_failed += faults.size()
		for fault in faults:
			print("%s: %s at %.0f m: %s" % [id, kind, s, fault])
	else:
		print("%s: %s at %.0f m stands: ground %s m under the posts, 1 draw, %d triangles" %
			[id, kind, s, " and ".join(ground), triangles])


## The eye of a race, as it passes where the gantry is: under the beam, and under
## the pennant where it is under that.
func _eye(faults: PackedStringArray, world: World, route: Route, kind: String, s: float, at: Transform3D) -> void:
	var into := at.affine_inverse()
	var camera := RideCamera.new()
	var shift := Vector2(-1.3, 1.2)  ## the app's race camera (WorldSlot.RACE_CAMERA)
	var highest := -INF
	for step in 200:
		var rider := s - 2.0 + step * 0.1
		for lateral: float in EYE_ASIDE:
			camera.lateral = lateral + 1.3
			camera.shift = shift
			camera.place(route, fposmod(rider, route.length), world.camera_rig(), 62.0, 0.0, 0.0, world.camera,
				0.0, true)
			var eye := into * camera.eye
			if absf(eye.z) > 0.4 or absf(eye.x) > Gantry.POST_AT:
				continue
			var low := Gantry.UNDER
			if kind == Gantry.FLAMME_ROUGE:
				var half := Gantry.PENNANT_WIDE / 2.0
				# The triangle narrows downwards: what hangs at this far from the middle.
				if absf(eye.x) < half:
					low = Gantry.UNDER - Gantry.CORD - Gantry.PENNANT_HIGH * (1.0 - absf(eye.x) / half)
			highest = maxf(highest, eye.y - low)
	if highest > -0.1:
		faults.append("the eye passes %.2f m into it" % (highest + 0.1))


func _cut(faults: PackedStringArray, what: String, from: Vector3, to: Vector3) -> void:
	var done := {}
	for point: Vector3 in [from, from.lerp(to, 0.5), to]:
		for t: Array in _cells.get(_cell(point), []):
			if not done.has(t) and Geometry3D.segment_intersects_triangle(from, to, t[0], t[1], t[2]) != null:
				faults.append("the ground cuts %s" % what)
				return
			done[t] = true


## The highest ground under or just over the road's level at `p`; NAN for none.
func _ground_at(p: Vector3) -> float:
	var best := NAN
	for t: Array in _cells.get(_cell(p), []):
		var hit: Variant = Geometry3D.segment_intersects_triangle(p + Vector3(0, 3.0, 0), p - Vector3(0, 30.0, 0),
			t[0], t[1], t[2])
		if hit != null and (is_nan(best) or (hit as Vector3).y > best):
			best = (hit as Vector3).y
	return best


func _cell(q: Vector3) -> Vector2i:
	return Vector2i(floori(q.x / CELL), floori(q.z / CELL))


func _gather_mesh(node: MeshInstance3D) -> void:
	for k in node.mesh.get_surface_count():
		var a := node.mesh.surface_get_arrays(k)
		var v: PackedVector3Array = node.transform * (a[Mesh.ARRAY_VERTEX] as PackedVector3Array)
		var idx := PackedInt32Array()
		if a[Mesh.ARRAY_INDEX] != null:
			idx = a[Mesh.ARRAY_INDEX]
		else:
			idx = PackedInt32Array(range(v.size()))
		_gather([v, null, null, idx])


## Every [vertices, normals, colours, indices, ...] in `from`, however deep.
func _gather(from: Variant) -> void:
	if not from is Array:
		return
	if from.size() >= 4 and from[0] is PackedVector3Array and from[3] is PackedInt32Array:
		var v: PackedVector3Array = from[0]
		var idx: PackedInt32Array = from[3]
		for i in range(0, idx.size() - 2, 3):
			var t := [v[idx[i]], v[idx[i + 1]], v[idx[i + 2]]]
			var lo: Vector3 = t[0].min(t[1]).min(t[2])
			var hi: Vector3 = t[0].max(t[1]).max(t[2])
			for cz in range(floori(lo.z / CELL), floori(hi.z / CELL) + 1):
				for cx in range(floori(lo.x / CELL), floori(hi.x / CELL) + 1):
					var key := Vector2i(cx, cz)
					if _cells.has(key):
						_cells[key].append(t)
		return
	for e: Variant in from:
		_gather(e)
