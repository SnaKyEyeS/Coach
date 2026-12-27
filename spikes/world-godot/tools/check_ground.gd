extends SceneTree
## Looks along every world's whole route (or those named) for anything in the
## rider's way or in the camera's. Each world is built as a ride builds it
## (WorldBuild, no cache, full quality) and every mesh and every instance of it
## is read: terrain, plants, rocks, walls, houses.
##
##   ground (what terrain.finish makes, and World.solids() where a world has it):
##     over the road at any height, over the camera, between rider and camera
##   but not high over it where another leg of the same road passes there and
##   the ground is what carries it (HEADROOM, _carries_a_leg)
##   things (plants and extras, by their kind):
##     in the rider's way (the road's middle, HALF either side, from HEIGHTS[0]
##     to HEIGHTS[-1] over it), between rider and camera
##
## What stands over the road above the rider's head is not listed for things
## (crowns, arches). An overhang or a gate on purpose is listed too: look at the
## place. It reads meshes and transforms only: what a shader moves (wind, skies,
## water and cards that follow the eye) is read where the mesh says it is, and
## what world.update() moves or resizes (barges, a far tower drawn large) is
## asked again at every place, as the ride would have it there. Sunbeams and dust
## (NOT_SOLID), meshes a shader carries with the eye (EVERYWHERE: Flemish Sky's
## far plane and horizons) and levels drawn only from more than FAR_LEVEL away
## are left out.
##
## Exit code 0: looked at, nothing found. 1: something found. 2: a world was NOT
## LOOKED AT (it did not build, a script failed, or a mesh could not be read).
##
## It needs a renderer: --headless keeps no instance of a MultiMesh filled one
## at a time. tools/check_ground.sh runs it under a weston of its own, with no
## window on any screen.
##
## Usage: tools/check_ground.sh [--step 2] [--where] [world...]
## --where prints, for the start of each stretch, the mesh and triangle found.

const CELL := 4.0
const HALF := 1.0  ## m either side of the road's middle that must be clear
const HEIGHTS: Array[float] = [0.12, 0.5, 1.1, 1.7]  ## m over the road that must be clear
const CHEST := 1.0  ## m over the road from which the eye must be seen
const EVERYWHERE := 1e5  ## m: bounds this wide are a mesh a shader carries with the eye
const FAR_LEVEL := 30.0  ## m: a mesh that begins to show beyond this is a far level
## Two legs of a route may pass over each other, a climb's one above the other:
## what is at least HEADROOM over the road, no further than LEG_ASIDE in plan
## from another stretch of the route that lies between LEG_UNDER below it and
## LEG_DEEP above it, is that road and the rock under it, not ground in the way.
const HEADROOM := 12.0
const LEG_ASIDE := 2.5
const LEG_UNDER := 1.0
const LEG_DEEP := 16.0
## Shaders of what is light or dust in the air, not a thing: left out.
const NOT_SOLID: Array[String] = ["shaft", "motes", "falling"]


