## Headless UI test: `godot --headless --path godot -s res://tests/run.gd`.
extends SceneTree

var failures := 0


func check(ok: bool, what: String) -> void:
	print(("ok    " if ok else "FAIL  ") + what)
	failures += int(not ok)


func key(code: Key, ctrl := false) -> void:
	for pressed in [true, false]:
		var e := InputEventKey.new()
		e.keycode = code
		e.physical_keycode = code
		e.ctrl_pressed = ctrl
		e.pressed = pressed
		root.push_input(e)


func click(at: Vector2) -> void:
	# Without a real pointer the viewport must be told the mouse is over it.
	root.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	var motion := InputEventMouseMotion.new()
	motion.position = at
	motion.global_position = at
	root.push_input(motion, true)
	for pressed in [true, false]:
		var e := InputEventMouseButton.new()
		e.button_index = MOUSE_BUTTON_LEFT
		e.position = at
		e.global_position = at
		e.pressed = pressed
		root.push_input(e, true)


func frames(n := 3) -> void:
	for i in n:
		await process_frame


func _initialize() -> void:
	await process_frame
	# The headless window is 64 x 64 and stays so: lay out on a virtual size.
	root.content_scale_mode = Window.CONTENT_SCALE_MODE_CANVAS_ITEMS
	root.content_scale_size = Vector2i(1440, 900)
	root.size = Vector2i(1440, 900)
	var main: Node = load("res://main.gd").new()
	root.add_child(main)
	await create_timer(0.5).timeout
	print("      viewport %s, window %s" % [root.get_visible_rect().size, root.size])
	var home: Control = main.home
	check(home != null and home.entries.size() > 20, "the calendar is filled by the Rust core")
	home.open_popover(home.entries[0])
	await frames()
	key(KEY_ESCAPE)
	await frames()
	check(home.popover == null, "Escape closes the popover")
	home.open_popover(home.entries[0])
	await frames()
	click(Vector2(20, 450))
	await frames()
	check(home.popover == null, "a click outside closes the popover")
	key(KEY_EQUAL, true)
	check(is_equal_approx(main.zoom, 1.1), "Ctrl + zooms in")
	key(KEY_0, true)
	check(main.zoom == 1.0, "Ctrl 0 resets")
	home.open_chat()
	home.send("hello")
	await create_timer(6.0).timeout
	check(home._answer.text.contains("[b]") and home._answer.text.contains("[ul]"), "the answer streams in as rich text")
	check(not main.app.chat_busy(), "and finishes")
	main.show_screen("ride")
	await create_timer(0.6).timeout
	var bottom: Control = main.ride.bottom
	check(main.ride.power.data.has("power"), "snapshots reach the ride screen")
	click(bottom.global_position + Vector2(600, 30))
	await frames()
	check(bottom.by_time, "a click on the zone bar shows time in zone")
	print("%d failure(s)" % failures)
	main.free()
	quit(1 if failures else 0)
