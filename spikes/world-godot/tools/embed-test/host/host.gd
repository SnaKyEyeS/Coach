extends Control
## A stand-in for the app's interface: instances the world from a folder it was
## copied into, drives it as ride snapshots would, draws its own tile over it,
## and checks the API. Prints "ok"/"FAIL" lines; exit code 1 on a failure, 3 if
## all else passed but a time could not be judged (machine.gd).

const WORLD := preload("res://vendor/coach-world/world_view.tscn")
## The longest a world being prepared may hold one of the interface's frames, ms.
const HELD_MS := 30.0
## The one frame in which a new scene is first drawn (its buffers, sky and
## pipelines) is longer and cannot be cut up; it is held to this instead.
const FIRST_DRAW_MS := 250.0
const NOT_JUDGED := 3

const Machine := preload("machine.gd")

var view: Control
var failed: Array[String] = []
var laps := 0
var errors: Array[String] = []
var values: Array[float] = []
var measuring := false
var last_frame := 0
var longest := 0.0
var longest_at := 0.0  ## the progress reported when it was
var first_draw := 0.0
var machine := Machine.new()
var unjudged: Array[String] = []  ## why, per time not judged


func _process(_delta: float) -> void:
	var now := Time.get_ticks_usec()
	if measuring and last_frame:
		var ms := (now - last_frame) / 1000.0
		var at: float = values[-1] if values else 0.0
		if at >= 0.939 and at <= 0.955:
			first_draw = maxf(first_draw, ms)
		elif ms > longest:
			longest = ms
			longest_at = at
	last_frame = now


func _measure() -> void:
	longest = 0.0
	first_draw = 0.0
	last_frame = 0
	measuring = true
	machine.begin()


## Ends a measure and holds it to HELD_MS.
func _held(name: String) -> void:
	measuring = false
	var why := machine.end()
	_judge(name, why, longest <= HELD_MS, "longest frame %.1f ms at progress %.2f" % [longest, longest_at])
	if first_draw > 0.0:
		_judge("  and its first draw", why, first_draw <= FIRST_DRAW_MS, "%.1f ms" % first_draw)


## A check of a time: on a machine that cannot be trusted with one, the figure
## is printed and neither passes nor fails.
func _judge(name: String, why: String, good: bool, got: String) -> void:
	if why == "":
		check(name, good, got)
		return
	print("--   ", name, "  not judged (", why, "): ", got)
	unjudged.append(why)


func _finish() -> void:
	print("RESULT ", "FAILED " + str(failed) if not failed.is_empty()
		else ("OK" if unjudged.is_empty() else "OK but for the times"))
	if not unjudged.is_empty():
		print("NOT JUDGED %d times: %s" % [unjudged.size(), unjudged[0]])
	get_tree().quit(1 if not failed.is_empty() else (NOT_JUDGED if unjudged else 0))


func check(name: String, good: bool, got: Variant) -> void:
	print("ok   " if good else "FAIL ", name, "  ", got)
	if not good:
		failed.append(name)


func _ready() -> void:
	add_child(machine)
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--quit-at="):
			await _quit_mid_build(argument.get_slice("=", 1).to_float())
			return
		if argument == "--free-test":
			await _free_at_random()
			return
	set_anchors_preset(Control.PRESET_FULL_RECT)
	view = WORLD.instantiate()
	view.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(view)
	# The interface's own things, above the world.
	var tile := ColorRect.new()
	tile.color = Color(0.13, 0.13, 0.13, 0.94)
	tile.set_anchors_preset(Control.PRESET_BOTTOM_WIDE)
	tile.offset_top = -100.0
	add_child(tile)
	var button := Button.new()
	button.text = "the interface keeps the input"
	button.position = Vector2(20, 20)
	add_child(button)
	view.progress.connect(func(v: float) -> void: values.append(v))
	view.lap.connect(func(_n: int) -> void: laps += 1)
	view.error.connect(func(m: String) -> void: errors.append(m))
	await _run(button)
	_finish()


func _wait(seconds: float) -> void:
	await get_tree().create_timer(seconds).timeout


## As the app would: a snapshot four times a second.
func _drive(seconds: float, speed: float, distance := NAN) -> void:
	for i in int(seconds * 4):
		view.set_motion(speed, 85.0, NAN, distance)
		await _wait(0.25)


## Frames held on purpose: the rider must be where the time, or the app's
## distance, says, not where the engine's capped frame steps would leave him.
func _stalls() -> void:
	view.set_motion(8.0)
	await get_tree().process_frame
	var from: float = view.ride_position
	var start := Time.get_ticks_usec()
	for i in 4:
		OS.delay_msec(600)
		view.set_motion(8.0)
		await get_tree().process_frame
		await get_tree().process_frame
	var want: float = (Time.get_ticks_usec() - start) / 1e6 * 8.0
	var went: float = view.ride_position - from
	check("speed alone keeps up through stalls", absf(went - want) < 2.0, "%.1f m of %.1f" % [went, want])
	var told := view.ride_position as float
	for i in 4:
		OS.delay_msec(600)
		told += 0.6 * 8.0
		view.set_motion(8.0, 85.0, NAN, told)
		await get_tree().process_frame
		await get_tree().process_frame
	# The app goes on as it does, four snapshots a second.
	var since := Time.get_ticks_usec()
	for i in 4:
		await _wait(0.25)
		var now := Time.get_ticks_usec()
		told += (now - since) / 1e6 * 8.0
		since = now
		view.set_motion(8.0, 85.0, NAN, told)
	check("with the app's distance, stalls are not counted twice", absf(view.ride_position - told) < 3.0,
		"%.1f m, told %.1f" % [view.ride_position, told])
	view.set_motion(8.0)


