extends TestCase
## What each control of a ride sends, whole, and by which action of the rider: the
## buttons that come with the mouse, the keys and the questions. A command more, less
## or with another argument is a change to what a trainer may be told.

## The screens that have the buttons: over a world or not.
const WITH_BUTTONS: Array[bool] = [true]
const BOTH: Array[bool] = [true, false]


func _act(what: Variant) -> Dictionary:
	return {"act": {"action": what}}


func _riding(world: bool, progress := "riding", gears := false) -> Stage:
	var stage := await open(Vector2i(1920, 1080))
	stage.fixture.start_ride(world)
	stage.fixture.hold()
	await stage.frames(5)
	var more := {"progress": progress}
	if gears:
		more.gears = {"text": "50 × 17", "front": 50, "rear": 17, "index": 10, "count": 15, "mode": "synchro",
			"mode_text": "Synchro", "offers": Stage.Fixture.gear_offers(), "limit_text": null}
	if progress != "riding" or gears:
		var setup: Dictionary = stage.fixture.object_of("ride_setup").duplicate(true)
		setup.ride.offers = stage.fixture._ride_offers(progress)
		stage.fixture.set_area("ride_setup", setup)
		stage.fixture.show_snapshot(0, more)
		await stage.frames(5)
	stage.fixture.sent.clear()
	return stage


func _move_the_mouse(stage: Stage) -> void:
	var motion := InputEventMouseMotion.new()
	motion.position = Vector2(900, 500)
	stage.push_input(motion, true)
	await stage.frames(3)


func test_each_button_sends_its_command() -> void:
	for world: bool in WITH_BUTTONS:
		for pair: Array in [["Pause", _act("pause")], ["− ↓", _act({"harder": -1})], ["+ ↑", _act({"harder": 1})],
				["Back", _act("back")], ["+1 min", _act({"extend_step": 60})],
				["Skip to Easy · 95 W", _act("skip_step")]]:
			var stage := await _riding(world)
			await _move_the_mouse(stage)
			check(stage.press(pair[0]), "%s is there, world %s" % [pair[0], world])
			await stage.frames(3)
			equal(stage.fixture.sent, [pair[1]], "%s, world %s" % [pair[0], world])
		var paused := await _riding(world, "paused")
		await _move_the_mouse(paused)
		var button := paused.find_text("Carry on", paused.shell.screen) as Button
		check(button != null, "a way on")
		button.pressed.emit()
		await paused.frames(3)
		equal(paused.fixture.sent, [_act("resume")], "carry on, world %s" % world)


func test_end_sends_nothing_until_answered() -> void:
	for world: bool in WITH_BUTTONS:
		for pair: Array in [["Save ride", _act("save")], ["Discard ride", _act("discard")]]:
			var stage := await _riding(world)
			await _move_the_mouse(stage)
			check(stage.press("End"), "End, world %s" % world)
			await stage.frames(3)
			equal(stage.fixture.sent, [], "asked first")
			stage.press(pair[0])
			await stage.frames(3)
			# Discarding asks once more.
			if pair[0] == "Discard ride":
				equal(stage.fixture.sent, [], "asked again")
				stage.press("Discard ride")
				await stage.frames(3)
			equal(stage.fixture.sent[0], pair[1], "%s, world %s" % [pair[0], world])


func test_each_key_sends_its_command() -> void:
	for world: bool in BOTH:
		for pair: Array in [[KEY_SPACE, _act("pause")], [KEY_ESCAPE, _act("pause")], [KEY_UP, _act({"harder": 1})],
				[KEY_RIGHT, _act({"harder": 1})], [KEY_DOWN, _act({"harder": -1})],
				[KEY_LEFT, _act({"harder": -1})], [KEY_N, _act("skip_step")], [KEY_B, _act("back")],
				[KEY_E, _act({"extend_step": 60})], [KEY_P, _act("switch_power_source")], [KEY_Z, null]]:
			var stage := await _riding(world)
			stage.key(pair[0])
			await stage.frames(3)
			equal(stage.fixture.sent, [] if pair[1] == null else [pair[1]],
				"%s, world %s" % [OS.get_keycode_string(pair[0]), world])


func test_in_a_ride_with_gears_the_arrows_are_the_gears() -> void:
	for world: bool in BOTH:
		var offers := {}
		for offer: Dictionary in Stage.Fixture.gear_offers():
			offers[offer.action] = offer.command
		for pair: Array in [[KEY_UP, "shift_up"], [KEY_DOWN, "shift_down"], [KEY_RIGHT, "larger_chainring"],
				[KEY_LEFT, "smaller_chainring"]]:
			var stage := await _riding(world, "riding", true)
			stage.key(pair[0])
			await stage.frames(3)
			var wanted: Variant = offers.get(pair[1])
			equal(stage.fixture.sent, [] if wanted == null else [wanted],
				"%s, world %s" % [pair[1], world])
