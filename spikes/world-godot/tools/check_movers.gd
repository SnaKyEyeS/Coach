extends SceneTree
## Looks for a landmark's moving part over the road: within MARGIN of the
## road's edge in plan, from the road's height to HIGH over it.
##   A part that turns (a node with the meta "turns", its axis) is swept over a
##   full turn, at the largest size World.update() gives it anywhere on the lap
##   (a far mark drawn larger than life is over the road it is seen against).
##   A part that World.update() moves or resizes (a barge) is asked every STEP
##   of the lap, where it is then and near that rider.
## Read from the extras' meshes; what a shader moves (wind, birds, clouds) is
## not seen. Exit code 0: clear. 1: something over the road. Headless is enough:
## godot --headless --path . -s tools/check_movers.gd [-- world...]

const Built := preload("built.gd")

const HALF := 1.62  ## m, the road ribbon's half width (core/terrain.gd)
const MARGIN := 1.5  ## m beyond the road's edge: the verge
const HIGH := 60.0  ## m over the road
const STEP := 10.0  ## m between the rider's places for what moves along
const NEAR := 150.0  ## m from the rider
const ANGLES := 720


func _initialize() -> void:
	var args := OS.get_cmdline_user_args()
	var ids: Array = args if args else Array(World.ids())
	var found := 0
	for id: String in ids:
		found += _check(id)
	print("%d worlds: %d moving parts over the road" % [ids.size(), found])
	quit(1 if found else 0)


func _check(id: String) -> int:
	var built := Built.new(id)
	var route := built.route
	var nodes: Array = []
	for e: Array in built.meshes():
		nodes.append(e[0])
	var turning: Array = built.content.find_children("*", "Node3D", true, false).filter(
		func(n: Node) -> bool: return n.has_meta("turns"))
	var found := 0
	var least := INF
	for node: Node3D in turning:
		var at := _nearest_s(route, built.placed(node).origin)
		var largest := 0.0
		var rider := 0.0
		while rider < route.length:
			built.world.update(rider, built.land.canopy(rider))
			largest = maxf(largest, built.placed(node).basis.get_scale().x)
			rider += STEP
		rider = 0.0
		while rider < route.length:
			built.world.update(rider, built.land.canopy(rider))
			if built.placed(node).basis.get_scale().x >= largest:
				break
			rider += STEP
		node.rotation = Vector3.ZERO
		var axis: Vector3 = (node.get_meta("turns") as Vector3).normalized()
		var rings := _rings(node, axis)
		var placed := built.placed(node)
		var across := axis.cross(Vector3.UP if absf(axis.y) < 0.9 else Vector3.RIGHT).normalized()
		var other := axis.cross(across)
		var worst := INF
		for ring: Vector2 in rings:
			for i in ANGLES:
				var a := TAU * i / ANGLES
				var q := placed * (axis * ring.y + (across * cos(a) + other * sin(a)) * ring.x)
				worst = minf(worst, _aside(route, q))
		least = minf(least, worst)
		if worst < HALF + MARGIN:
			found += 1
			print("%s: what turns at %.0f m comes to %.1f m from the road's middle at %.2f times its size (%.1f wanted)" % [id, at, worst, largest, HALF + MARGIN])

	# What update() moves or resizes along the way.
	var before := {}
	for node: MeshInstance3D in nodes:
		before[node] = built.placed(node)
	var movers := {}
	for part: float in [0.2, 0.5, 0.8]:
		var there := route.length * part
		built.world.update(there, built.land.canopy(there))
		for node: MeshInstance3D in nodes:
			if not built.placed(node).is_equal_approx(before[node]):
				movers[node] = true
	for node: MeshInstance3D in movers.keys():
		var up: Node = node
		while up != built.content:
			if up.has_meta("turns"):
				movers.erase(node)  # swept above
			up = up.get_parent()
	var points := {}
	for node: MeshInstance3D in movers:
		points[node] = _samples(node.mesh, 1.0)
	var over := {}
	var s := 0.0
	while s < route.length:
		built.world.update(s, built.land.canopy(s))
		for node: MeshInstance3D in movers:
			if over.has(node) or not built.shown(node):
				continue
			var placed := built.placed(node)
			var box: AABB = placed * node.mesh.get_aabb()
			if box.get_center().distance_to(route.point(s)) > NEAR + box.size.length() * 0.5:
				continue
			for p: Vector3 in points[node]:
				if _aside(route, placed * p) < HALF + MARGIN:
					over[node] = s
					break
		s += STEP
	for node: MeshInstance3D in over:
		found += 1
		print("%s: what moves along is over the road for a rider at %.0f m (at %s)" % [id, over[node], built.placed(node).origin])
	var clear := "" if least == INF else ", what turns no nearer than %.1f m to the road's middle" % least
	print("%s: %d turning, %d moving along, %d over the road%s" % [id, turning.size(), movers.size(), found, clear])
	built.discard()
	return found


## The road's middle from `q` in plan, INF where `q` is under the road or high
## over it.
func _aside(route: Route, q: Vector3) -> float:
	var near := route.nearest(q.x, q.z, 24.0)
	if near[0] > 24.0:
		return INF
	var up: float = q.y - route.point(near[1]).y
	return near[0] if up > -0.5 and up < HIGH else INF


func _nearest_s(route: Route, q: Vector3) -> float:
	var best := 0.0
	var far := INF
	for i in route.pos.size():
		var d := Vector2(route.pos[i].x - q.x, route.pos[i].z - q.z).length()
		if d < far:
			far = d
			best = i * Route.STEP
	return best


## What a turning node's meshes sweep, as rings about its axis: [radius, along
## the axis], to a hand's breadth.
func _rings(node: Node3D, axis: Vector3) -> Array:
	var rings := {}
	var meshes: Array = node.find_children("*", "MeshInstance3D", true, false)
	if node is MeshInstance3D:
		meshes.append(node)
	for mi: MeshInstance3D in meshes:
		var at := Transform3D.IDENTITY
		var up: Node = mi
		while up != node:
			at = (up as Node3D).transform * at
			up = up.get_parent()
		for p: Vector3 in _samples(mi.mesh, 0.25):
			var q := at * p
			var along := q.dot(axis)
			var r := (q - axis * along).length()
			rings[Vector2i(roundi(r * 5.0), roundi(along * 5.0))] = Vector2(r, along)
	return rings.values()


## Points all over a mesh's triangles, no further apart than about `gap`.
func _samples(mesh: Mesh, gap: float) -> PackedVector3Array:
	var out := PackedVector3Array()
	for surface: Array in Built.surfaces(mesh):
		var v: PackedVector3Array = surface[0]
		var idx: PackedInt32Array = surface[1]
		for i in range(0, idx.size() - 2, 3):
			var a := v[idx[i]]
			var b := v[idx[i + 1]]
			var c := v[idx[i + 2]]
			var n := clampi(ceili(maxf(a.distance_to(b), maxf(b.distance_to(c), c.distance_to(a))) / gap), 1, 64)
			for u in n + 1:
				for w in n + 1 - u:
					out.append(a + (b - a) * (float(u) / n) + (c - a) * (float(w) / n))
	return out