## The engine ends while a world is being built. run.sh holds this to a time
## limit and to a clean exit.
func _quit_mid_build(after: float) -> void:
	var v: Control = WORLD.instantiate()
	v.options = {"no-cache": "1"}
	add_child(v)
	v.prepare("holloway")
	await _wait(after)
	print("quitting %.1f s into a build" % after)
	get_tree().quit()


## A view freed at twenty moments of a build, as a ride ended or lost early
## would: the free returns at once and what was begun is collected afterwards.
func _free_at_random() -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = Time.get_ticks_usec()
	var slowest := 0
	var stuck := 0
	machine.begin()
	for i in 20:
		var v: Control = WORLD.instantiate()
		# Half of them from nothing, so that every stage comes round.
		v.options = {"no-cache": "1"} if i % 2 == 0 else {}
		add_child(v)
		v.prepare("larch_climb", "", "igpu")
		# Mostly early, where the stages are many; some well into the build.
		var after := pow(rng.randf(), 2.0) * 12.0
		await _wait(after)
		var start := Time.get_ticks_msec()
		v.free()
		slowest = maxi(slowest, Time.get_ticks_msec() - start)
		start = Time.get_ticks_msec()
		while WorldBuild.any_retired() and Time.get_ticks_msec() - start < 60000:
			await get_tree().process_frame
		if WorldBuild.any_retired():
			stuck += 1
		print("freed %d of 20, %.1f s into a build" % [i + 1, after])
	_judge("freeing a view mid-build returns at once", machine.end(), slowest < 100, "%d ms at most" % slowest)
	check("every build given up is collected", stuck == 0, "%d stuck" % stuck)
	await _wait(0.5)
	var orphans := int(Performance.get_monitor(Performance.OBJECT_ORPHAN_NODE_COUNT))
	check("no node left over", orphans == 0, orphans)
	_finish()


func _run(button: Button) -> void:
	await view.prepare("no_such_world")
	check("a bad world is an error, not a crash", errors.size() == 1, errors)

	var mode := get_window().mode
	var title := get_window().title
	_measure()
	await view.prepare("holloway", "", "igpu")
	_held("preparing holds no frame long")
	_measure()
	await _wait(1.0)
	_held("the first second of the new world holds none")
	check("prepare reports progress to 1", values.size() > 2 and values[-1] == 1.0, values.size())
	check("world ready", view.route_length > 100.0, view.route_length)
	view.set_free_rect(Rect2(0, 120, size.x, size.y - 442))
	view.set_gap(Rect2(size.x * 0.5 - 187, size.y - 322, 374, 187))
	await _drive(2.0, 8.0)
	var at: float = view.ride_position
	check("set_motion moves the rider", at > 10.0 and at < 22.0, at)
	check("the host's window is left alone", get_window().mode == mode and get_window().title == title, title)
	check("input stays with the interface", get_viewport().gui_get_focus_owner() == null
		and view.mouse_filter == Control.MOUSE_FILTER_IGNORE, button.text)
	await RenderingServer.frame_post_draw
	get_viewport().get_texture().get_image().save_png("user://embed.png")
	print("shot ", ProjectSettings.globalize_path("user://embed.png"))

	# The first seconds of a new world, ridden: nothing must be left to do.
	_measure()
	await _drive(10.0, 8.0)
	_held("the first ten seconds of riding hold no frame long")
	await _stalls()
	at = view.ride_position

	view.pause()
	await _drive(1.0, 8.0)
	check("pause holds", absf(view.ride_position - at) < 0.5, view.ride_position)
	view.resume()
	await _drive(1.0, 0.0, view.route_length - 60.0)
	await _drive(8.0, 10.0)
	check("lap at the end", laps == 1 and view.ride_position < 100.0, [laps, view.ride_position])

	get_window().size = Vector2i(960, 720)
	await _drive(1.0, 5.0)
	var picture: Vector2i = view.scene.size
	check("the drawing follows the view's shape", absf(float(picture.x) / picture.y - view.size.x / view.size.y) < 0.02,
		[picture, view.size])

	var before := Performance.get_monitor(Performance.OBJECT_NODE_COUNT)
	view.release()
	await _wait(0.5)
	check("release frees the scene", view.get_child_count() == 0 and view.route_length == 0.0,
		[before, Performance.get_monitor(Performance.OBJECT_NODE_COUNT)])

	# Given up in the middle, then asked for again.
	view.prepare("larch_climb")
	await _wait(0.3)
	_measure()
	view.release()
	await _wait(0.5)
	_held("release during prepare holds no frame long")
	check("release during prepare", view.get_child_count() == 0 and errors.size() == 1, errors)
	values.clear()
	_measure()
	await view.prepare("larch_climb", "", "igpu", 500.0)
	_held("a second world holds no frame long")
	check("prepares again after that", view.route_length > 100.0 and absf(view.ride_position - 500.0) < 1.0, view.ride_position)
	view.queue_free()
	await _wait(0.5)
	check("freed with the node", not is_instance_valid(view), "")
	var orphans := int(Performance.get_monitor(Performance.OBJECT_ORPHAN_NODE_COUNT))
	check("no node left over", orphans == 0, orphans)
