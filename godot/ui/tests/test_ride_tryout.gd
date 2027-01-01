extends TestCase
## Both ride screens tried with the mouse and the keyboard as a rider has them:
## real presses at the controls' own places.

const RideScreen := preload("res://ui/screens/ride/ride_screen.gd")
## Over a world, and on the plain screen.
const BOTH: Array[bool] = [true, false]
const BUTTONS: Array[StringName] = [&"pause", &"end", &"easier", &"harder", &"back", &"minute", &"skip"]


func _riding(world: bool, window := Vector2i(1920, 1080)) -> Stage:
	var stage := await open(window)
	stage.fixture.start_ride(world)
	stage.fixture.hold()
	await stage.frames(6)
	stage.fixture.sent.clear()
	return stage


func _layout(stage: Stage) -> Control:
	return (stage.shell.screen as RideScreen).layout


func _button(stage: Stage, named: StringName) -> Button:
	return _layout(stage).get(&"controls").get(named)


func _move(stage: Stage, to := Vector2(900, 500)) -> void:
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	pointer(stage, to)
	await stage.frames(2)


func _press_at(stage: Stage, at: Vector2, double := false) -> void:
	for pressed: bool in [true, false]:
		var event := InputEventMouseButton.new()
		event.button_index = MOUSE_BUTTON_LEFT
		event.position = at
		event.global_position = at
		event.pressed = pressed
		event.double_click = double and pressed
		stage.push_input(event, true)
	await stage.frames(3)


func _click(stage: Stage, what: Control) -> void:
	await _move(stage, middle_of(what))
	await _press_at(stage, middle_of(what))


func _held(stage: Stage, code: Key) -> void:
	for i in 6:
		var event := InputEventKey.new()
		event.keycode = code
		event.physical_keycode = code
		event.pressed = true
		event.echo = i > 0
		stage.push_input(event, true)
		await stage.frames(1)
	var up := InputEventKey.new()
	up.keycode = code
	up.physical_keycode = code
	stage.push_input(up, true)
	await stage.frames(2)


func _modal(stage: Stage) -> Control:
	for panel: Control in stage.shell.find_children("*", "PanelContainer", true, false):
		if panel.theme_type_variation in [&"Modal", &"Banner"] and panel.is_visible_in_tree():
			return panel
	return null


# Faults: these fail on `ride-screens` at 781ba775.


func test_the_buttons_go_again_after_one_was_clicked() -> void:
	for world in BOTH:
		var stage := await _riding(world)
		await _move(stage)
		await _click(stage, _button(stage, &"harder"))
		await _move(stage, Vector2(700, 300))
		_layout(stage).get(&"controls").call(&"rest")
		await get_tree().create_timer(0.4).timeout
		check(not _button(stage, &"harder").visible, "gone once the mouse rests elsewhere, world %s" % world)


func test_enter_does_not_press_again_the_button_that_was_clicked() -> void:
	for world in BOTH:
		for named: StringName in [&"harder", &"skip"]:
			var stage := await _riding(world)
			await _move(stage)
			await _click(stage, _button(stage, named))
			await _move(stage, Vector2(700, 300))
			stage.fixture.sent.clear()
			stage.key(KEY_ENTER)
			await stage.frames(3)
			equal(stage.fixture.sent, [], "Enter after a click on %s, world %s" % [named, world])


func test_nothing_of_the_ride_is_pressed_while_the_end_is_asked() -> void:
	for world in BOTH:
		var stage := await _riding(world)
		await _move(stage)
		await _click(stage, _button(stage, &"end"))
		check(stage.texts().contains("End the ride?"), "asked, world %s" % world)
		await _move(stage)
		for named: StringName in [&"skip", &"minute", &"back"]:
			stage.fixture.sent.clear()
			var button := _button(stage, named)
			if button.is_visible_in_tree():
				await _click(stage, button)
			equal(stage.fixture.sent, [], "a click on %s under the question, world %s" % [named, world])
		stage.fixture.sent.clear()
		stage.key(KEY_SPACE)
		await stage.frames(3)
		equal(stage.fixture.sent, [], "Space under the question, world %s" % world)