## Triangles by squares of the map, kept only where something will ask for them.
class Grid:
	var v := PackedVector3Array()  ## three per triangle
	var from := PackedInt32Array()  ## per triangle, the index of what it is of
	var cells := {}  ## Vector2i -> Array of triangles
	var wanted := {}  ## Vector2i -> Vector2(lowest, highest height asked for)

	func want(a: Vector3, b: Vector3, open_above := false) -> void:
		for cz in range(floori(minf(a.z, b.z) / CELL), floori(maxf(a.z, b.z) / CELL) + 1):
			for cx in range(floori(minf(a.x, b.x) / CELL), floori(maxf(a.x, b.x) / CELL) + 1):
				var key := Vector2i(cx, cz)
				var span: Vector2 = wanted.get(key, Vector2(INF, -INF))
				wanted[key] = Vector2(minf(span.x, minf(a.y, b.y)), INF if open_above else maxf(span.y, maxf(a.y, b.y)))

	## Whether anything asked for could lie in this box.
	func reaches(lo: Vector3, hi: Vector3) -> bool:
		var x0 := floori(lo.x / CELL)
		var x1 := floori(hi.x / CELL)
		var z0 := floori(lo.z / CELL)
		var z1 := floori(hi.z / CELL)
		if (x1 - x0 + 1) * (z1 - z0 + 1) > 64:
			return true
		for cz in range(z0, z1 + 1):
			for cx in range(x0, x1 + 1):
				var span: Variant = wanted.get(Vector2i(cx, cz))
				if span != null and hi.y >= span.x and lo.y <= span.y:
					return true
		return false

	func add(a: Vector3, b: Vector3, c: Vector3, of: int) -> void:
		var lo := a.min(b).min(c)
		var hi := a.max(b).max(c)
		var x0 := floori(lo.x / CELL)
		var x1 := floori(hi.x / CELL)
		var z0 := floori(lo.z / CELL)
		var z1 := floori(hi.z / CELL)
		var id := -1
		var keys: Array = []
		if (x1 - x0 + 1) * (z1 - z0 + 1) > wanted.size():
			for key: Vector2i in wanted:
				if key.x >= x0 and key.x <= x1 and key.y >= z0 and key.y <= z1:
					keys.append(key)
		else:
			for cz in range(z0, z1 + 1):
				for cx in range(x0, x1 + 1):
					keys.append(Vector2i(cx, cz))
		for key: Vector2i in keys:
			var span: Variant = wanted.get(key)
			if span == null or hi.y < span.x or lo.y > span.y:
				continue
			if id < 0:
				id = from.size()
				v.append(a)
				v.append(b)
				v.append(c)
				from.append(of)
			if not cells.has(key):
				cells[key] = []
			cells[key].append(id)

	## The triangles a segment passes through, the first of each name in `names`
	## that `seen` does not yet hold: name -> [triangle, the point].
	func through(p: Vector3, q: Vector3, names: PackedStringArray, seen: Dictionary) -> void:
		for cz in range(floori(minf(p.z, q.z) / CELL), floori(maxf(p.z, q.z) / CELL) + 1):
			for cx in range(floori(minf(p.x, q.x) / CELL), floori(maxf(p.x, q.x) / CELL) + 1):
				for id: int in cells.get(Vector2i(cx, cz), []):
					var name := names[from[id]]
					if seen.has(name):
						continue
					var point: Variant = Geometry3D.segment_intersects_triangle(p, q, v[id * 3], v[id * 3 + 1], v[id * 3 + 2])
					if point != null:
						seen[name] = [id, point]

	## How far above `q` the lowest triangle over it is, and which it is.
	func above(q: Vector3) -> Array:
		var best := INF
		var hit := -1
		for id: int in cells.get(Vector2i(floori(q.x / CELL), floori(q.z / CELL)), []):
			var a := v[id * 3]
			var b := v[id * 3 + 1]
			var c := v[id * 3 + 2]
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
				hit = id
		return [best, hit]


## Counts the scripts' errors: a world that failed halfway was not looked at.
class Watch extends Logger:
	var errors := 0
	var first := ""
	var _lock := Mutex.new()

	func _log_error(_function: String, file: String, line: int, code: String, rationale: String,
			_editor_notify: bool, error_type: int, _backtraces: Array[ScriptBacktrace]) -> void:
		if error_type != ERROR_TYPE_SCRIPT:
			return
		_lock.lock()
		errors += 1
		if first == "":
			first = "%s:%d %s" % [file, line, rationale if rationale else code]
		_lock.unlock()


var _watch := Watch.new()
var _where := false
var _unread := ""  ## why a mesh could not be read
var _surfaces := {}  ## Mesh -> [[vertices, indices]]


func _init() -> void:
	OS.add_logger(_watch)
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
	var ids: Array = names if names else Array(World.ids())
	var found := 0
	var missed := 0 if ids else 1
	for id: String in ids:
		var looked := {"at": false, "found": 0}
		_check(id, step, looked)
		if looked.at:
			found += looked.found
		else:
			missed += 1
			print("%s: NOT LOOKED AT" % id)
	print("%d worlds: %d stretches found, %d not looked at" % [ids.size(), found, missed])
	quit(2 if missed else (1 if found else 0))


