extends TestCase
## The second look at the two ride screens: the cures and the new things, by real
## input.

const RideScreen := preload("res://ui/screens/ride/ride_screen.gd")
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


func _click(stage: Stage, what: Control) -> void:
	var at := middle_of(what)
	await _move(stage, at)
	pointer(stage, at, true)
	pointer(stage, at, false)
	await stage.frames(3)


func _shown(stage: Stage) -> Array:
	return BUTTONS.filter(func(named: StringName) -> bool: return _button(stage, named).is_visible_in_tree())


# What held, kept.


func test_a_clicked_button_leaves_neither_enter_nor_space_to_send_it_again() -> void:
	for world in BOTH:
		for named in BUTTONS:
			if named in [&"pause", &"end"]:
				continue
			var stage := await _riding(world)
			await _move(stage)
			await _click(stage, _button(stage, named))
			check(stage.gui_get_focus_owner() == null, "%s keeps the keyboard, world %s" % [named, world])
			stage.fixture.sent.clear()
			stage.key(KEY_ENTER)
			await stage.frames(3)
			equal(stage.fixture.sent, [], "Enter after %s, world %s" % [named, world])
			stage.key(KEY_SPACE)
			await stage.frames(3)
			equal(stage.fixture.sent, [{"act": {"action": "pause"}}], "Space after %s, world %s" % [named, world])


func test_no_ride_button_is_there_under_any_question_or_prompt() -> void:
	for world in BOTH:
		for state: String in ["close", "skip", "paused", "ready", "finished"]:
			var stage := await _riding(world)
			await _move(stage)
			match state:
				"close":
					stage.shell.request_close()
				"skip":
					var setup: Dictionary = stage.fixture.object_of("ride_setup").duplicate(true)
					setup.ride.skip_ends_ride = true
					stage.fixture.set_area("ride_setup", setup)
					await stage.frames(4)
					stage.key(KEY_N)
				"paused":
					stage.key(KEY_SPACE)
				_:
					stage.fixture.show_snapshot(0, {"progress": state})
			await stage.frames(6)
			await _move(stage)
			equal(_shown(stage), [], "%s, world %s" % [state, world])


func test_the_keyboard_reaches_the_row_by_tab_and_keeps_it() -> void:
	for world in BOTH:
		var stage := await _riding(world)
		await _move(stage)
		stage.key(KEY_TAB)
		await stage.frames(2)
		equal(stage.gui_get_focus_owner(), _button(stage, &"pause"), "first, world %s" % world)
		_layout(stage).get(&"controls").call(&"rest")
		await get_tree().create_timer(0.3).timeout
		check(_button(stage, &"pause").visible, "stays with the keyboard in it, world %s" % world)


## But the heart-rate card over a world: the owner decided that it is taller with
## a thermometer and no taller without (`test_ride_parity.gd` pins both).
func test_the_temperature_comes_and_goes_and_moves_nothing_else() -> void:
	for world in BOTH:
		var stage := await _riding(world, Vector2i(1280, 720))
		var rects := func() -> Array:
			var card: Variant = _layout(stage).get(&"vitals")
			return _layout(stage).find_children("*", "Control", true, false).filter(
				func(c: Control) -> bool: return c != card).map(
				func(c: Control) -> Rect2: return c.get_global_rect())
		await _move(stage)
		var before: Array = rects.call()
		for temperature: Variant in [null, -12.34, 104.0, 21.4]:
			stage.fixture.show_snapshot(0, {"temperature_c": temperature})
			await stage.frames(4)
			equal(rects.call(), before, "at %s, world %s" % [temperature, world])


func test_a_skip_that_would_end_the_ride_is_asked_under_a_pause_too() -> void:
	for world in BOTH:
		var stage := await _riding(world)
		var setup: Dictionary = stage.fixture.object_of("ride_setup").duplicate(true)
		setup.ride.skip_ends_ride = true
		stage.fixture.set_area("ride_setup", setup)
		await stage.frames(3)
		stage.key(KEY_SPACE)
		await stage.frames(4)
		stage.fixture.sent.clear()
		stage.key(KEY_N)
		await stage.frames(4)
		equal(stage.fixture.sent, [], "N under a pause, world %s" % world)
		await _move(stage)
		equal(_shown(stage), [], "no button under the question, world %s" % world)
		stage.key(KEY_ESCAPE)
		await stage.frames(4)
		equal(stage.fixture.sent, [], "Escape closes the question only, world %s" % world)
