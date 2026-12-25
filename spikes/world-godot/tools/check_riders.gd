extends SceneTree
## The riders of a race: that they glide between two tellings (at the seam of a
## lap, when a telling is late or missing, in a pause, after a correction), take
## their places at the start, are seen coming and passing and left out only when
## they would cover the rider, ride where they are told across the road, stand
## with a foot down when stopped, sprint, wear what tells them apart, are drawn
## at three levels of detail, are named only where they can be seen, and add
## nothing to a ride without them. Nothing here looks at a picture: the shaders
## are tools/rider_shots.gd's to show. Exit code 1 if any check fails.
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
	_across()
	_nonsense()
	_stopping()
	_looks()
	_meshes()
	await _in_a_world()
	await _before_the_world()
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


## Told where across the road, drawn there; off the road it is the teller's
## fault and the rider is held at the edge.
func _across() -> void:
	for aside: float in [0.0, 0.5, -0.5, 1.2, -1.4]:
		_check(RiderField.lateral(aside) == aside, "%.1f m aside is drawn %.1f m aside" % [aside, aside])
	_check(absf(RiderField.lateral(0.5) - RiderField.lateral(0.0) - 0.5) < 1e-6 \
		and RiderField.lateral(2.5) == RiderField.EDGE and RiderField.lateral(-2.5) == -RiderField.EDGE,
		"nobody is drawn off the road")
	_check(RiderField.EDGE < Landscape.HALF_ROAD, "the edge is on the road")


func _nonsense() -> void:
	var field := RiderField.new()
	var list := func(bad: Variant) -> Array:
		return [{"id": "b1", "along_m": bad, "aside_m": 0.0, "speed_mps": SPEED},
			{"id": "b2", "along_m": 20.0, "aside_m": bad, "speed_mps": bad, "power_w": bad, "cadence": bad, "colour": bad},
			"not a rider", {"along_m": 3.0}, {"id": null, "along_m": 3.0},
			{"id": "b3", "along_m": 30.0, "aside_m": 0.5, "speed_mps": SPEED, "colour": 3}]
	for bad: Variant in [null, NAN, INF, "x"]:
		field.riders = {}
		field.tell(list.call(bad))
		field.advance(DT)
		_check(not field.riders.has("b1") and field.riders.size() == 2 and field.riders.has("b3"),
			"%s for a place costs that rider only" % str(bad))
		_check(field.riders.has("b2") and field.riders.b2.aside == 0.0 and field.riders.b2.speed == 0.0 \
			and is_nan(field.riders.b2.power) and field.riders.b2.colour == -1, "%s for a figure is as none" % str(bad))
	field.tell(_one(10.0, SPEED, {"aside_m": 0.5}))
	field.tell(_one(NAN, SPEED, {"aside_m": -0.5}))
	field.advance(DT)
	_check(field.riders.b1.told_along == 10.0 and field.riders.b1.told_aside == 0.5,
		"one whose place is lost keeps his last one")


func _stopping() -> void:
	var pose := RiderPose.new()
	pose.cadence = 80.0
	for i in 120:
		pose.advance(0.0, DT)
	_check(pose.rest() == 0.0, "the view's own rider, outside a race, does not put a foot down")
	pose.may_rest = true
	for i in 120:
		pose.advance(0.0, DT)
	var left: Vector3 = pose.parts()[RiderPose.Part.LEGS + 2].origin
	_check(pose.rest() > 0.99 and left.distance_to(RiderPose.FOOT_DOWN) < 0.01, "one who stops puts his left foot down")
	_check(pose.parts()[RiderPose.Part.HIPS].origin.z < -0.15 and pose.throw > 0.05, "off the saddle, the bike leant")
	var crank := pose.angle
	pose.advance(0.0, DT)
	_check(absf(angle_difference(crank, pose.angle)) < 0.002, "and his legs still")
	for i in 120:
		pose.advance(SPEED * DT, DT)
	_check(pose.rest() < 0.01, "and takes it up as he rides off")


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
		var loaded := World.load_world(id)
		var own: Color = (loaded.rider_material("jersey") as ShaderMaterial).get_shader_parameter("albedo")
		var skin: Color = (loaded.rider_material("skin") as ShaderMaterial).get_shader_parameter("albedo")
		for i in kits.size():
			_check(_apart(kits[i].main, own) > 0.25, "jersey %d is not the rider's own in %s" % [i + 1, id])
			for part: String in ["main", "accent"]:
				var colour: Color = kits[i][part]
				var bare := _like_skin(colour)
				for tone: Color in RiderLooks.SKINS:
					bare = bare or _lab(colour).distance_to(_lab(skin * tone)) < 22.0
				_check(not bare, "jersey %d's %s is not the colour of skin in %s" % [i + 1, part, id])