## Sets `looked` only at its very end: an error on the way leaves it unset.
func _check(id: String, step: float, looked: Dictionary) -> void:
	var errors := _watch.errors
	_unread = ""
	_surfaces = {}
	var build := WorldBuild.new(id, "", "", {"no-cache": "1"}, false)
	build.run()
	if build.error != "" or not build.content or not build.land:
		print("%s: did not build: %s" % [id, build.error])
	elif _watch.errors == errors:
		looked.found = _look(id, build, step)
		if _unread != "":
			print("%s: %s" % [id, _unread])
		else:
			looked.at = _watch.errors == errors
	if _watch.errors != errors:
		print("%s: %d script errors, the first %s" % [id, _watch.errors - errors, _watch.first])
		_watch.first = ""
		looked.at = false
	build.discard()


func _look(id: String, build: WorldBuild, step: float) -> int:
	var world := build.world
	var route := build.route
	var ground := Grid.new()
	var things := Grid.new()

	# What is asked for, along the whole route.
	var frame := RideCamera.new()
	var places: Array = []  # [s, [volume segments], camera from, to, [road points]]
	var s := 0.0
	while s < route.length:
		var p := route.point(s)
		var right := route.right(s)
		var on := minf(s + step, route.length)
		var volume: Array = []
		var road: Array = []
		for off: float in [-HALF, 0.0, HALF]:
			var q := p + right * off
			var next := route.point(on) + route.right(on) * off
			road.append(q + Vector3(0, 0.2, 0))
			volume.append([q + Vector3(0, HEIGHTS[0], 0), q + Vector3(0, HEIGHTS[-1], 0)])
			for h: float in HEIGHTS:
				volume.append([q + Vector3(0, h, 0), next + Vector3(0, h, 0)])
		for h: float in HEIGHTS:
			volume.append([p - right * HALF + Vector3(0, h, 0), p + right * HALF + Vector3(0, h, 0)])
		var vista := 0.0
		for k in range(-2, 3):
			vista += build.settings.get("vista", {}).get(route.scenery(s + k * 20.0), 0.0) / 5.0
		frame.place(route, s, world.camera_rig(), build.settings.get("fov", 62.0), vista,
			build.land.open_side(s) if vista > 0.0 else 0.0, world.camera, 0.0, true)
		var chest := p + right * RideCamera.LATERAL + Vector3(0, CHEST, 0)
		for q: Vector3 in road:
			ground.want(q, q, true)
		ground.want(frame.eye, frame.eye, true)
		ground.want(chest, frame.eye)
		things.want(chest, frame.eye)
		for seg: Array in volume:
			things.want(seg[0], seg[1])
		places.append([s, volume, chest, frame.eye, road])
		s += step
	var gantries := _gantry_places(route)
	for gantry: Array in gantries:
		for seg: Array in gantry[2]:
			ground.want(seg[0], seg[1])
			things.want(seg[0], seg[1])

	# What is there. What update() moves or resizes is set apart, to be asked at
	# each place where it is then.
	var nodes := build.content.find_children("*", "GeometryInstance3D", true, false)
	var before: Array[Transform3D] = []
	world.update(0.0, build.land.canopy(0.0))
	for node: Node in nodes:
		before.append(_placed(node, build.content))
	var moving := {}  # node -> true
	for part: float in [0.25, 0.5, 0.75]:
		var there := route.length * part
		world.update(there, build.land.canopy(there))
		for n in nodes.size():
			if nodes[n] is MeshInstance3D and not _placed(nodes[n], build.content).is_equal_approx(before[n]):
				moving[nodes[n]] = true
	var names := PackedStringArray()  # what a triangle is of
	var notes := PackedStringArray()  # the mesh it came from, for --where
	var movers: Array = []  # [node, name's index, surfaces, box]
	for node: Node in nodes:
		if moving.has(node):
			var mesh := (node as MeshInstance3D).mesh
			if mesh:
				var surfaces := _arrays(mesh, "(moving)")
				movers.append([node, names.size(), surfaces, _box(surfaces)])
				names.append("(moving)")
				notes.append("%s, moving" % mesh.get_class())
		else:
			_read(node as GeometryInstance3D, build.content, ground, things, names, notes)
	if world.has_method("solids"):
		names.append("World.solids()")
		notes.append("")
		var pieces: Array = []
		_gather(world.call("solids", build.land), pieces)
		for piece: Array in pieces:
			var v: PackedVector3Array = piece[0]
			var idx: PackedInt32Array = piece[3]
			for t in range(0, idx.size(), 3):
				ground.add(v[idx[t]], v[idx[t + 1]], v[idx[t + 2]], names.size() - 1)
	if ground.from.is_empty() and things.from.is_empty() and movers.is_empty():
		_unread = "no triangle of it was read"
		return 0

	var found := {}  # what -> [[from, to, worst]]
	for place: Array in places:
		s = place[0]
		for q: Vector3 in place[4]:
			var over := ground.above(q)
			if over[0] < INF and not _carries_a_leg(route, q, over[0]):
				_note(found, "ground over the road, " + names[ground.from[over[1]]], s, over[0] + 0.2, step,
					ground, over[1], notes)
		var lid := ground.above(place[3])
		if lid[0] < INF and not _carries_a_leg(route, place[3], lid[0]):
			_note(found, "ground over the camera, " + names[ground.from[lid[1]]], s, 0.0, step, ground, lid[1], notes)
		var near := things
		if movers:
			world.update(s, build.land.canopy(s))
			near = _moved(movers, build.content, place, things)
		var between := {}
		ground.through(place[2], place[3], names, between)
		for name: String in between:
			_note(found, "ground between rider and camera, " + name, s, 0.0, step, ground, between[name][0], notes)
		between = {}
		things.through(place[2], place[3], names, between)
		if near != things:
			near.through(place[2], place[3], names, between)
		for name: String in between:
			var grid := things if name != "(moving)" else near
			_note(found, "between rider and camera: " + name, s, 0.0, step, grid, between[name][0], notes)
		var middle := route.point(s)
		var across := route.right(s)
		var inside := {}  # name -> [triangle, highest over the road, nearest the middle]
		for seg: Array in place[1]:
			var hit := {}
			things.through(seg[0], seg[1], names, hit)
			if near != things:
				near.through(seg[0], seg[1], names, hit)
			for name: String in hit:
				var off: Vector3 = hit[name][1] - middle
				var e: Array = inside.get_or_add(name, [hit[name][0], 0.0, HALF])
				e[1] = maxf(e[1], off.y)
				e[2] = minf(e[2], absf(off.dot(across)))
		for name: String in inside:
			var e: Array = inside[name]
			var grid := things if name != "(moving)" else near
			_note(found, "in the rider's way: " + name, s, e[1], step, grid, e[0], notes, e[2])

	# The posts, the beam and the board of a race's gantries, on whichever side of
	# the road: nothing may stand through them.
	for gantry: Array in gantries:
		for seg: Array in gantry[2]:
			var hit := {}
			ground.through(seg[0], seg[1], names, hit)
			things.through(seg[0], seg[1], names, hit)
			for name: String in hit:
				var grid := ground if ground.from.size() > hit[name][0] and names[ground.from[hit[name][0]]] == name else things
				_note(found, "through the %s gantry: %s" % [gantry[0], name], gantry[1], (hit[name][1] - route.point(gantry[1])).y,
					step, grid, hit[name][0], notes)

	var count := 0
	var whats := found.keys()
	whats.sort()
	for what: String in whats:
		var spans: Array = found[what]
		count += spans.size()
		var text := PackedStringArray()
		var metres := 0.0
		var high := 0.0
		var near := INF
		for e: Array in spans:
			metres += e[1] - e[0] + step
			high = maxf(high, e[2])
			near = minf(near, e[4])
		for e: Array in spans.slice(0, 12):
			var more := ""
			if e[4] < INF:
				more = " (to %.1f m over, %.1f m from the middle)" % [e[2], e[4]]
			elif e[2] > 0.0:
				more = " (up to %.1f m over)" % e[2]
			text.append("%.0f-%.0f m%s" % [e[0], e[1], more])
		var worst := " (to %.1f m over, %.1f m from the middle at worst)" % [high, near] if near < INF else ""
		print("%s: %s: %d stretches, %.0f m%s: %s%s" % [id, what, spans.size(), metres, worst, ", ".join(text),
			", ..." if spans.size() > 12 else ""])
		if _where:
			for e: Array in spans.slice(0, 12):
				print("    %.0f m: %s" % [e[0], e[3]])
	if count == 0:
		print("%s: rider's way and camera clear over %.0f m, every %.0f m (%d and %d triangles near)" %
			[id, route.length, step, ground.from.size(), things.from.size()])
	return count


