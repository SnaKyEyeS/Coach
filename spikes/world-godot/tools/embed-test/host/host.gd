extends Control
## A stand-in for the app's interface: instances the world from a folder it was
## copied into, drives it as ride snapshots would, draws its own tile over it,
## and checks the API. Prints "ok"/"FAIL" lines; exit code 1 on a failure.

const WORLD := preload("res://vendor/coach-world/world_view.tscn")

var view: Control
var failed: Array[String] = []
var laps := 0
var errors: Array[String] = []
var values: Array[float] = []


func check(name: String, good: bool, got: Variant) -> void:
	print("ok   " if good else "FAIL ", name, "  ", got)
	if not good:
		failed.append(name)


func _ready() -> void:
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
	print("RESULT ", "OK" if failed.is_empty() else "FAILED " + str(failed))
	get_tree().quit(0 if failed.is_empty() else 1)


func _wait(seconds: float) -> void:
	await get_tree().create_timer(seconds).timeout


## As the app would: a snapshot four times a second.
func _drive(seconds: float, speed: float, distance := NAN) -> void:
	for i in int(seconds * 4):
		view.set_motion(speed, 85.0, NAN, distance)
		await _wait(0.25)


func _run(button: Button) -> void:
	await view.prepare("no_such_world")
	check("a bad world is an error, not a crash", errors.size() == 1, errors)

	var mode := get_window().mode
	var title := get_window().title
	await view.prepare("holloway", "", "igpu")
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
	view.release()
	await _wait(0.5)
	check("release during prepare", view.get_child_count() == 0 and errors.size() == 1, errors)
	await view.prepare("larch_climb", "", "igpu", 500.0)
	check("prepares again after that", view.route_length > 100.0 and absf(view.ride_position - 500.0) < 1.0, view.ride_position)
	view.queue_free()
	await _wait(0.5)
	check("freed with the node", not is_instance_valid(view), "")
