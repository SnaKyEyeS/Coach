extends SceneTree
## Stands every world's lead car (core/lead_car.gd) at places of its road: the
## start, spread along it, where it is steepest and where it bends most. At each:
##   - its four wheels are on the ground, within a few centimetres;
##   - no part of it is under the road;
##   - nothing of the ground cuts through its flanks, its ends or its sign.
## And the car is where it is told: its bumper as far from the rider's front tyre
## as the application has them apart, shrinking away far ahead, its wheels
## turning with its speed. What it costs: draws and triangles.
## The meshes of the world (tools/built.gd) and World.solids(), no scatter. Headless:
## godot --headless --path harness -s tools/check_lead_car.gd [-- world...]

const Built := preload("built.gd")
const CELL := 8.0
const OFF := 0.05  ## m a wheel may be over or under the ground
const DRAWS := 5

var _cells := {}
var _failed := 0
var _kinds := {}


func _initialize() -> void:
	var args := OS.get_cmdline_user_args()
	var ids: Array = Array(args) if args else Array(World.ids())
	for id: String in ids:
		_world(id)
	if not args:
		_say("the worlds", _kinds.size() == ids.size(), "each its own model: %s" % [_kinds.keys()])
	print("lead cars: %d faults" % _failed)
	quit(1 if _failed else 0)


func _say(who: String, ok: bool, what: String) -> void:
	if not ok:
		_failed += 1
		print("%s: %s" % [who, what])


func _world(id: String) -> void:
	_cells = {}
	var built := Built.new(id)
	var world := built.world
	var route := built.route
	var land := built.land
	var car := LeadCar.of(world, route, world.lead_car_material())
	car.tell({"rear_m": 100.0, "aside_m": 0.0, "length_m": 4.7, "speed_mps": 8.0})
	_kinds[car.kind] = true

	var places := _places(route)
	for name: String in places:
		var at := car.placed(route, places[name], 0.0)
		for x in range(-1, 2):
			for z in range(-1, 2):
				_cells[_cell(at * Vector3(x * 4.0, 0, z * 4.0))] = []
	# The road and the ground as they are drawn, with what the world sets beside them.
	for node: Array in built.meshes():
		_gather_mesh(node[0], node[1])
	if world.has_method("solids"):
		_gather(world.call("solids", land))
	built.discard()

	var worst := 0.0
	for name: String in places:
		worst = maxf(worst, _stands(id, car, route, name, places[name]))
	_told(id, car, route)
	_signed(id, car)
	var cost := car.cost()
	_say(id, cost.draws == DRAWS, "%d draws" % cost.draws)
	print("%s: %s, %d places, wheels within %.3f m, %d draws, %d triangles" %
		[id, car.kind, places.size(), worst, cost.draws, cost.triangles])
	car.free()


## The roof sign is where the car says it is: who names riders keeps off it.
## What is lit above the lamps is the sign.
func _signed(id: String, car: LeadCar) -> void:
	var lit := (car.get_node("Sign") as MeshInstance3D).mesh.surface_get_arrays(0)[Mesh.ARRAY_VERTEX] as PackedVector3Array
	var top := 0.0
	for v in lit:
		if v.y > 1.2:
			top = maxf(top, v.y)
			_say(id, car.sign_box.grow(0.02).has_point(v), "%s of its sign is outside %s" % [v, car.sign_box])
	_say(id, absf(top - car.sign_box.end.y) < 0.02, "its sign ends at %.2f m, said %s" % [top, car.sign_box])


## Name -> m along the route of the rear bumper.
func _places(route: Route) -> Dictionary:
	var out := {"the start": 10.0}
	for i in range(1, 6):
		out["%d sixths" % i] = route.length * i / 6.0
	var steep := 10.0
	var bent := 10.0
	var crest := 10.0
	var s := 10.0
	while s < route.length - 12.0:
		if absf(route.grade(s)) > absf(route.grade(steep)):
			steep = s
		if absf(Riders.bend(route, s)) > absf(Riders.bend(route, bent)):
			bent = s
		if absf(route.grade(s + 3.0) - route.grade(s - 3.0)) > absf(route.grade(crest + 3.0) - route.grade(crest - 3.0)):
			crest = s
		s += 2.0
	out["the steepest"] = steep - car_half()
	out["the sharpest bend"] = bent - car_half()
	out["the roughest crest"] = crest - car_half()
	return out


func car_half() -> float:
	return 2.35