## Whether what hangs `up` over `q` is another leg of the road, high above.
func _carries_a_leg(route: Route, q: Vector3, up: float) -> bool:
	if up < HEADROOM:
		return false
	var hit := q.y + up
	for p: Vector3 in route.pos:
		if p.y - hit > -LEG_UNDER and p.y - hit < LEG_DEEP and Vector2(p.x - q.x, p.z - q.z).length() < LEG_ASIDE:
			return true
	return false


## [kind, metres, [segments]] of the two gantries of a lap, as core/gantry.gd builds them.
func _gantry_places(route: Route) -> Array:
	var list := []
	for gantry: Array in [[Gantry.FINISH, 0.0], [Gantry.FLAMME_ROUGE, route.length - 1000.0]]:
		var at := Gantry.placed(route, gantry[1])
		var top := Gantry.top(gantry[0])
		var segments := []
		for side: float in [-1.0, 1.0]:
			for off: float in [-0.12, 0.12]:
				var x := side * Gantry.POST_AT + off
				segments.append([at * Vector3(x, 0.45, 0), at * Vector3(x, top, 0)])
		for y: float in [Gantry.UNDER, (Gantry.UNDER + top) / 2.0, top]:
			for z: float in [-0.1, 0.0, 0.1]:
				segments.append([at * Vector3(-Gantry.POST_AT, y, z), at * Vector3(Gantry.POST_AT, y, z)])
		list.append([gantry[0], gantry[1], segments])
	return list


