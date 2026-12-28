extends RefCounted
## Looks for a landmark's moving part over the road: within MARGIN of the
## road's edge in plan, from the road's height to HIGH over it.
##   A part that turns (a node with the meta "turns", its axis) is swept over a
##   full turn, at the largest size World.update() gives it anywhere on the lap
##   (a far mark drawn larger than life is over the road it is seen against).
##   A part that World.update() moves or resizes (a barge) is asked every STEP
##   of the lap, where it is then and near that rider.
##   A part that moves with the ride's time (clouds, birds: World.minutes) is
##   asked every TICK of MINUTES, wherever the rider is.
## And one moment of a ride is one picture: asked twice for the same place and
## time, with a wait between, every part must be where it was.
## Read from the extras' meshes; what a shader moves (wind, painted skies, water)
## is not seen. Run by tools/check_worlds.gd.

const Built := preload("built.gd")

const HALF := 1.62  ## m, the road ribbon's half width (core/terrain.gd)
const MARGIN := 1.5  ## m beyond the road's edge: the verge
const HIGH := 60.0  ## m over the road
const STEP := 10.0  ## m between the rider's places for what moves along
const NEAR := 150.0  ## m from the rider
const ANGLES := 720
const MINUTES := 10.0  ## of a ride that what moves with time is followed over
const TICK := 2.0  ## s between those moments
const WAIT := 40  ## ms of the machine's clock between the two askings of a moment


## The number of faults: moving parts over the road, and parts that are not where
## the ride's moment says. It leaves the world updated and
## turned as it asked for it.
func check(built: Built, id: String) -> int:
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
	_drop_turning(built, movers)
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
	found += _by_time(built, id, nodes)

	var clear := "" if least == INF else ", what turns no nearer than %.1f m to the road's middle" % least
	print("%s: %d turning, %d moving along, %d over the road%s" % [id, turning.size(), movers.size(), found, clear])
	return found + _moments(built, id, nodes)


## Takes what turns out of `movers`: it was swept over its full turn.
func _drop_turning(built: Built, movers: Dictionary) -> void:
	for node: MeshInstance3D in movers.keys():
		var up: Node = node
		while up != built.content:
			if up.has_meta("turns"):
				movers.erase(node)
			up = up.get_parent()


## What moves with the ride's time, followed over MINUTES: the number of parts
## that come over the road.
func _by_time(built: Built, id: String, nodes: Array) -> int:
	var at := built.route.length * 0.5
	_ask(built, at, 0.0)
	var before := {}
	for node: MeshInstance3D in nodes:
		before[node] = built.placed(node)
	var movers := {}
	for minute: float in [0.3, 1.1, 2.9]:
		_ask(built, at, minute)
		for node: MeshInstance3D in nodes:
			if not built.placed(node).is_equal_approx(before[node]):
				movers[node] = true
	var count := movers.size()
	_drop_turning(built, movers)
	var points := {}
	for node: MeshInstance3D in movers:
		points[node] = _samples(node.mesh, 1.0)
	var over := {}
	for tick in int(MINUTES * 60.0 / TICK):
		_ask(built, at, tick * TICK / 60.0)
		for node: MeshInstance3D in movers:
			if over.has(node) or not built.shown(node):
				continue
			var placed := built.placed(node)
			var box: AABB = placed * node.mesh.get_aabb()
			# Far above or far from every road: no point of it need be asked.
			var middle := box.get_center()
			if built.route.nearest(middle.x, middle.z, box.size.length() + 24.0)[0] > box.size.length() + 24.0:
				continue
			for p: Vector3 in points[node]:
				if _aside(built.route, placed * p) < HALF + MARGIN:
					over[node] = tick * TICK
					break
	_ask(built, 0.0, 0.0)
	for node: MeshInstance3D in over:
		print("%s: what moves with time is over the road %.0f s into a ride (at %s)" % [id, over[node], built.placed(node).origin])
	print("%s: %d moving with the ride's time" % [id, count])
	return over.size()


## The number of parts that are elsewhere when the same moment is asked again.
func _moments(built: Built, id: String, nodes: Array) -> int:
	var at := built.route.length * 0.3
	_ask(built, at, 3.0)
	var first := {}
	for node: MeshInstance3D in nodes:
		first[node] = built.placed(node)
	OS.delay_msec(WAIT)
	_ask(built, built.route.length * 0.7, 7.0)
	_ask(built, at, 3.0)
	var moved := 0
	for node: MeshInstance3D in nodes:
		if built.placed(node) != first[node]:
			moved += 1
	if moved:
		print("%s: %d parts are elsewhere at the same moment of a ride: they go by another clock" % [id, moved])
	return moved


func _ask(built: Built, s: float, minutes: float) -> void:
	built.world.minutes = minutes
	built.world.update(s, built.land.canopy(s))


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