func _stands(id: String, car: LeadCar, route: Route, name: String, s: float) -> float:
	var at := car.placed(route, s, 0.0)
	var who := "%s at %s (%.0f m)" % [id, name, s]
	var worst := 0.0
	for z: float in car.axles:
		for side: float in [-1.0, 1.0]:
			var foot := at * Vector3(side * (LeadCar.WIDE / 2.0 - 0.04), 0, z)
			var ground := _ground_at(foot)
			var gap := foot.y - ground
			_say(who, not is_nan(ground) and absf(gap) <= OFF, "a wheel is %.3f m off the ground" % gap)
			worst = maxf(worst, absf(gap) if not is_nan(gap) else 9.0)
	var under := 0.0
	var box := AABB()
	for node: Node in car.find_children("*", "MeshInstance3D", true, false):
		var mi := node as MeshInstance3D
		if mi.name == "Body" or mi.name == "Sign":
			box = mi.get_aabb() if not box.has_volume() else box.merge(mi.get_aabb())
			for v: Vector3 in mi.mesh.surface_get_arrays(0)[Mesh.ARRAY_VERTEX]:
				var p := at * v
				var ground := _ground_at(p)
				if not is_nan(ground):
					under = maxf(under, ground - p.y)
	_say(who, under <= 0.0, "%.3f m of it is under the ground" % under)
	_say(who, box.position.y > 0.1 and box.end.y < 2.7, "not from its sills to its sign: %s" % box)
	_say(who, absf(box.size.z - car.length) < 0.01 and absf(box.end.z - car.length / 2.0) < 0.01,
		"not as long as told: %s" % box)
	# Along its flanks and across its ends, at the sill, the waist and the sign.
	for y: float in [box.position.y + 0.1, 1.0, box.end.y]:
		var half := car.length / 2.0
		var wide := box.size.x / 2.0 if y <= 1.2 else 0.55
		var corners := [Vector3(-wide, y, -half), Vector3(wide, y, -half), Vector3(wide, y, half), Vector3(-wide, y, half)]
		for i in 4:
			_say(who, not _cut(at * corners[i], at * corners[(i + 1) % 4]), "the ground cuts it at %.1f m up" % y)
	return worst


## Where it is told, on a road that is as any.
func _told(id: String, car: LeadCar, route: Route) -> void:
	var drawn := func(s: float) -> float: return s
	var me := RiderField.Ride.new()
	me.along = 200.0
	var view := 203.0  ## where he is drawn from, a little off where told
	for ahead: float in [0.25, 0.7, 30.0]:
		car.tell({"rear_m": 200.0 + ahead, "aside_m": 0.0, "length_m": 4.7, "speed_mps": 0.0})
		car.settle()
		car.stand(view, me, drawn)
		var bumper := car.transform * Vector3(0, 0, car.length / 2.0)
		var nose := route.point(view + LeadCar.RIDER_NOSE)
		var apart := Vector2(bumper.x - nose.x, bumper.z - nose.z).length()
		# Along a road, the chord of it is a little shorter than the way.
		_say(id, car.visible and absf(apart - ahead) < 0.05 + ahead * 0.1,
			"the bumper is %.2f m from his wheel, told %.2f" % [apart, ahead])
	for case: Array in [[300.0, 1.0], [415.0, 0.5], [490.0, 0.0]]:
		car.tell({"rear_m": 200.0 + case[0], "aside_m": 0.0, "length_m": 4.7, "speed_mps": 20.0})
		car.settle()
		car.stand(view, me, drawn)
		var size := car.transform.basis.get_scale().x if car.visible else 0.0
		_say(id, absf(size - case[1]) < 0.02, "%.0f m ahead it is %.2f of itself" % [case[0], size])
	var wheels := car.get_node("RearWheels") as Node3D
	var before := wheels.rotation.x
	car.advance(0.05)
	_say(id, not is_equal_approx(wheels.rotation.x, before), "its wheels do not turn")


func _cut(from: Vector3, to: Vector3) -> bool:
	var done := {}
	for i in 5:
		for t: Array in _cells.get(_cell(from.lerp(to, i / 4.0)), []):
			if not done.has(t) and Geometry3D.segment_intersects_triangle(from, to, t[0], t[1], t[2]) != null:
				return true
			done[t] = true
	return false


## The highest ground under or just over `p`; NAN for none.
func _ground_at(p: Vector3) -> float:
	var best := NAN
	for t: Array in _cells.get(_cell(p), []):
		var hit: Variant = Geometry3D.segment_intersects_triangle(p + Vector3(0, 1.0, 0), p - Vector3(0, 10.0, 0),
			t[0], t[1], t[2])
		if hit != null and (is_nan(best) or (hit as Vector3).y > best):
			best = (hit as Vector3).y
	return best


func _cell(q: Vector3) -> Vector2i:
	return Vector2i(floori(q.x / CELL), floori(q.z / CELL))


func _gather_mesh(node: MeshInstance3D, at: Transform3D) -> void:
	for surface: Array in Built.surfaces(node.mesh):
		_gather([at * (surface[0] as PackedVector3Array), null, null, surface[1]])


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
