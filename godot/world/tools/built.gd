extends RefCounted
## A world built as far as the checks without a renderer need it: the land, the
## terrain's meshes and the extras, in nodes that are in no tree. Nothing is
## scattered, so it is quick; and --headless would read every MultiMesh's
## instance as standing at its cell's middle, so MultiMeshes are left to
## check_ground.gd.

var world: World
var route: Route
var land: Landscape
var content := Node3D.new()


func _init(id: String) -> void:
	world = World.load_world(id)
	route = Route.load_file(world.route_path())
	land = world.make_land(route)
	world.settings("")
	var terrain := world.make_terrain(land)
	terrain.begin()
	while not terrain.done():
		OS.delay_msec(5)
	# The order worlds rely on (core/world_build.gd).
	world.sky_material()
	terrain.finish(content)
	var planting := Planting.new(land, world)
	world.extras(content, planting)


## Every mesh of the content that is drawn near: [node, its transform].
func meshes() -> Array:
	var out: Array = []
	for node: Node in content.find_children("*", "MeshInstance3D", true, false):
		var mi := node as MeshInstance3D
		if mi.mesh and mi.visibility_range_begin <= 30.0 and shown(mi):
			out.append([mi, placed(mi)])
	return out


func placed(node: Node) -> Transform3D:
	var at := Transform3D.IDENTITY
	while node != content:
		if node is Node3D:
			at = (node as Node3D).transform * at
		node = node.get_parent()
	return at


func shown(node: Node) -> bool:
	while node != content:
		if node is Node3D and not (node as Node3D).visible:
			return false
		node = node.get_parent()
	return true


## [[vertices, indices]] of each surface of triangles.
static func surfaces(mesh: Mesh) -> Array:
	var out: Array = []
	for k in mesh.get_surface_count():
		if mesh is ArrayMesh and (mesh as ArrayMesh).surface_get_primitive_type(k) != Mesh.PRIMITIVE_TRIANGLES:
			continue
		var a := mesh.surface_get_arrays(k)
		var v: PackedVector3Array = a[Mesh.ARRAY_VERTEX]
		var idx := PackedInt32Array()
		if a[Mesh.ARRAY_INDEX] != null:
			idx = a[Mesh.ARRAY_INDEX]
		if idx.is_empty():
			idx.resize(v.size())
			for i in v.size():
				idx[i] = i
		out.append([v, idx])
	return out


func discard() -> void:
	content.free()


## Triangles by squares of the map, `size` m each, kept only in the squares that
## were asked for beforehand.
class Cells:
	var size: float
	var kept := {}  ## Vector2i -> Array of [a, b, c]

	func _init(p_size: float) -> void:
		size = p_size

	func ask(q: Vector3) -> void:
		kept[key(q)] = []

	func key(q: Vector3) -> Vector2i:
		return Vector2i(floori(q.x / size), floori(q.z / size))

	func near(q: Vector3) -> Array:
		return kept.get(key(q), [])

	func add(v: PackedVector3Array, idx: PackedInt32Array) -> void:
		for i in range(0, idx.size() - 2, 3):
			var t := [v[idx[i]], v[idx[i + 1]], v[idx[i + 2]]]
			var lo: Vector3 = t[0].min(t[1]).min(t[2])
			var hi: Vector3 = t[0].max(t[1]).max(t[2])
			if (hi.x - lo.x) / size * (hi.z - lo.z) / size > kept.size():
				for k: Vector2i in kept:
					if k.x >= floori(lo.x / size) and k.x <= floori(hi.x / size) and k.y >= floori(lo.z / size) and k.y <= floori(hi.z / size):
						kept[k].append(t)
				continue
			for cz in range(floori(lo.z / size), floori(hi.z / size) + 1):
				for cx in range(floori(lo.x / size), floori(hi.x / size) + 1):
					var k := Vector2i(cx, cz)
					if kept.has(k):
						kept[k].append(t)

	## Every [vertices, normals, colours, indices, ...] in `from`, however deep.
	func gather(from: Variant) -> void:
		if not from is Array:
			return
		if from.size() >= 4 and from[0] is PackedVector3Array and from[3] is PackedInt32Array:
			add(from[0], from[3])
			return
		for e: Variant in from:
			gather(e)

	## The highest ground from `over` m above `p` to `under` m below it; NAN for none.
	func ground_at(p: Vector3, over: float, under: float) -> float:
		var best := NAN
		for t: Array in near(p):
			var hit: Variant = Geometry3D.segment_intersects_triangle(p + Vector3(0, over, 0), p - Vector3(0, under, 0),
				t[0], t[1], t[2])
			if hit != null and (is_nan(best) or (hit as Vector3).y > best):
				best = (hit as Vector3).y
		return best

	## Whether the segment passes through a triangle of the squares at `asked`
	## points evenly along it.
	func cuts(from: Vector3, to: Vector3, asked: int) -> bool:
		var done := {}
		for i in asked:
			for t: Array in near(from.lerp(to, i / (asked - 1.0))):
				if not done.has(t) and Geometry3D.segment_intersects_triangle(from, to, t[0], t[1], t[2]) != null:
					return true
				done[t] = true
		return false
