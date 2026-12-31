extends SceneTree
## Stills and series of a race's riders in the worlds, to look at them. Time is
## stopped, so a still is the same from run to run.
##
## Needs a window (an off-screen compositor, such as headless weston, serves):
##   godot --path harness -s tools/rider_shots.gd -- OUT WORLD,WORLD SCENE,SCENE [--camera high] [--at M]
## SCENE: wheel, bunch, line, attack, sprint, descent, hairpin, far, grid (the
## start) and the series glide, pass-left, pass-right (one comes from behind and
## passes) and swarm (a bunch goes round the rider).
## Writes OUT/WORLD-SCENE[-high].png; a series writes frames 0.1 s apart.
## `--camera high` is a proposal not yet chosen: the eye 1.2 m higher and 1.3 m
## to the left.

const VIEW := preload("../world_view.tscn")
const HIGH := Vector2(-1.3, 1.2)
const SPEED := 9.0


func _init() -> void:
	Engine.time_scale = 0.0
	_run.call_deferred()


func _run() -> void:
	var args := Array(OS.get_cmdline_user_args())
	var high := false
	var at := NAN
	var i := args.find("--camera")
	if i >= 0:
		high = args[i + 1] == "high"
		args.remove_at(i + 1)
		args.remove_at(i)
	i = args.find("--at")
	if i >= 0:
		at = float(args[i + 1])
		args.remove_at(i + 1)
		args.remove_at(i)
	var out: String = args[0]
	DirAccess.make_dir_recursive_absolute(out)
	for id: String in args[1].split(","):
		var view: WorldView = VIEW.instantiate()
		view.manual = true
		view.silence_timeout = 0.0
		view.render_size = Vector2i(1920, 1080)
		root.add_child(view)
		await view.prepare(id)
		for scene: String in args[2].split(","):
			var s := at if not is_nan(at) else _place(view, scene)
			view.race_camera = HIGH if high else Vector2.ZERO
			view.set_riders([])
			view.set_motion(0.0 if scene == "grid" else SPEED, 88.0)
			view.jump(s)
			var name := "%s-%s%s" % [id, scene, "-high" if high else ""]
			if scene == "glide":
				await _glide(view, s, out.path_join(name))
			elif scene.begins_with("pass") or scene == "swarm":
				await _passing(view, scene, s, out.path_join(name))
			else:
				view.set_riders(field(scene, s))
				view.settle(s)
				await _save(view, out.path_join(name + ".png"))
				print(name, " at ", roundi(s), " m, names at ", _heads(view))
		view.free()
		await process_frame
	quit()


func _save(view: WorldView, path: String) -> void:
	for frame in 16:
		await process_frame
	await RenderingServer.frame_post_draw
	view.scene.get_texture().get_image().save_png(path)


func _heads(view: WorldView) -> String:
	var seen := 0
	for n in range(1, 21):
		if view.head_point("b%d" % n).visible:
			seen += 1
	return "%d riders" % seen


## Two seconds of a ride in frames 0.1 s apart, told five times a second as the
## application would: one rider drawing away, one dropping back, and one telling
## in the middle missing.
func _glide(view: WorldView, s: float, path: String) -> void:
	var told := func(t: float) -> Array:
		var list := field("bunch", s + SPEED * t)
		list[1].along_m += 2.5 * t
		list[1].speed_mps += 2.5
		list[1].power_w = 520.0
		list[4].along_m -= 1.5 * t
		list[4].speed_mps -= 1.5
		return list
	view.set_riders(told.call(0.0))
	view.settle(s)
	var me := s
	for step in 61:
		var t := step / 30.0
		if step % 6 == 0 and step != 30:
			view.set_riders(told.call(t))
			view.set_motion(SPEED, 88.0, NAN, me + SPEED * t)
		if step % 3 == 0:
			await _save(view, "%s-%02d.png" % [path, step / 3])
		view.ride(1.0 / 30.0)
	print(path.get_file(), ": 21 frames")