## One mesh, or every instance of a MultiMesh, into the grid it belongs to.
func _read(node: GeometryInstance3D, content: Node, ground: Grid, things: Grid,
		names: PackedStringArray, notes: PackedStringArray) -> void:
	if not _shown(node, content):
		return
	var at := _placed(node, content)
	if node.visibility_range_begin > FAR_LEVEL:
		return
	var mesh: Mesh
	var transforms: Array[Transform3D] = []
	if node is MeshInstance3D:
		mesh = (node as MeshInstance3D).mesh
		transforms.append(at)
	elif node is MultiMeshInstance3D:
		var mm := (node as MultiMeshInstance3D).multimesh
		if not mm or mm.instance_count == 0:
			return
		mesh = mm.mesh
		# From the buffer: get_instance_transform() answers identity with no
		# renderer, and every plant would be read at its cell's middle.
		var buffer := mm.buffer
		var stride := 12 + (4 if mm.use_colors else 0) + (4 if mm.use_custom_data else 0)
		if buffer.size() < mm.instance_count * stride:
			_unread = "a MultiMesh's instances cannot be read (run it with a renderer: tools/check_ground.sh)"
			return
		var n := mm.instance_count if mm.visible_instance_count < 0 else mm.visible_instance_count
		for i in n:
			var o := i * stride  # three rows of four: the basis and the origin
			transforms.append(at * Transform3D(
				Vector3(buffer[o], buffer[o + 4], buffer[o + 8]), Vector3(buffer[o + 1], buffer[o + 5], buffer[o + 9]),
				Vector3(buffer[o + 2], buffer[o + 6], buffer[o + 10]), Vector3(buffer[o + 3], buffer[o + 7], buffer[o + 11])))
	else:
		return  # particles and the like: nothing solid
	if not mesh:
		return
	var bounds: Variant = mesh.get("custom_aabb")
	if bounds is AABB and (bounds as AABB).size.x >= EVERYWHERE:
		return
	var kind: String = node.get_meta("kind", "(extras)")
	var material := node.material_override as ShaderMaterial
	if kind == "(extras)" and material and material.shader:
		var shader := material.shader.resource_path.get_file().get_basename()
		if shader in NOT_SOLID:
			return
		if shader != "":
			kind = "(extras, %s)" % shader
	var grid := ground if kind == "(terrain)" else things
	var of := names.size()
	names.append(kind)
	notes.append("%s at %s" % [mesh.get_class(), at.origin])
	var surfaces := _arrays(mesh, kind)
	var box := _box(surfaces)
	for t in transforms:
		var world_box := t * box
		if not grid.reaches(world_box.position, world_box.end):
			continue
		for surface: Array in surfaces:
			var v: PackedVector3Array = t * (surface[0] as PackedVector3Array)
			var idx: PackedInt32Array = surface[1]
			for i in range(0, idx.size() - 2, 3):
				grid.add(v[idx[i]], v[idx[i + 1]], v[idx[i + 2]], of)