## Tan, brown or peach: what a world's warm or cool light leaves looking bare.
func _like_skin(c: Color) -> bool:
	return c.h > 0.02 and c.h < 0.125 and c.s > 0.2 and c.s < 0.72


## CIE L*a*b*, in which a distance is near to how different two colours look.
func _lab(c: Color) -> Vector3:
	var l := c.srgb_to_linear()
	var f := func(t: float) -> float:
		return pow(t, 1.0 / 3.0) if t > 0.008856 else 7.787 * t + 16.0 / 116.0
	var x: float = f.call((0.4124 * l.r + 0.3576 * l.g + 0.1805 * l.b) / 0.9505)
	var y: float = f.call(0.2126 * l.r + 0.7152 * l.g + 0.0722 * l.b)
	var z: float = f.call((0.0193 * l.r + 0.1192 * l.g + 0.9505 * l.b) / 1.089)
	return Vector3(116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z))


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

	await _pausing(view)
	_passing(view, Vector2.ZERO, "with the world's camera")
	_passing(view, Vector2(-1.3, 1.2), "with the higher camera")
	view.race_camera = Vector2.ZERO
	_starting(view)
	_far_and_near(view)
	_sprinting(view)
	_colours(view)
	_named(view)
	_coming_and_going(view)
	await _made_once(view, nodes)
	view.free()


## Everybody `gaps` metres ahead of the rider at `at`, standing or riding.
func _field_at(at: float, gaps: Array, speed := SPEED, aside := 0.5) -> Array:
	var list: Array = [{"id": "me", "along_m": at, "aside_m": aside, "speed_mps": speed}]
	for i in gaps.size():
		list.append({"id": "b%d" % (i + 1), "along_m": at + gaps[i][0], "aside_m": gaps[i][1],
			"speed_mps": speed, "colour": i + 1})
	return list


## Puts the field there afresh and holds the view's rider at `at`.
func _set_down(view: WorldView, at: float, list: Array) -> void:
	view.set_riders([])
	view.set_motion(list[0].speed_mps)
	view.jump(at)
	view.set_riders(list)
	view.settle(at)


func _pausing(view: WorldView) -> void:
	var at := 1300.0
	_set_down(view, at, _field_at(at, [[6.0, -0.5]]))
	view.manual = false
	view.pause()
	var standing: Vector3 = view.riders.members.b1.head
	_check(view.riders.members.b1.pose.rest() == 1.0 and view.rider.pose.rest() == 1.0, "in a pause all stand, a foot down")
	_check(view.scene.render_target_update_mode == SubViewport.UPDATE_ONCE, "and that picture is drawn")
	for i in 10:
		await process_frame
	view.pause()
	_check(view.riders.members.b1.head == standing, "a paused view stands still")
	view.resume()
	view.manual = true
	view.set_motion(SPEED)
	for f in 90:
		if f % 12 == 0:
			view.set_riders(_field_at(at + SPEED * f * DT, [[6.0, -0.5]]))
		view.ride(DT)
	_check(view.riders.members.b1.pose.rest() < 0.05 and view.rider.pose.rest() < 0.05, "and ride off again")


## One who comes from behind and passes: seen as he comes up beside, left out
## only while he would cover the rider.
func _passing(view: WorldView, camera: Vector2, with: String) -> void:
	view.race_camera = camera
	var at := 1300.0
	for side: float in [-0.6, 1.3]:
		var me := 0.3
		var list := func(t: float) -> Array:
			var rel := -7.0 + 2.5 * t
			return [{"id": "me", "along_m": at + SPEED * t, "aside_m": me, "speed_mps": SPEED},
				{"id": "b1", "along_m": at + SPEED * t + rel, "aside_m": side, "speed_mps": SPEED + 2.5}]
		_set_down(view, at, list.call(0.0))
		var missed := 0.0
		var changes := 0
		var was := false
		for f in int(5.6 / DT):
			if f % 12 == 0:
				view.set_riders(list.call(f * DT))
			view.ride(DT)
			var member: Riders.Member = view.riders.members.b1
			var rel: float = -7.0 + 2.5 * f * DT
			if rel > -2.5 and member.shows < 1.0:
				missed = minf(missed, rel)
			if f > 0 and member.hidden != was:
				changes += 1
			was = member.hidden
		_check(missed == 0.0, "%s, one passing %.1f m aside is seen from 2.5 m behind (last missing at %.1f)" %
			[with, absf(side - me), missed])
		_check(changes <= 2, "%s, and does not flicker (%d changes)" % [with, changes])
	# In his own line, two metres back, he is between the eye and the rider.
	_set_down(view, at, _field_at(at, [[-2.0, 0.5]]))
	# The higher camera looks past one who is right behind, and shows him.
	if camera == Vector2.ZERO:
		_check(view.riders.members.b1.shows == 0.0, "%s, one right behind is left out" % with)


