extends SceneTree
## Draws each world's map for the app's route picker: map-dark.webp and
## map-light.webp in the world's folder, and "map" in its world.json (see
## README.md). Everything on it is taken from the built world: the land's
## meshes, the plants, the water, what stands on the ground, and the fields its
## ground shader paints. No road of the route, no names: the app draws those.
##
## Needs no window:
##   godot --headless --path harness -s tools/make_maps.gd -- [world...]

const Painter := preload("map_painter.gd")
## [size, webp quality]: the first that keeps a world's two pictures within
## MOST_BYTES, else the last. A smaller picture reads better than a coarser one.
const SAVINGS := [[1.0, 0.7], [1.0, 0.55], [0.85, 0.55], [0.7, 0.55]]
const MOST_BYTES := 400_000

const MARGIN := 0.10  ## of the route's longer side, shown at least
## The large pane of a 4K screen, which the route fills, and the picture's limits.
const PANE := Vector2(2400, 1280)
const LEAST_SIDE := 1600.0
const MOST_SIDE := 2048.0

## Shaders of the built meshes, by what they are to a map.
const LAND := ["ground", "land", "bank", "meadow", "floor", "fields", "rock", "cliff", "road", "road_evening"]
const WATER := ["water", "lake", "torrent", "fall"]
const BUILT := ["prop", "church", "solid", "paint"]
const WAY := ["way"]
## Plant kinds, by how their names begin.
const PLANTS := {
	Painter.Mark.WOOD: ["fir", "larch", "pine", "poplar", "tree", "willow", "giant", "beech", "trunk", "field_trunk",
		"bole", "far", "apple", "fruit", "crown"],
	Painter.Mark.SCRUB: ["shrub", "bush", "reeds", "brush", "blackbrush", "silver", "alpenrose", "bilberry", "juniper"],
	Painter.Mark.CROP: ["corn", "wheat", "sun", "vine"],
	Painter.Mark.ROCK: ["boulder", "rock", "crag", "block"],
	Painter.Mark.LINE: ["wall", "fence"],
	Painter.Mark.BUILT: ["chapel"],
}


func _init() -> void:
	_run.call_deferred()


func _run() -> void:
	var names := Array(OS.get_cmdline_user_args())
	var failed := 0
	for id: String in (names if names else Array(World.ids())):
		var started := Time.get_ticks_msec()
		var build := WorldBuild.new(id, "", "medium", {}, false)
		build.start()
		while build.busy():
			await process_frame
		build.join()
		if build.error or not _draw(build):
			push_error("%s: no map %s" % [id, build.error])
			failed += 1
		build.discard()
		print("%s: %.1f s" % [id, (Time.get_ticks_msec() - started) / 1000.0])
	quit(1 if failed else 0)


func _draw(build: WorldBuild) -> bool:
	var meshes := _meshes(build.content)
	var plan := _plan(build.route, meshes, build.world.map_bounds(_road_box(build.route)))
	var road := _road_box(build.route)
	var need := minf(PANE.x / road.size.x, PANE.y / road.size.y)
	var long := maxf(plan.size.x, plan.size.y)
	var painter := Painter.new(plan, clampf(need * long, LEAST_SIDE, MOST_SIDE) / long)
	var level := build.world.map_floor()
	if not is_nan(level):
		painter.ground.fill(level)
	_land(painter, meshes)
	_woods(painter, build)
	_parcels(painter, build)
	_plants(painter, build)
	_waters(painter, build, meshes)
	_buildings(painter, meshes)
	var pictures := painter.paint()
	var folder := build.world.dir()
	var entry := {}
	var paper := {}
	var bytes := 0
	var size := Vector2i(painter.width, painter.height)
	for saving: Array in SAVINGS:
		bytes = 0
		size = Vector2i((Vector2(painter.width, painter.height) * saving[0]).round())
		for theme: String in pictures:
			var picture := pictures[theme].duplicate() as Image
			picture.resize(size.x, size.y, Image.INTERPOLATE_LANCZOS)
			var path := folder.path_join("map-%s.webp" % theme)
			if picture.save_webp(path, true, saving[1]) != OK:
				return false
			bytes += FileAccess.get_file_as_bytes(path).size()
		if bytes <= MOST_BYTES:
			break
	for theme: String in pictures:
		entry[theme] = "map-%s.webp" % theme
		paper[theme] = Painter.THEMES[theme].paper
	print("  %dx%d, %d kB" % [size.x, size.y, bytes / 1000])
	# The rectangle as the pixels have it, x east and y north.
	var metres := Vector2(painter.width, painter.height) / painter.ppm
	entry.merge({"west": snappedf(plan.position.x, 0.1), "east": snappedf(plan.position.x + metres.x, 0.1),
		"south": snappedf(-(plan.position.y + metres.y), 0.1), "north": snappedf(-plan.position.y, 0.1),
		"paper": paper})
	return _describe(folder.path_join("world.json"), entry)


