extends TestCase
## The plain ride screen does what the screen over a world does: the same parts,
## told the same things, in its own look.

const RideScreen := preload("res://ui/screens/ride/ride_screen.gd")
const RideLayout := preload("res://ui/screens/ride/ride_layout.gd")
const WorldLayout := preload("res://ui/screens/ride/b2/layout.gd")


func _riding(window := Vector2i(1920, 1080), world := false) -> Stage:
	var stage := await open(window)
	stage.fixture.start_ride(world)
	stage.fixture.hold()
	await stage.frames(5)
	stage.fixture.sent.clear()
	return stage


func _plain(stage: Stage) -> RideLayout:
	return (stage.shell.screen as RideScreen).layout


func _move_the_mouse(stage: Stage) -> void:
	var motion := InputEventMouseMotion.new()
	motion.position = Vector2(900, 500)
	stage.push_input(motion, true)
	await stage.frames(3)


func test_the_buttons_come_with_the_mouse_and_stand_where_they_stand_over_a_world() -> void:
	var places := {}
	for world: bool in [true, false]:
		var stage := await _riding(Vector2i(1920, 1080), world)
		var layout: Control = (stage.shell.screen as RideScreen).layout
		var controls: Control = layout.get(&"controls")
		var buttons: Array = [&"pause", &"end", &"easier", &"harder", &"back", &"minute", &"skip"].map(
			func(named: StringName) -> Button: return controls.get(named))
		check(buttons.all(func(b: Button) -> bool: return not b.visible), "none at rest, world %s" % world)
		await _move_the_mouse(stage)
		check(buttons.all(func(b: Button) -> bool: return b.visible), "all with the mouse, world %s" % world)
		check(stage.gui_get_focus_owner() == null, "none takes the keyboard")
		places[world] = buttons.map(func(b: Button) -> Vector2: return b.size)
		if not world:
			equal(controls.get(&"pause").get_global_rect().position, Vector2(1636, 24), "pause at the top right")
		controls.call(&"rest")
		check(buttons.all(func(b: Button) -> bool: return not b.visible), "gone again, world %s" % world)
	equal(places[false], places[true], "as large on both")


func test_no_button_covers_another_or_leaves_the_window() -> void:
	for window: Vector2i in [Vector2i(1280, 720), Vector2i(1440, 900), Vector2i(1920, 1080), Vector2i(2560, 1440)]:
		for zoom in [80, 100, 175]:
			var stage := await _riding(window)
			stage.fixture.set_setting("interface.zoom", zoom)
			await stage.frames(5)
			await _move_the_mouse(stage)
			var layout := _plain(stage)
			var shown := layout.controls.find_children("*", "Button", false, false).filter(
				func(b: Button) -> bool: return b.visible)
			var said := "%s at %d %%" % [window, zoom]
			equal(shown.size(), 7, said)
			for i in shown.size():
				var rect: Rect2 = shown[i].get_rect()
				check(Rect2(Vector2.ZERO, layout.size).encloses(rect), "%s: inside %s" % [said, rect])
				for other: Button in shown.slice(i + 1):
					check(not rect.intersects(other.get_rect()),
						"%s: %s clear of %s" % [said, shown[i].text, other.text])
			check(layout.controls.easier.get_global_rect().end.y <= layout.power.get_global_rect().position.y,
				said + ": the intensity above the power")


func test_the_step_tells_how_far_through_it_is() -> void:
	var stage := await _riding()
	var live: Dictionary = stage.fixture.object_of("live_ride").ride
	var header := _plain(stage).header
	equal(header.current.done_text, str(live.step_done_text), "in words")
	equal(header.current.progress, float(live.step_progress), "and as a bar")


func test_the_next_three_steps_are_told() -> void:
	var told := {}
	for world: bool in [true, false]:
		var stage := await _riding(Vector2i(1920, 1080), world)
		var layout: Control = (stage.shell.screen as RideScreen).layout
		var piece: Variant = layout.get(&"rail" if world else &"header")
		told[world] = [piece.rows.map(func(r: Variant) -> Array: return [r.name, r.length, r.aim, r.zone]), piece.more]
		if not world:
			var steps: Array = stage.fixture.object_of("ride_setup").ride.workout.steps
			equal(piece.rows[0].name, steps[2].name, "the next first")
			equal(piece.rows.size(), steps.size() - 2, "all that come, three drawn")
	equal(told[false], told[true], "the same rows and rest on both")


func test_in_a_step_s_last_ten_seconds_the_next_opens() -> void:
	var stage := await _riding()
	var layout := _plain(stage)
	check(not layout.header.closing, "not yet")
	stage.fixture.show_snapshot(0, {"step_left": {"s": 7.0, "text": "0:07"}})
	await stage.frames(3)
	check(layout.header.closing and layout.graph.next == 2, "the card, and the block on the profile")
	equal(layout.header.closing_left, 0.7, "the seconds left of it")
	await _move_the_mouse(stage)
	check(not layout.controls.skip.visible and layout.controls.pause.visible, "no step button over the card")


func test_the_profile_has_the_ridden_power() -> void:
	var stage := await _riding()
	var graph := _plain(stage).graph
	stage.fixture.set_area("ride_curve", {"ride": {"heights": [0.5, null, 0.7], "until": 0.5, "zone_times": []}})
	await stage.frames()
	check(graph.heights.size() == 3 and is_nan(graph.heights[1]), "the line, with its gap")
	equal(graph.blocks.size(), stage.fixture.object_of("ride_setup").ride.workout.steps.size(), "a block a step")
	check(graph.get_global_rect().size.y > 100.0, "with room: %s" % graph.size)


