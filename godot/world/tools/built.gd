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
