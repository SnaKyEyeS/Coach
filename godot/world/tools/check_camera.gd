extends SceneTree
## Rides every world's whole route (or those named) at 30 frames a second and
## watches the camera against the rider: a jerk is a frame in which the view
## turns, or the eye moves against him, much more than in the frames around it.
## Loops are ridden over their seam. Exit code 1 if any jerk is found.
##
## Usage: godot --headless --path harness -s tools/check_camera.gd -- [--speed 8] [world...]

const TURN := 0.25  ## degrees: more than this beyond the neighbours
const SHIFT := 0.04  ## metres, likewise
const VIEW := preload("../world_view.tscn")


func _init() -> void:
	_run.call_deferred()


func _run() -> void:
	var speed := 8.0
	var names: Array[String] = []
	var args := OS.get_cmdline_user_args()
	var i := 0
	while i < args.size():
		if args[i] == "--speed":
			speed = float(args[i + 1])
			i += 2
			continue
		names.append(args[i])
		i += 1
	var bad := 0
	for id: String in (names if names else World.ids()):
		var view: WorldView = VIEW.instantiate()
		view.manual = true
		view.silence_timeout = 0.0
		view.render_size = Vector2i(1920, 1080)
		view.options = {"no-extras": "1", "density": "0.05"}
		root.add_child(view)
		await view.prepare(id)
		if not view.route:
			bad += 1
		else:
			bad += _ride(view, id, speed)
		view.free()
	quit(1 if bad else 0)


func _ride(view: WorldView, id: String, speed: float) -> int:
	view.set_motion(speed)
	view.settle(0.0)
	var frames := int((view.route_length + 200.0) / speed * 30.0)
	var at := PackedFloat32Array()
	var turn := PackedFloat32Array()
	var shift := PackedFloat32Array()
	var last_look := Vector3.ZERO
	var last_off := Vector3.ZERO
	var fade_in := 0
	for f in frames:
		var before := view.ride_position
		view.ride(1.0 / 30.0)
		var look := -view.camera.global_basis.z
		var off := view.camera.global_position - view.rider.global_position
		# An open route jumps back in the dark; that is not a jerk.
		if view.ride_position < before and not view.route.loop:
			fade_in = 3
		if f > 0:
			at.append(view.ride_position)
			var quiet := fade_in <= 0
			turn.append(rad_to_deg(look.angle_to(last_look)) if quiet else 0.0)
			shift.append(off.distance_to(last_off) if quiet else 0.0)
		fade_in -= 1
		last_look = look
		last_off = off
	var found := 0
	var worst := [0.0, 0.0]
	var quiet_until := 0
	for f in range(3, turn.size() - 3):
		var t := turn[f] - maxf(turn[f - 3], turn[f + 3])
		var s := shift[f] - maxf(shift[f - 3], shift[f + 3])
		worst[0] = maxf(worst[0], t)
		worst[1] = maxf(worst[1], s)
		if (t > TURN or s > SHIFT) and f >= quiet_until:
			quiet_until = f + 60
			found += 1
			if found <= 8:
				print("%s: jerk at %.0f m: view turns %.2f deg (around it %.2f), eye moves %.3f m (%.3f)" %
					[id, at[f], turn[f], turn[f - 3], shift[f], shift[f - 3]])
	var most := 0.0
	for v in turn:
		most = maxf(most, v)
	print("%s: %d frames at %.0f m/s, %d jerks; largest turn %.2f deg a frame, largest step beyond neighbours %.2f deg, %.3f m" %
		[id, turn.size(), speed, found, most, worst[0], worst[1]])
	return found