func test_no_button_lies_under_the_start_prompt() -> void:
	var stage := await _riding(false, Vector2i(1440, 900))
	stage.fixture.show_snapshot(0, {"progress": "ready",
		"standstill": {"title": "Start pedalling", "explanation": "The clock starts when you pedal."}})
	await stage.frames(5)
	await _move(stage)
	var prompt := _modal(stage)
	check(prompt != null, "the prompt")
	for named in BUTTONS:
		var button := _button(stage, named)
		if button.is_visible_in_tree():
			check(not button.get_global_rect().intersects(prompt.get_global_rect()),
				"%s %s under the prompt %s" % [named, button.get_global_rect(), prompt.get_global_rect()])


## A refused button keeps the room its key's box and its sign take.
func test_a_refused_button_keeps_its_word_clear_of_its_key() -> void:
	for world in BOTH:
		var stage := await _riding(world)
		var setup: Dictionary = stage.fixture.object_of("ride_setup").duplicate(true)
		setup.ride.offers = stage.fixture._ride_offers("ready")
		stage.fixture.set_area("ride_setup", setup)
		await stage.frames(3)
		await _move(stage)
		for named: StringName in [&"back", &"skip"]:
			var button := _button(stage, named)
			check(button.is_visible_in_tree() and button.disabled, "%s is refused, world %s" % [named, world])
			for side: Side in [SIDE_LEFT, SIDE_RIGHT]:
				equal(button.get_theme_stylebox("disabled").get_margin(side),
					button.get_theme_stylebox("normal").get_margin(side), "%s side %d, world %s" % [named, side, world])


func test_every_button_s_word_is_whole_in_the_smallest_window() -> void:
	# `window/size/min_width` and `min_height` of the project.
	for world in BOTH:
		var stage := await _riding(world, Vector2i(960, 600))
		await _move(stage)
		for named in BUTTONS:
			var button := _button(stage, named)
			if not button.visible:
				continue
			var style := button.get_theme_stylebox("normal")
			var room := button.size.x - style.get_margin(SIDE_LEFT) - style.get_margin(SIDE_RIGHT)
			var wide := button.get_theme_font("font").get_string_size(button.text, HORIZONTAL_ALIGNMENT_LEFT, -1,
				button.get_theme_font_size("font_size")).x
			check(wide <= room + 0.5, "'%s' needs %.0f px and has %.0f, world %s" % [button.text, wide, room, world])


func test_a_climb_s_words_end_inside_the_window() -> void:
	var stage := await _riding(false, Vector2i(1440, 900))
	var road := {"gradient_percent": 6.0, "gradient_text": "6.0 %", "steepness": "steep", "lap": null,
		"lap_text": null, "lap_distance_m": 10.0, "lap_distance_text": "10 m", "to_go_m": 1.0, "to_go_text": "1 m",
		"climb": {"index": 0, "stage": "climbing", "to_foot_m": 0.0, "to_top_m": 1200.0,
			"to_top_text": "1.2 km to the top", "height_left_m": 60.0, "done_m": 300.0,
			"text": "300 m into the climb", "facts_text": "1.2 km · 60 m to the top"}}
	stage.fixture.show_snapshot(0, {"road": road})
	await stage.frames(5)
	var stats: Control = _layout(stage).get(&"stats")
	var cells: Array = stats.get(&"cells")
	equal(cells[-1][0], "CLIMB", "the climb is told")
	var k: float = stats.get(&"k")
	var end: float = stats.size.x / maxf(cells.size(), 4.0) * (cells.size() - 1) + 30.0 * k \
		+ float(stats.call(&"advance", cells[-1][1], 30))
	check(end <= stats.size.x, "'%s' ends at %.0f of %.0f" % [cells[-1][1], end, stats.size.x])


