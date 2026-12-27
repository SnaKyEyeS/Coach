extends SceneTree
## Looks for road with nothing under it, which check_ground.gd cannot see: every
## STEP along the lap, under the road's middle and both its edges, a triangle
## must lie within DEEP below: of the terrain as it is meshed, or of
## World.solids(). The mesh and not Landscape.height, which reads between the
## mesh's points and answers wrongly where the land is steep beside the road.
##
## Exit code 0: carried everywhere. 1: a stretch is not. Headless is enough:
## nix develop -c godot --headless --path . -s tools/check_support.gd [-- world]

const STEP := 2.0
const HALF := 1.62  ## m, the road ribbon's half width (core/terrain.gd)
const DEEP := 1.0  ## m under the road; a shelf's floor lies 0.3 under it
const CELL := 8.0

var _cells := {}  ## Vector2i -> Array of [a, b, c], only where the road asks


func _initialize() -> void:
	var args := OS.get_cmdline_user_args()
	var world := World.load_world(args[0] if args else "white_rim")
	var route := Route.load_file(world.route_path())
	var land := world.make_land(route)
	var at := 0.0
	while at < route.length:
		for off: float in [-HALF, 0.0, HALF]:
			_cells[_cell(route.point(at) + route.right(at) * off)] = []
		at += STEP
	var terrain := world.make_terrain(land)
	terrain.begin()
	# Waited for, or the pool complains at exit.
	WorkerThreadPool.wait_for_group_task_completion(terrain._group)
	_gather(terrain.arrays())
	if world.has_method("solids"):
		_gather(world.call("solids", land))
	var bare := 0
	var from := -1.0
	var s := 0.0
	while s < route.length + STEP:
		var held := s >= route.length
		if not held:
			held = true
			for off: float in [-HALF, 0.0, HALF]:
				var q := route.point(s) + route.right(s) * off
				held = held and _carried(q)
		if not held and from < 0.0:
			from = s
		elif held and from >= 0.0:
			print("nothing under the road: %.0f-%.0f m" % [from, s - STEP])
			bare += 1
			from = -1.0
		s += STEP
	print("%s: %d stretches of road not carried, over %.0f m" % [world.id, bare, route.length])
	quit(1 if bare else 0)


func _cell(q: Vector3) -> Vector2i:
	return Vector2i(floori(q.x / CELL), floori(q.z / CELL))


func _carried(q: Vector3) -> bool:
	for t: Array in _cells[_cell(q)]:
		if Geometry3D.segment_intersects_triangle(q + Vector3(0, 0.3, 0), q - Vector3(0, DEEP, 0), t[0], t[1], t[2]) != null:
			return true
	return false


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