func _starting(view: WorldView) -> void:
	for aside: float in [-0.5, 0.5]:
		var at := 1300.0
		view.set_riders([])
		view.set_motion(0.0)
		view.jump(at)
		view.set_riders(_field_at(at, [[0.0, -aside]], 0.0, aside))
		var lateral := (view.rider.global_position - view.route.point(at)).dot(view.route.right(at))
		var other: Vector3 = view.riders.members.b1.head - view.route.point(at)
		_check(absf(lateral - aside) < 0.02, "at the start he is at once where \"me\" is (%.2f for %.2f)" % [lateral, aside])
		_check(absf(other.dot(view.route.right(at)) + aside) < 0.15, "and his neighbour a metre from him")
		_check(view.rider.pose.rest() == 1.0 and view.riders.members.b1.pose.rest() == 1.0, "both standing")
	# Also when the first telling had not got him.
	view.set_riders([])
	view.jump(1300.0)
	view.set_riders(_field_at(1300.0, [[5.0, 0.0]]).slice(1))
	view.set_riders(_field_at(1300.0, [[5.0, 0.0]], SPEED, -1.0))
	var late := (view.rider.global_position - view.route.point(1300.0)).dot(view.route.right(1300.0))
	_check(absf(late + 1.0) < 0.02, "his place is taken on the first telling that has it")


func _far_and_near(view: WorldView) -> void:
	_set_down(view, 1300.0, _field_at(1300.0, [[4.0, -0.5], [30.0, 0.0], [120.0, 0.0]]))
	var counts := view.riders.drawn_at_each_level()
	_check(counts == [1, 1, 1], "near, middle and far riders are drawn at their levels of detail %s" % str(counts))


func _sprinting(view: WorldView) -> void:
	var at := 1300.0
	var list := func(t: float, watts: int) -> Array:
		return [{"id": "me", "along_m": at + SPEED * t, "aside_m": 0.5, "speed_mps": SPEED, "power_w": watts},
			{"id": "b1", "along_m": at + 6.0 + SPEED * t, "aside_m": -0.5, "speed_mps": SPEED, "power_w": watts}]
	_set_down(view, at, list.call(0.0, 180))
	view.ride(1.0)
	_check(not view.rider.pose.sprinting and not view.riders.members.b1.pose.sprinting, "nobody sprints at 180 W")
	for f in 60:
		if f % 12 == 0:
			view.set_riders(list.call(1.0 + f * DT, 700))
		view.ride(DT)
	_check(view.riders.members.b1.pose.sprinting and view.riders.members.b1.pose.parts()[RiderPose.Part.HIPS].origin.y > 0.1,
		"one who gives 700 W is out of the saddle")
	_check(view.rider.pose.sprinting, "and so is the rider when he does")
	view.set_riders([])
	view.ride(DT)
	_check(not view.rider.pose.sprinting and not view.rider.pose.may_rest, "which ends with the race")


func _colours(view: WorldView) -> void:
	_set_down(view, 1300.0, _field_at(1300.0, [[5.0, -0.5], [8.0, 0.5]]))
	var jerseys := []
	for i in 2:
		var told := view.riders.colour_of("b%d" % (i + 1), RiderLooks.Slot.JERSEY)
		var wanted: Color = RiderLooks.jersey(i + 1).main.srgb_to_linear()
		_check(_apart(told, wanted) < 0.01, "rider %d wears the colour he is told" % (i + 1))
		jerseys.append(told)
	var again := _field_at(1300.0, [[5.0, -0.5], [8.0, 0.5]])
	again[1].colour = 5
	view.set_riders(again)
	_check(_apart(view.riders.colour_of("b1", RiderLooks.Slot.JERSEY), RiderLooks.jersey(5).main.srgb_to_linear()) < 0.01,
		"and changes it when told another")


