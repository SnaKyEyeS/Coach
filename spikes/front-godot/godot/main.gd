extends Node
## Window, screens, zoom; plus the spike's screenshots and benchmarks.
## Options after `--` all start with `ui-`.

const HomeScreen := preload("res://ui/home.gd")
const RideScreen := preload("res://ui/ride_screen.gd")
const Scenery := preload("res://ui/world3d.gd")

var opts := {}
var app: Object
var home: Control
var ride: Control
var world: Node
var root := Control.new()
var zoom := 1.0
var screen := ""
var _drawn_at := PackedInt64Array()
var _looped_at := PackedInt64Array()
var _recording := false
var _ask_after := 0.0


func _ready() -> void:
	var args := OS.get_cmdline_user_args()
	for i in args.size():
		if args[i].begins_with("--ui-"):
			var next := args[i + 1] if i + 1 < args.size() and not args[i + 1].begins_with("--") else "1"
			opts[args[i].substr(5)] = next
	UI.setup(opts.get("aa", "gray"), opts.get("hinting", "light"), opts.has("msdf"))
	app = ClassDB.instantiate("CoachApp")
	if app == null:
		push_error("the Rust extension did not load")
		get_tree().quit(1)
		return
	root.theme = UI.theme
	root.set_anchors_preset(Control.PRESET_FULL_RECT)
	root.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(root)
	set_zoom(float(opts.get("zoom", "1")))
	OS.low_processor_usage_mode_sleep_usec = int(opts.get("sleep", "6900"))
	show_screen(opts.get("screen", "home"))
	RenderingServer.frame_post_draw.connect(_drawn)
	await RenderingServer.frame_post_draw
	print("FIRST_FRAME engine_ms=%d driver=%s gpu=%s" % [Time.get_ticks_msec(), DisplayServer.get_name(), RenderingServer.get_video_adapter_name()])
	print("SCALE screen_get_scale=%.2f window=%s" % [DisplayServer.screen_get_scale(), get_window().size])
	_scripted()


func show_screen(name: String) -> void:
	screen = name
	for n in [home, ride, world]:
		if n:
			n.queue_free()
	home = null
	ride = null
	world = null
	var riding := name == "ride"
	app.set_riding(riding)
	# A calendar costs nothing while nothing changes on it.
	OS.low_processor_usage_mode = not riding and not opts.has("no-lowproc")
	if riding:
		if opts.get("scenery", "own") == "vendor":
			world = load("res://core/main.gd").new()
		else:
			world = Scenery.new()
		add_child(world)
		move_child(world, 0)
		ride = RideScreen.new(app.workout())
		root.add_child(ride)
		_latest = {}
	else:
		home = HomeScreen.new(app)
		root.add_child(home)
		home.ride_requested.connect(show_screen.bind("ride"))
		await get_tree().process_frame
		await get_tree().process_frame
		if home:
			home.show_today()


var _latest := {}


func _process(delta: float) -> void:
	if _recording:
		_looped_at.append(Time.get_ticks_usec())
	if ride:
		var s: Dictionary = app.poll()
		if not s.is_empty():
			_latest = s
			ride.apply(s)
			if world:
				if "speed" in world:
					world.speed = s.speed_ms
				else:
					world._speed = s.speed_ms
	if home and opts.has("chat-loop") and not app.chat_busy():
		_ask_after -= delta
		if _ask_after <= 0.0:
			_ask_after = 1.0
			home.open_chat()
			home.send("Can you rearrange the week?")


func _drawn() -> void:
	if _recording:
		_drawn_at.append(Time.get_ticks_usec())


func set_zoom(value: float) -> void:
	zoom = clampf(snappedf(value, 0.001), 0.7, 2.5)
	get_window().content_scale_factor = zoom


func _input(event: InputEvent) -> void:
	var key := event as InputEventKey
	if not key or not key.pressed:
		return
	if key.ctrl_pressed and key.keycode in [KEY_PLUS, KEY_EQUAL, KEY_KP_ADD]:
		set_zoom(zoom * 1.1)
	elif key.ctrl_pressed and key.keycode in [KEY_MINUS, KEY_KP_SUBTRACT]:
		set_zoom(zoom / 1.1)
	elif key.ctrl_pressed and key.keycode in [KEY_0, KEY_KP_0]:
		set_zoom(1.0)
	elif key.keycode == KEY_ESCAPE and screen == "ride":
		show_screen("home")
	else:
		return
	get_viewport().set_input_as_handled()


func _wait(seconds: float) -> void:
	await get_tree().create_timer(seconds).timeout


func _scripted() -> void:
	if opts.has("panic"):
		await _wait(0.5)
		app.panic_in_core()
		await _wait(0.5)
		print("probe: after a panic on the core thread, core_alive=", app.core_alive())
		print("probe: calling panic_in_call")
		_probe_call()
		await _wait(0.5)
		print("probe: engine still running after a panic in a #[func]")
		get_tree().quit()
		return
	if opts.has("chat"):
		await _wait(0.3)
		home.open_chat()
		home.send("I can't ride on Friday. Can you rearrange the week?")
	if opts.has("timebar") and ride:
		await _wait(0.3)
		ride.bottom.by_time = true
		ride.bottom.show_data(_latest)
	if opts.has("popover"):
		await _wait(0.5)
		for e in home.entries:
			if e.date == "2026-12-21":
				home.open_popover(e)
	if opts.has("shot"):
		await _wait(float(opts.get("shot-after", "1.5")))
		OS.low_processor_usage_mode = false
		await get_tree().process_frame
		await RenderingServer.frame_post_draw
		var img := get_viewport().get_texture().get_image()
		img.save_png(opts.shot)
		print("saved ", opts.shot, " ", img.get_size())
		get_tree().quit()
	elif opts.has("bench"):
		await _bench()


func _probe_call() -> void:
	app.panic_in_call()
	print("probe: the caller went on")


static func _stats(at: PackedInt64Array, seconds: float) -> Dictionary:
	var times := PackedFloat32Array()
	for i in range(1, at.size()):
		times.append((at[i] - at[i - 1]) / 1000.0)
	if times.is_empty():
		return {"per_second": 0.0}
	var sum := 0.0
	var late := 0
	for t in times:
		sum += t
		late += int(t > 25.0)
	times.sort()
	var n := times.size()
	return {"count": n, "per_second": n / seconds, "mean_ms": sum / n, "p99_ms": times[n * 99 / 100],
		"max_ms": times[n - 1], "over_25ms": late}


func _bench() -> void:
	await _wait(8.0)
	print("BENCH_START")
	_recording = true
	var seconds := float(opts.bench)
	var start := Time.get_ticks_usec()
	await _wait(seconds)
	_recording = false
	var span := (Time.get_ticks_usec() - start) / 1e6
	print("BENCH ", JSON.stringify({"drawn": _stats(_drawn_at, span), "loop": _stats(_looped_at, span),
		"window": [get_window().size.x, get_window().size.y], "gpu": RenderingServer.get_video_adapter_name(),
		"driver": DisplayServer.get_name()}))
	get_tree().quit()