## Others come from behind at 2.5 m/s more than the rider, told five times a
## second, a frame every 0.1 s until they are well past. A passer comes up in
## the rider's line and pulls out to the side he passes on.
func _passing(view: WorldView, scene: String, s: float, path: String) -> void:
	var me := {"pass-left": 0.6, "pass-right": -0.6, "swarm": 0.1}[scene] as float
	var told := func(t: float) -> Array:
		var list: Array = [{"id": "me", "along_m": s + SPEED * t, "aside_m": me, "speed_mps": SPEED}]
		var others: Array = []  # [metres ahead at the start, aside at the start, aside beside him]
		if scene == "swarm":
			for i in 8:
				others.append([-6.0 - 2.0 * (i / 2), me, -0.9 if i % 2 == 0 else 1.1])
		else:
			others = [[-8.0, me, -0.5 if scene == "pass-left" else 0.5]]
		for i in others.size():
			var rel: float = others[i][0] + 2.5 * t
			var aside: float = lerpf(others[i][1], others[i][2], smoothstep(-6.0, -3.0, rel))
			list.append({"id": "b%d" % (i + 1), "along_m": s + SPEED * t + rel, "aside_m": aside,
				"speed_mps": SPEED + 2.5, "power_w": 260.0, "colour": i + 1})
		return list
	view.set_riders(told.call(0.0))
	view.settle(s)
	var frames := 75 if scene == "swarm" else 50
	for step in frames * 3:
		var t := step / 30.0
		if step % 6 == 0:
			view.set_riders(told.call(t))
			view.set_motion(SPEED, 88.0, NAN, s + SPEED * t)
		if step % 3 == 0:
			await _save(view, "%s-%02d.png" % [path, step / 3])
		view.ride(1.0 / 30.0)
	print(path.get_file(), ": ", frames, " frames")


## A place on the route that suits the scene.
func _place(view: WorldView, scene: String) -> float:
	var places: Array = view.route.data.capture
	var usual := float(view.world.get_script().get_script_constant_map().get("PICTURE_AT", places[0].at))
	if scene == "descent":
		return _extreme(view, func(s: float) -> float: return -view.route.grade(s) - view.route.grade(s + 30.0))
	if scene == "sprint":
		return _extreme(view, func(s: float) -> float: return -absf(view.route.grade(s)) - _turn(view.route, s))
	if scene == "hairpin":
		# Where the road ahead comes round nearest to beside itself.
		return _extreme(view, func(s: float) -> float:
			return _turn(view.route, s + 25.0) - view.route.point(s + 5.0).distance_to(view.route.point(s + 60.0)) / 20.0)
	if scene == "far" or scene == "attack":
		var reach := 150.0 if scene == "far" else 70.0
		return _extreme(view, func(s: float) -> float:
			var v := -_turn(view.route, s) * 2.0
			for k in 5:
				v -= view.route.forward(s).angle_to(view.route.forward(s + reach * k / 4.0))
			return v)
	return usual


func _turn(route: Route, s: float) -> float:
	var sum := 0.0
	for k in 4:
		sum += route.forward(s + k * 15.0).angle_to(route.forward(s + (k + 1) * 15.0))
	return sum


func _extreme(view: WorldView, score: Callable) -> float:
	var best := 0.0
	var most := -INF
	for i in int(view.route_length / 20.0) - 10:
		var s := 40.0 + i * 20.0
		var v: float = score.call(s)
		if v > most:
			most = v
			best = s
	return best


## The riders of a scene, the rider himself at `s`.
static func field(scene: String, s: float) -> Array:
	var me := {"id": "me", "along_m": s, "aside_m": 0.5, "speed_mps": SPEED, "power_w": 190.0}
	var others: Array = []  # [metres ahead, aside, power]
	match scene:
		"grid":
			me.speed_mps = 0.0
			me.aside_m = 0.5
			for i in 20:
				others.append([1.6 * ((i + 1) / 2), -0.5 if i % 2 == 0 else 0.5, 0])
		"wheel":
			me.aside_m = 0.5
			others = [[2.5, 0.5, 210], [4.9, 0.4, 200], [7.0, -0.5, 190]]
		"bunch":
			for i in 10:
				others.append([2.6 + 1.9 * (i / 2) + 0.3 * (i % 2), -0.55 if i % 2 == 0 else 0.55, 180 + i * 4])
			others[9] = [-2.6, -0.4, 190]
			others[8] = [0.1, -0.55, 190]
		"line":
			for i in 20:
				others.append([2.4 * (i - 4) + (1.2 if i >= 4 else -1.5), 0.5 - 0.1 * (i % 3), 200])
		"attack":
			others = [[60.0, -0.8, 640], [3.0, 0.5, 260], [5.5, -0.4, 300], [8.0, 0.6, 250]]
		"sprint":
			others = [[4.0, -0.7, 700], [7.0, 0.8, 650], [9.5, -1.6, 180], [1.5, -0.8, 610]]
		"descent":
			others = [[3.0, 0.3, 0], [7.0, -0.4, 0], [12.0, 0.5, 0], [18.0, 0.0, 0]]
		"hairpin":
			for i in 14:
				others.append([4.0 + 4.6 * i, 0.5 if i % 2 == 0 else -0.5, 230])
		"far":
			others = [[148.0, -0.5, 200], [150.0, 0.5, 210], [152.5, 0.0, 200], [155.0, -0.5, 190]]
		_:
			others = []
	var out := [me]
	for i in others.size():
		out.append({"id": "b%d" % (i + 1), "along_m": s + others[i][0], "aside_m": others[i][1],
			"speed_mps": me.speed_mps, "power_w": float(others[i][2]), "colour": i + 1})
	return out