func test_the_zone_bar_marks_the_target() -> void:
	var stage := await _riding()
	equal(_plain(stage).zone_bar.mark, float(stage.fixture.object_of("live_ride").ride.target_mark), "where told")


func test_a_road_s_gradient_and_a_climb_are_told() -> void:
	var stage := await _riding()
	var live: Dictionary = stage.fixture.object_of("live_ride").ride.duplicate(true)
	live.gradient_percent = 4.2
	stage.fixture.set_area("live_ride", {"ride": live})
	await stage.frames(3)
	var cells: Array = _plain(stage).stats.cells
	var gradient := cells.filter(func(c: Array) -> bool: return c[0] == "GRADIENT")
	equal(gradient, [["GRADIENT", "+4.2", "%"]], "the gradient")
	equal(cells[-1][0], "TEMPERATURE", "the temperature stays")


func test_end_and_a_last_skip_ask_as_over_a_world() -> void:
	var stage := await _riding()
	await _move_the_mouse(stage)
	_plain(stage).controls.end.pressed.emit()
	await stage.frames(3)
	check(stage.texts().contains("End the ride?"), "End asks")
	equal(stage.fixture.sent, [], "nothing sent")
	stage.press("Keep riding")
	await stage.frames(3)
	var setup: Dictionary = stage.fixture.object_of("ride_setup").duplicate(true)
	setup.ride.skip_ends_ride = true
	stage.fixture.set_area("ride_setup", setup)
	await stage.frames(5)
	await _move_the_mouse(stage)
	_plain(stage).controls.skip.pressed.emit()
	await stage.frames(3)
	check(stage.texts().contains("End the ride?"), "a skip to the end asks")
	equal(stage.fixture.sent, [], "nothing sent")


func test_lost_numbers_fade_and_the_buttons_do_not() -> void:
	var stage := await _riding()
	stage.fixture.set_status("lost")
	await stage.frames(5)
	var layout := _plain(stage)
	check(layout.power.modulate.a < 1.0 and layout.header.modulate.a < 1.0 and layout.zone_bar.modulate.a < 1.0,
		"the numbers")
	equal(layout.controls.modulate.a, 1.0, "not the buttons")


## A snapshot that changes nothing draws nothing on the plain screen; over a world
## it draws the five panels it drew before the parts were shared, and no more.
## Nothing is drawn with each frame.
func test_nothing_is_drawn_again_while_nothing_changes() -> void:
	for world: bool in [false, true]:
		var stage := await _riding(Vector2i(1920, 1080), world)
		await get_tree().create_timer(0.6).timeout
		stage.fixture.show_snapshot(0)
		await get_tree().create_timer(0.6).timeout
		var before := RideWidget.draws
		for i in 30:
			await stage.frames(1)
		equal(RideWidget.draws - before, 0, "with the frames, world %s" % world)
		stage.fixture.show_snapshot(0)
		for i in 30:
			await stage.frames(1)
		equal(RideWidget.draws - before, 5 if world else 0, "with a snapshot, world %s" % world)


func test_no_button_lies_under_the_dimming_of_a_pause() -> void:
	for world: bool in [false, true]:
		var stage := await _riding(Vector2i(1920, 1080), world)
		# The screen is made anew with a pause, so the buttons are looked up each time.
		var button := func(named: StringName) -> Button:
			return (stage.shell.screen as RideScreen).layout.get(&"controls").get(named)
		await _move_the_mouse(stage)
		stage.fixture.show_snapshot(0, {"progress": "paused", "is_paused": true})
		await stage.frames(3)
		await _move_the_mouse(stage)
		for named: StringName in [&"pause", &"end", &"harder", &"back", &"skip"]:
			check(not (button.call(named) as Button).visible, "%s, world %s" % [named, world])
		stage.fixture.show_snapshot(0)
		await stage.frames(3)
		await _move_the_mouse(stage)
		check((button.call(&"pause") as Button).visible, "back with the ride, world %s" % world)


## Where the buttons stood before the two screens shared them.
func test_over_a_world_the_buttons_stand_where_they_did() -> void:
	var stage := await _riding(Vector2i(1920, 1080), true)
	var controls: Control = (stage.shell.screen as RideScreen).layout.get(&"controls")
	await _move_the_mouse(stage)
	for pinned: Array in [[&"back", Rect2(40, 208, 105, 40)], [&"minute", Rect2(153, 208, 95, 40)],
			[&"skip", Rect2(32, 262, 292, 36)]]:
		var button: Button = controls.get(pinned[0])
		equal(button.get_global_rect(), pinned[1], str(pinned[0]))


## "+1 min" and the like change the ride's set-up: the screen stays, with the
## buttons the pointer has brought.
func test_the_buttons_stay_when_the_ride_s_set_up_changes() -> void:
	for world: bool in [false, true]:
		var stage := await _riding(Vector2i(1920, 1080), world)
		var layout: Control = (stage.shell.screen as RideScreen).layout
		await _move_the_mouse(stage)
		stage.fixture.set_area("ride_setup", stage.fixture.object_of("ride_setup").duplicate(true))
		await stage.frames(3)
		check((stage.shell.screen as RideScreen).layout == layout, "the same screen, world %s" % world)
		check((layout.get(&"controls").get(&"harder") as Button).is_visible_in_tree(), "world %s" % world)
