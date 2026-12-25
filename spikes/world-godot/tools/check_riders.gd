extends SceneTree
## The riders of a race: that they glide between two tellings (at the seam of a
## lap, when a telling is late or missing, in a pause, after a correction), that
## an id keeps its looks, that nobody blocks the view, that the point for a name
## is over the head, and that without riders nothing is added. Exit code 1 on
## the first kind of fault.
##
## Usage: godot --headless --path . -s tools/check_riders.gd

const VIEW := preload("../world_view.tscn")
const DT := 1.0 / 60.0
const SPEED := 9.0

var _failed := 0
var _passed := 0


func _init() -> void:
	_run.call_deferred()


func _run() -> void:
	_glides()
	_late_and_paused()
	_corrections()
	_sprints()
	_looks()
	_meshes()
	await _in_a_world()
	print("riders: %d checks passed, %d failed" % [_passed, _failed])
	quit(1 if _failed else 0)


func _check(holds: bool, what: String) -> void:
	if holds:
		_passed += 1
	else:
		_failed += 1
		printerr("check_riders: FAILED: " + what)


func _one(along: float, speed: float, extra := {}) -> Array:
	var entry := {"id": "b1", "along_m": along, "aside_m": 0.0, "speed_mps": speed}
	entry.merge(extra, true)
	return [entry]


## Told five times a second for `seconds`, advanced sixty: the steps.
func _ride(field: RiderField, seconds: float, speed: float, from: float) -> PackedFloat32Array:
	var steps := PackedFloat32Array()
	for f in int(seconds / DT):
		if f % 12 == 0:
			field.tell(_one(from + speed * f * DT, speed))
		var before: float = field.riders.b1.along
		field.advance(DT)
		steps.append(field.riders.b1.along - before)
	return steps


func _glides() -> void:
	var field := RiderField.new()
	var steps := _ride(field, 5.0, SPEED, 100.0)
	var least := INF
	var most := -INF
	for step in steps:
		least = minf(least, step)
		most = maxf(most, step)
	_check(least > SPEED * DT * 0.98 and most < SPEED * DT * 1.02,
		"an even speed is even between tellings (steps %.4f to %.4f)" % [least, most])
	_check(absf(field.riders.b1.along - (100.0 + SPEED * 5.0)) < 0.05, "and he is where he is told to be")


func _late_and_paused() -> void:
	var field := RiderField.new()
	_ride(field, 2.0, SPEED, 0.0)
	var told: float = field.riders.b1.told_along
	for f in int(0.25 / DT):
		field.advance(DT)
	_check(field.riders.b1.speed > SPEED * 0.95, "a telling 0.25 s late is not noticed")
	for f in int(3.0 / DT):
		field.advance(DT)
	var rest: float = field.riders.b1.along
	_check(rest - told < SPEED * (RiderField.HOLD + RiderField.FADE * 0.5) + 0.1 and rest > told,
		"with none he runs on for a moment (%.1f m)" % (rest - told))
	field.advance(DT)
	_check(field.riders.b1.along == rest and field.riders.b1.speed == 0.0, "and then rests")
	field.tell(_one(rest, 0.0))
	for f in 120:
		field.advance(DT)
	_check(field.riders.b1.along == rest, "told to stand, as in a pause, he stands")


func _corrections() -> void:
	for off: float in [8.0, -8.0]:
		var field := RiderField.new()
		_ride(field, 1.0, SPEED, 0.0)
		var from: float = field.riders.b1.told_along + SPEED * 0.2 + off
		var most := 0.0
		var least := INF
		var steps := _ride(field, 4.0, SPEED, from)
		for step in steps:
			most = maxf(most, step)
			least = minf(least, step)
		_check(most <= (SPEED + RiderField.CATCH) * DT + 0.001, "a correction of %.0f m is no jump" % off)
		_check(least >= 0.0, "nobody rolls backwards (%.0f m)" % off)
		var goal: float = field.riders.b1.told_along + SPEED * field.riders.b1.age
		_check(absf(field.riders.b1.along - goal) < 0.1, "and it is made good within 4 s (%.0f m)" % off)
	var far := RiderField.new()
	far.tell(_one(0.0, SPEED))
	far.tell(_one(200.0, SPEED))
	far.advance(DT)
	_check(absf(far.riders.b1.along - 200.0) < 1.0, "another place altogether is jumped to")
	far.tell([])
	_check(far.riders.is_empty(), "an empty list ends the field")