func _named(view: WorldView) -> void:
	_check(WorldView.NAMED_WITHIN <= 60.0, "names are asked for near by only")
	var at := 1300.0
	_set_down(view, at, _field_at(at, [[20.0, -0.5], [70.0, 0.5]]))
	_check(view.head_point("b1").visible, "one 20 m ahead is named")
	var far := view.head_point("b2")
	_check(not far.visible and far.distance > WorldView.NAMED_WITHIN, "one 70 m ahead is not (%.0f m)" % far.distance)
	# From under the land beside the road he is not seen, from above it he is.
	var head: Vector3 = view.riders.members.b1.head
	var eye := view.camera.global_position
	var beside := head + view.route.right(at + 20.0) * 25.0
	beside.y = view.land.height(beside.x, beside.z) - 6.0
	view.camera.look_at_from_position(beside, head)
	_check(not view.head_point("b1").visible, "no name through the ground")
	view.camera.look_at_from_position(beside + Vector3.UP * 60.0, head)
	_check(view.head_point("b1").distance > 60.0 or view.head_point("b1").visible, "over it, one is seen")
	view.camera.look_at_from_position(eye, head)


func _coming_and_going(view: WorldView) -> void:
	var at := 1300.0
	var three := _field_at(at, [[6.0, 0.0], [9.0, 0.0], [12.0, 0.0]])
	_set_down(view, at, three)
	var same: int = view.riders.members.b1.row
	view.set_riders(three.slice(0, 2))
	_check(view.riders.members.size() == 1 and view.riders.members.b1.row == same, "riders go and the others stay")
	view.set_riders(three)
	_check(view.riders.members.size() == 3, "and come")
	var lost := 0
	for i in 3 * Riders.ROWS:
		view.set_riders([three[0], {"id": "n%d" % i, "along_m": at + 5.0, "speed_mps": SPEED}])
		lost += int(not view.riders.members.has("n%d" % i))
	_check(lost == 0, "whoever goes gives his place back (%d found none)" % lost)


func _made_once(view: WorldView, nodes: int) -> void:
	var twenty: Array = []
	for i in 21:
		twenty.append({"id": "b%d" % i, "along_m": 1300.0 + 4.0 * i, "speed_mps": SPEED, "colour": i})
	view.set_riders([])
	view.set_riders(twenty)
	view.ride(DT)
	var with_many := view.scene.find_children("*", "", true, false).size()
	_check(with_many - nodes <= 7, "21 riders are %d nodes" % (with_many - nodes))
	var made: int = (view.world.get("_rider_parts") as Array).size()
	for i in 5:
		view.set_riders([])
		view.set_riders(twenty)
	_check((view.world.get("_rider_parts") as Array).size() == made, "another race makes no new materials")
	view.set_riders([])
	view.ride(DT)
	_check(view.riders == null and view.scene.find_children("*", "", true, false).size() == nodes,
		"without riders the scene is as before")
	for i in 120:
		view.ride(DT)
	_check(view.camera != null and view.head_point("b1").visible == false, "and he rides on")
	view.expect_riders()
	for i in 12:
		await process_frame
	_check(view.scene.find_children("*", "", true, false).size() == nodes, "a race expected leaves nothing in the scene")


## Told or expected while the world is still being built.
func _before_the_world() -> void:
	for told in [true, false]:
		var view: WorldView = VIEW.instantiate()
		view.manual = true
		view.silence_timeout = 0.0
		view.render_size = Vector2i(1920, 1080)
		view.options = {"no-extras": "1", "density": "0.05"}
		root.add_child(view)
		if not told:
			view.prepare("holloway")
			view.expect_riders()
		else:
			view.set_riders(_field_at(0.0, [[6.0, -0.5]], 0.0))
			view.prepare("holloway")
		await view.world_ready
		if told:
			_check(view.riders != null and view.riders.members.has("b1"), "riders told before the world is built are there")
			var lateral := (view.rider.global_position - view.route.point(view.ride_position + 8.0)).dot(view.route.right(8.0))
			_check(view.rider.pose.rest() == 1.0, "standing at their start (%.1f)" % lateral)
		else:
			_check(view.riders == null and view.get("_kit") != null, "a race expected is made ready with the world")
			view.release()
			_check(view.get("_kit") == null, "and dropped with it")
		await process_frame  # not from inside world_ready
		view.free()