## Puts "map" last in world.json, where make_world_json.gd leaves it, and
## leaves the rest of the file's text as it is.
func _describe(path: String, entry: Dictionary) -> bool:
	var text := FileAccess.get_file_as_string(path)
	if not JSON.parse_string(text) is Dictionary:
		push_error("run make_world_json.gd first: " + path)
		return false
	var cut := text.find(",\n\t\"map\": {")
	var head := text.substr(0, cut) if cut >= 0 else text.strip_edges(false).trim_suffix("}").strip_edges(false)
	var map := JSON.stringify(entry, "\t", false).replace("\n", "\n\t")
	FileAccess.open(path, FileAccess.WRITE).store_string("%s,\n\t\"map\": %s\n}\n" % [head, map])
	return true


## Every single mesh of the built world: [mesh, transform, shader, surface,
## whether it is part of the terrain].
func _meshes(content: Node3D) -> Array:
	var out := []
	for node: Node in content.find_children("*", "MeshInstance3D", true, false):
		var m := node as MeshInstance3D
		if not m.mesh:
			continue
		var at := m.transform
		var up := m.get_parent()
		while up != content:
			if up is Node3D:
				at = (up as Node3D).transform * at
			up = up.get_parent()
		for s in m.mesh.get_surface_count():
			var material := m.get_active_material(s) as ShaderMaterial
			if material and material.shader:
				out.append([m.mesh, at, material.shader.resource_path.get_file().get_basename(), s,
					m.get_meta("kind", "") == "(terrain)"])
	return out


func _triangles(entry: Array, each: Callable) -> void:
	var arrays: Array = (entry[0] as Mesh).surface_get_arrays(entry[3])
	var points: PackedVector3Array = arrays[Mesh.ARRAY_VERTEX]
	var at: Transform3D = entry[1]
	var index: Variant = arrays[Mesh.ARRAY_INDEX]
	if index == null or index.is_empty():
		for i in range(0, points.size() - 2, 3):
			each.call(at * points[i], at * points[i + 1], at * points[i + 2])
	else:
		for i in range(0, index.size() - 2, 3):
			each.call(at * points[index[i]], at * points[index[i + 1]], at * points[index[i + 2]])


func _road_box(route: Route) -> Rect2:
	var box := Rect2(route.pos[0].x, route.pos[0].z, 0, 0)
	for p in route.pos:
		box = box.expand(Vector2(p.x, p.z))
	return box


## What the map covers, in plan x and z: the route with a margin, and as far as
## land was built around it.
func _plan(route: Route, meshes: Array, bounds: Rect2) -> Rect2:
	var road := _road_box(route)
	var land := Rect2()
	for entry: Array in meshes:
		if entry[2] in LAND:
			var box: AABB = entry[1] * (entry[0] as Mesh).get_aabb()
			var flat := Rect2(box.position.x, box.position.z, box.size.x, box.size.z)
			land = flat if not land.has_area() else land.merge(flat)
	return road.grow(MARGIN * maxf(road.size.x, road.size.y)).merge(land.intersection(bounds)).intersection(bounds)


func _land(painter: Painter, meshes: Array) -> void:
	for entry: Array in meshes:
		if entry[2] in LAND:
			_triangles(entry, painter.raise)


## The woodland the ground itself shows, beyond the last planted tree too.
func _woods(painter: Painter, build: WorldBuild) -> void:
	var step := 16.0
	var wide := ceili(painter.width / painter.ppm / step)
	var tall := ceili(painter.height / painter.ppm / step)
	var image := Image.create(wide, tall, false, Image.FORMAT_L8)
	for j in tall:
		for i in wide:
			var at := painter.corner + Vector2(i + 0.5, j + 0.5) * step
			var w := build.land.woodness(at.x, at.y)
			image.set_pixel(i, j, Color(w, w, w))
	painter.woods = image


func _parcels(painter: Painter, build: WorldBuild) -> void:
	var half := Vector2i((painter.width + 1) / 2, (painter.height + 1) / 2)
	var ids := PackedInt32Array()
	ids.resize(half.x * half.y)
	var any := false
	for j in half.y:
		for i in half.x:
			var at := painter.corner + Vector2(i * 2 + 1, j * 2 + 1) / painter.ppm
			ids[j * half.x + i] = build.world.map_parcel(build.land, at.x, at.y)
			any = any or ids[j * half.x + i] != 0
		if not any:
			return  # this world paints none
	painter.parcels = ids