func _sprints() -> void:
	var field := RiderField.new()
	for f in 600:
		if f % 12 == 0:
			field.tell(_one(f * DT * SPEED, SPEED, {"power_w": 180}))
		field.advance(DT)
	_check(not field.riders.b1.sprinting(), "a steady rider does not sprint")
	_check(field.riders.b1.cadence(0.0) > 60.0, "he pedals")
	for f in 120:
		if f % 12 == 0:
			field.tell(_one((600 + f) * DT * SPEED, SPEED, {"power_w": 500}))
		field.advance(DT)
	_check(field.riders.b1.sprinting(), "one who goes from 180 to 500 W does")
	field.tell(_one(720 * DT * SPEED, SPEED, {"power_w": 0}))
	_check(field.riders.b1.cadence(-0.06) == 0.0, "at no power he freewheels")


func _looks() -> void:
	var world := {"black": Color.BLACK, "rim": Color.GRAY, "shoe": Color.WHITE, "skin": Color("#d9a07c")}
	_check(RiderLooks.of("b3", 3, world) == RiderLooks.of("b3", 3, world), "an id keeps its looks")
	var helmets := {}
	for i in range(1, 21):
		helmets[RiderLooks.pick("b%d" % i, "helmet", 4)] = true
	_check(helmets.size() == 4, "all four helmets are worn among 20")
	var kits := []
	for i in range(1, 21):
		kits.append(RiderLooks.jersey(i))
	for i in kits.size():
		for j in i:
			var a: Dictionary = kits[i]
			var b: Dictionary = kits[j]
			_check(_apart(a.main, b.main) > 0.2 or (a.pattern != b.pattern and _apart(a.accent, b.accent) > 0.2),
				"jerseys %d and %d are told apart" % [i + 1, j + 1])
	for id: String in World.ids():
		var own: Color = (World.load_world(id).rider_material("jersey") as ShaderMaterial).get_shader_parameter("albedo")
		for i in kits.size():
			_check(_apart(kits[i].main, own) > 0.25, "jersey %d is not the rider's own in %s" % [i + 1, id])


func _apart(a: Color, b: Color) -> float:
	return Vector3(a.r - b.r, a.g - b.g, a.b - b.b).length()


func _meshes() -> void:
	var last := INF
	for level: int in RiderMesh.Level.values():
		var arrays := RiderMesh.get_level(level).surface_get_arrays(0)
		var faces: float = arrays[Mesh.ARRAY_INDEX].size() / 3.0
		_check(faces < last, "level %d is cheaper than the one before (%d faces)" % [level, faces])
		last = faces
		var sound := true
		for tag: Vector2 in arrays[Mesh.ARRAY_TEX_UV2]:
			sound = sound and tag.x >= 0 and tag.x < RiderLooks.Slot.COUNT and tag.y >= 0 and tag.y < RiderPose.Part.COUNT
		_check(sound, "level %d: every vertex has a colour and a part" % level)