func _placed(node: Node, content: Node) -> Transform3D:
	var at := Transform3D.IDENTITY
	while node != content:
		if node is Node3D:
			at = (node as Node3D).transform * at
		node = node.get_parent()
	return at


func _shown(node: Node, content: Node) -> bool:
	while node != content:
		if node is Node3D and not (node as Node3D).visible:
			return false
		node = node.get_parent()
	return true


## [[vertices, indices]] of each surface of triangles.
func _arrays(mesh: Mesh, kind: String) -> Array:
	if _surfaces.has(mesh):
		return _surfaces[mesh]
	var list: Array = []
	for k in mesh.get_surface_count():
		if mesh is ArrayMesh and (mesh as ArrayMesh).surface_get_primitive_type(k) != Mesh.PRIMITIVE_TRIANGLES:
			continue
		var a := mesh.surface_get_arrays(k)
		if a.is_empty() or a[Mesh.ARRAY_VERTEX] == null:
			_unread = "a mesh of kind %s gives no arrays" % kind
			continue
		var v := PackedVector3Array(a[Mesh.ARRAY_VERTEX])
		var idx := PackedInt32Array()
		if a[Mesh.ARRAY_INDEX] != null:
			idx = a[Mesh.ARRAY_INDEX]
		if idx.is_empty():
			idx.resize(v.size())
			for i in v.size():
				idx[i] = i
		list.append([v, idx])
	_surfaces[mesh] = list
	return list


func _box(surfaces: Array) -> AABB:
	var box := AABB()
	var first := true
	for surface: Array in surfaces:
		for p: Vector3 in surface[0]:
			box = AABB(p, Vector3.ZERO) if first else box.expand(p)
			first = false
	return box


## A grid of what moving things have near one place, as they are now.
func _moved(movers: Array, content: Node, place: Array, none: Grid) -> Grid:
	var grid := Grid.new()
	for seg: Array in place[1]:
		grid.want(seg[0], seg[1])
	grid.want(place[2], place[3])
	for mover: Array in movers:
		var node := mover[0] as MeshInstance3D
		if not _shown(node, content) or node.visibility_range_begin > FAR_LEVEL:
			continue
		var at := _placed(node, content)
		var box: AABB = at * (mover[3] as AABB)
		if not grid.reaches(box.position, box.end):
			continue
		for surface: Array in mover[2]:
			var v: PackedVector3Array = at * (surface[0] as PackedVector3Array)
			var idx: PackedInt32Array = surface[1]
			for i in range(0, idx.size() - 2, 3):
				grid.add(v[idx[i]], v[idx[i + 1]], v[idx[i + 2]], mover[1])
	return grid if grid.from.size() else none


## Every [vertices, normals, colours, indices, ...] in what World.solids()
## returns, however deep: worlds lay their arrays out their own way.
func _gather(from: Variant, into: Array) -> void:
	if not from is Array:
		return
	if from.size() >= 4 and from[0] is PackedVector3Array and from[3] is PackedInt32Array:
		into.append(from)
		return
	for e: Variant in from:
		_gather(e, into)


func _note(found: Dictionary, what: String, s: float, how: float, step: float,
		grid: Grid, triangle: int, notes: PackedStringArray, off := INF) -> void:
	if not found.has(what):
		found[what] = []
	var spans: Array = found[what]
	if not spans.is_empty() and s - spans[-1][1] <= step * 3.0:
		spans[-1][1] = s
		spans[-1][2] = maxf(spans[-1][2], how)
		spans[-1][4] = minf(spans[-1][4], off)
	else:
		var note := ""
		if _where:
			note = "%s, triangle %s %s %s" % [notes[grid.from[triangle]], grid.v[triangle * 3],
				grid.v[triangle * 3 + 1], grid.v[triangle * 3 + 2]]
		spans.append([s, s, how, note, off])