func _plants(painter: Painter, build: WorldBuild) -> void:
	var cache: Dictionary = WorldCache.read(build.cache_path)
	for cell: Array in cache.get("cells", []):
		var kind: String = cell[0]
		var mark := -1
		for m: int in PLANTS:
			if PLANTS[m].any(func(start: String) -> bool: return kind.begins_with(start)):
				mark = m
				break
		if mark < 0:
			continue
		var mesh := build.world.mesh(cell[0], cell[1])
		var across := 0.0
		if mesh:
			across = maxf(mesh.get_aabb().size.x, mesh.get_aabb().size.z)
		var buffer: PackedFloat32Array = cell[5]
		var centre: Vector3 = cell[4]
		# Single things keep a least size; a wall is a line of its pieces.
		var least := 2.5 if mark == Painter.Mark.LINE or mark == Painter.Mark.ROCK else 4.0
		for o in range(0, buffer.size(), 16):
			var size := Vector3(buffer[o], buffer[o + 4], buffer[o + 8]).length()
			var at := painter.pixel(centre.x + buffer[o + 3], centre.z + buffer[o + 11])
			if mark == Painter.Mark.LINE:
				# Along the piece's own run.
				var run := Vector2(buffer[o], buffer[o + 8]).normalized() * across * size * 0.5 * painter.ppm
				painter.stroke(mark, at - run, at + run, least * 0.5)
			elif mark == Painter.Mark.BUILT:
				painter.dot(mark, at, maxf(across * size * 0.5 * painter.ppm, 5.0))
			else:
				painter.dot(mark, at, maxf(across * size * 0.5 * painter.ppm, least * 0.5))


func _waters(painter: Painter, build: WorldBuild, meshes: Array) -> void:
	var ponds := build.world.map_ponds(build.land)
	for pond in ponds:
		var outline := PackedVector2Array()
		for p in pond:
			outline.append(painter.pixel(p.x, p.y))
		var triangles := Geometry2D.triangulate_polygon(outline)
		for i in range(0, triangles.size(), 3):
			painter.fill(Painter.Mark.WATER, outline[triangles[i]], outline[triangles[i + 1]],
				outline[triangles[i + 2]], 5.0)
	for entry: Array in meshes:
		var shader: String = entry[2]
		if shader in WAY:
			_triangles(entry, func(a: Vector3, b: Vector3, c: Vector3) -> void:
				painter.fill(Painter.Mark.LINE, painter.pixel(a.x, a.z), painter.pixel(b.x, b.z),
					painter.pixel(c.x, c.z), 3.0))
		if not shader in WATER or (shader == "lake" and not ponds.is_empty()):
			continue
		_triangles(entry, func(a: Vector3, b: Vector3, c: Vector3) -> void:
			# Water under the ground is not seen.
			var mid := (a + b + c) / 3.0
			if mid.y >= painter.height_at(mid.x, mid.z) - 1.5:
				painter.fill(Painter.Mark.WATER, painter.pixel(a.x, a.z), painter.pixel(b.x, b.z),
					painter.pixel(c.x, c.z), 5.0))
	var stream := build.land.water
	for i in range(1, stream.size()):
		if stream[i].distance_to(stream[i - 1]) < 60.0:
			painter.stroke(Painter.Mark.WATER, painter.pixel(stream[i - 1].x, stream[i - 1].z),
				painter.pixel(stream[i].x, stream[i].z), 2.0)


## The footprints of whatever stands on the ground.
func _buildings(painter: Painter, meshes: Array) -> void:
	for entry: Array in meshes:
		# The terrain's own walls and overhangs are the road, not buildings.
		if entry[4] or not entry[2] in BUILT:
			continue
		_triangles(entry, func(a: Vector3, b: Vector3, c: Vector3) -> void:
			var mid := (a + b + c) / 3.0
			var ground := painter.height_at(mid.x, mid.z)
			var above := mid.y - ground
			if ground == Painter.NONE or above < 1.2 or above > 45.0:
				return
			var pa := painter.pixel(a.x, a.z)
			var pb := painter.pixel(b.x, b.z)
			var pc := painter.pixel(c.x, c.z)
			if maxf(pa.distance_to(pb), pa.distance_to(pc)) < 80.0 * painter.ppm:
				painter.fill(Painter.Mark.BUILT, pa, pb, pc, 3.0))