func test_an_alert_leaves_how_far_through_the_step_to_be_read() -> void:
	var stage := await _riding(false, Vector2i(1440, 900))
	stage.fixture.show_snapshot(0, {"alerts": [{"kind": "slept",
		"text": "The computer slept. Waiting for the trainer and the power meter: turn the cranks."}]})
	await stage.frames(5)
	var banner := _modal(stage)
	check(banner != null, "the alert is shown")
	var header: Control = _layout(stage).get(&"header")
	var k: float = header.get(&"k")
	# The bar and the words under it, as `step_header.gd` places them.
	var progress := Rect2(header.global_position + Vector2(header.size.x / 2.0 - 140.0 * k, 98.0 * k),
		Vector2(280.0, 32.0) * k)
	check(not banner.get_global_rect().intersects(progress),
		"the alert %s lies on the progress %s" % [banner.get_global_rect(), progress])


func test_a_flat_road_is_not_told_as_minus_nought() -> void:
	for world in BOTH:
		var stage := await _riding(world)
		stage.fixture.show_snapshot(0, {"gradient_percent": -0.04})
		await stage.frames(3)
		var told: Array = _layout(stage).get(&"vitals" if world else &"stats").get(&"stats" if world else &"cells")
		check(not str(told).contains("-0.0"), "world %s: %s" % [world, told])


# What held, kept.


func test_a_held_key_is_one_command() -> void:
	for world in BOTH:
		for code: Key in [KEY_SPACE, KEY_ESCAPE, KEY_N, KEY_B, KEY_E, KEY_UP, KEY_DOWN]:
			var stage := await _riding(world)
			await _held(stage, code)
			equal(stage.fixture.sent.size(), 1, "%s, world %s" % [OS.get_keycode_string(code), world])


func test_a_double_click_on_pause_pauses_once_and_on_end_sends_nothing() -> void:
	for world in BOTH:
		for pair: Array in [[&"pause", 1], [&"end", 0]]:
			var stage := await _riding(world)
			await _move(stage)
			var at := middle_of(_button(stage, pair[0]))
			await _press_at(stage, at)
			await _press_at(stage, at, true)
			equal(stage.fixture.sent.size(), pair[1], "%s, world %s" % [pair[0], world])


func test_where_the_buttons_were_there_is_nothing_to_press() -> void:
	for world in BOTH:
		var stage := await _riding(world)
		await _move(stage)
		var places := BUTTONS.map(func(named: StringName) -> Vector2: return middle_of(_button(stage, named)))
		_layout(stage).get(&"controls").call(&"rest")
		await get_tree().create_timer(0.4).timeout
		for at: Vector2 in places:
			await _press_at(stage, at)
		equal(stage.fixture.sent, [], "world %s" % world)
		stage.key(KEY_ENTER)
		await stage.frames(3)
		equal(stage.fixture.sent, [], "nor Enter, world %s" % world)


func test_five_quick_minutes_are_five_commands_from_one_button() -> void:
	for world in BOTH:
		var stage := await _riding(world)
		await _move(stage)
		var button := _button(stage, &"minute")
		var at := middle_of(button)
		for i in 5:
			await _press_at(stage, at)
			stage.fixture.set_area("ride_setup", stage.fixture.object_of("ride_setup").duplicate(true))
			await stage.frames(2)
		equal(stage.fixture.sent.size(), 5, "world %s" % world)
		check(button == _button(stage, &"minute") and middle_of(button) == at, "never remade, world %s" % world)


func test_a_snapshot_makes_no_node_and_a_ride_leaves_none() -> void:
	var stage := await open(Vector2i(1440, 900))
	var home := 0.0
	for world in BOTH:
		for entry in 5:
			stage.fixture.start_ride(world)
			stage.fixture.hold()
			await stage.frames(5)
			var before := Performance.get_monitor(Performance.OBJECT_NODE_COUNT)
			for i in 40:
				stage.fixture.show_snapshot(i)
				await stage.frames(1)
			equal(Performance.get_monitor(Performance.OBJECT_NODE_COUNT), before, "with snapshots, world %s" % world)
			await stage.fixture.send("leave_ride")
			await stage.frames(6)
			var after := Performance.get_monitor(Performance.OBJECT_NODE_COUNT)
			if entry > 0:
				equal(after, home, "after leaving, world %s" % world)
			home = after
