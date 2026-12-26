extends SceneTree
## Looks for road with nothing under it, which check_ground.gd cannot see: every
## STEP along the lap, under the road's middle and both its edges, something
## must lie within DEEP below: the land, or a triangle of World.solids().
##
## Exit code 0: carried everywhere. 1: a stretch is not. Headless is enough:
## nix develop -c godot --headless --path . -s tools/check_support.gd [-- world]

const STEP := 2.0
const HALF := 1.62  ## m, the road ribbon's half width (core/terrain.gd)
const DEEP := 1.0  ## m under the road; a shelf's floor lies 0.3 under it
const CELL := 8.0

var _cells := {}  ## Vector2i -> Array of [a, b, c]


func _initialize() -> void:
	var args := OS.get_cmdline_user_args()
	var world := World.load_world(args[0] if args else "white_rim")
	var route := Route.load_file(world.route_path())
	var land: Variant = world.make_land(route)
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
				held = held and (_on_land(land, q) or _on_solid(q))
		if not held and from < 0.0:
			from = s
		elif held and from >= 0.0:
			print("nothing under the road: %.0f-%.0f m" % [from, s - STEP])
			bare += 1
			from = -1.0
		s += STEP
	print("%s: %d stretches of road not carried, over %.0f m" % [world.id, bare, route.length])
	quit(1 if bare else 0)


func _on_land(land: Variant, q: Vector3) -> bool:
	# A gorge's own `height` answers the road's near the road: ask what it draws.
	var y: float
	if "gorge" in land and q.z > land.edge_z(q.x) + 3.0:
		y = land.gorge.drawn(q.x, q.z)
	else:
		y = land.height(q.x, q.z)
	return y >= q.y - DEEP


func _on_solid(q: Vector3) -> bool:
	for t: Array in _cells.get(Vector2i(floori(q.x / CELL), floori(q.z / CELL)), []):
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
					if not _cells.has(key):
						_cells[key] = []
					_cells[key].append(t)
		return
	for e: Variant in from:
		_gather(e)