func _in_a_world() -> void:
	var view: WorldView = VIEW.instantiate()
	view.manual = true
	view.silence_timeout = 0.0
	view.render_size = Vector2i(1920, 1080)
	view.size = Vector2(960, 540)
	view.options = {"no-extras": "1", "density": "0.05"}
	root.add_child(view)
	await view.prepare("holloway")
	var length := view.route_length
	var nodes := view.scene.find_children("*", "", true, false).size()
	_check(view.route.loop, "the test's route is a loop")

	# Over the seam, told five times a second with every lap counted.
	var from := length - 20.0
	view.jump(from)
	view.set_motion(SPEED)
	var list := func(t: float) -> Array:
		return [{"id": "me", "along_m": from + SPEED * t, "aside_m": 0.5, "speed_mps": SPEED},
			{"id": "b1", "along_m": from + 8.0 + SPEED * t, "aside_m": -0.5, "speed_mps": SPEED, "colour": 1},
			{"id": "b2", "along_m": from - 3.0 + SPEED * t, "aside_m": 0.5, "speed_mps": SPEED, "colour": 2},
			{"id": "b3", "along_m": from + SPEED * t, "aside_m": -0.6, "speed_mps": SPEED, "colour": 3}]
	view.set_riders(list.call(0.0))
	view.settle(from)
	var last: Vector3 = view.riders.members.b1.head
	var worst := 0.0
	var own := 0.0
	var own_last: Vector3 = view.rider.global_position
	for f in int(5.0 / DT):
		if f % 12 == 0:
			view.set_riders(list.call(f * DT))
		view.ride(DT)
		var head: Vector3 = view.riders.members.b1.head
		if f > 0:
			worst = maxf(worst, head.distance_to(last))
		last = head
		if f > 0:
			own = maxf(own, view.rider.global_position.distance_to(own_last))
		own_last = view.rider.global_position
	_check(view.lap_count == 1, "the seam was crossed")
	# Against the rider himself, whose road it is; a head sways a little more.
	_check(worst < own + 0.04, "nobody jumps at the seam (largest step %.3f m, his %.3f)" % [worst, own])

	_check(view.riders.members.size() == 3, "the rider himself is not drawn twice")
	_check(view.riders.members.b2.hidden and view.riders.members.b2.shows == 0.0, "one just behind is out of the view")
	_check(not view.riders.members.b3.hidden, "one beside him is not")
	_check(not view.riders.members.b1.hidden, "nor one ahead")

	view.set_riders(list.call(5.0) + [{"id": "b4", "along_m": from + SPEED * 5.0 - 2.6, "aside_m": -0.4,
		"speed_mps": SPEED}])
	view.ride(DT)
	_check(view.riders.members.b4.hidden, "nor one behind and a little to the side")

	var ahead := view.head_point("b1")
	_check(ahead.visible and Rect2(Vector2.ZERO, view.size).has_point(ahead.point), "a name has its place")
	var head: Vector3 = view.riders.members.b1.head
	var in_picture := view.camera.unproject_position(head)
	_check(ahead.point.distance_to(in_picture * 0.5) < 0.5, "in the control's own units")
	var feet: Vector2 = view.camera.unproject_position(head - Vector3.UP * 1.6) * 0.5
	_check(ahead.point.y < feet.y, "over his head")
	_check(view.head_point("me").visible, "his own too")
	_check(not view.head_point("b2").visible, "none for one left out")
	_check(not view.head_point("nobody").visible, "none for one who is not there")

	var before: Vector3 = view.riders.members.b1.head
	view.manual = false
	view.pause()
	for i in 10:
		await process_frame
	_check(view.riders.members.b1.head == before, "a paused view stands still")
	view.resume()
	view.manual = true

	var same: int = view.riders.members.b1.row
	view.set_riders(list.call(5.0).slice(0, 2))
	_check(view.riders.members.size() == 1 and view.riders.members.b1.row == same, "riders go and the others stay")
	view.set_riders(list.call(5.0))
	_check(view.riders.members.size() == 3, "and come")
	var twenty: Array = []
	for i in 21:
		twenty.append({"id": "b%d" % i, "along_m": from + 4.0 * i, "speed_mps": SPEED, "colour": i})
	view.set_riders(twenty)
	view.ride(DT)
	var with_many := view.scene.find_children("*", "", true, false).size()
	_check(with_many - nodes <= 7, "21 riders are %d nodes" % (with_many - nodes))

	view.set_riders([])
	view.ride(DT)
	_check(view.riders == null and view.scene.find_children("*", "", true, false).size() == nodes,
		"without riders the scene is as before")
	for i in 120:
		view.ride(DT)
	_check(view.camera != null and view.head_point("b1").visible == false, "and he rides on")
	view.free()
