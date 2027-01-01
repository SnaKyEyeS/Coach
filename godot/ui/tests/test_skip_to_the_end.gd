extends TestCase
## A skip past the last step ends the ride, so it is asked about first, with the question
## of "End ride", on both ride screens, by the key and by the button. Any other skip is
## sent at once.

const RideScreen := preload("res://ui/screens/ride/ride_screen.gd")
const WorldLayout := preload("res://ui/screens/ride/b2/layout.gd")


## On the last step, as the core says it.
func _on_the_last_step(world: bool, is_last := true) -> Stage:
	var stage := await open(Vector2i(1440, 900))
	stage.fixture.start_ride(world)
	stage.fixture.hold()
	var setup: Dictionary = stage.fixture.object_of("ride_setup").duplicate(true)
	setup.ride.skip_ends_ride = is_last
	for offer: Dictionary in setup.ride.offers:
		if offer.action == "skip" and is_last:
			offer.label = "Skip to the end"
	stage.fixture.set_area("ride_setup", setup)
	await stage.frames(5)
	stage.fixture.sent.clear()
	return stage


func _button(stage: Stage) -> Button:
	return ((stage.shell.screen as RideScreen).layout as WorldLayout).controls.skip


func _acts(stage: Stage) -> Array:
	return stage.fixture.sent.map(func(c: Dictionary) -> Variant: return c.get("act", {}).get("action"))


func _asks(stage: Stage) -> bool:
	return stage.texts().contains("End the ride?")


func test_on_the_last_step_it_asks_and_sends_nothing() -> void:
	for world: bool in [false, true]:
		var stage := await _on_the_last_step(world)
		stage.key(KEY_N)
		await stage.frames(3)
		check(_asks(stage), "asked, world %s: %s" % [world, stage.texts()])
		for answer in ["Save ride", "Discard ride", "Keep riding"]:
			check(stage.find_text(answer) != null, answer)
		equal(stage.fixture.sent, [], "nothing sent")


func test_yes_sends_the_skip() -> void:
	for world: bool in [false, true]:
		var stage := await _on_the_last_step(world)
		stage.key(KEY_N)
		await stage.frames(3)
		stage.press("Save ride")
		await stage.frames(3)
		equal(_acts(stage), ["skip_step"], "the skip of ever, world %s" % world)


func test_no_leaves_the_ride_as_it_was() -> void:
	for world: bool in [false, true]:
		for by_key: bool in [false, true]:
			var stage := await _on_the_last_step(world)
			stage.key(KEY_N)
			await stage.frames(3)
			if by_key:
				stage.key(KEY_ESCAPE)
			else:
				stage.press("Keep riding")
			await stage.frames(3)
			check(not _asks(stage), "gone")
			equal(stage.fixture.sent, [], "nothing sent, world %s" % world)
			stage.key(KEY_N)
			await stage.frames(3)
			check(_asks(stage), "and asked again")


func test_the_button_over_a_world_asks_too() -> void:
	var stage := await _on_the_last_step(true)
	_button(stage).pressed.emit()
	await stage.frames(3)
	check(_asks(stage), "asked")
	equal(stage.fixture.sent, [], "nothing sent")


func test_another_step_is_skipped_at_once() -> void:
	for world: bool in [false, true]:
		var stage := await _on_the_last_step(world, false)
		stage.key(KEY_N)
		await stage.frames(3)
		check(not _asks(stage), "not asked")
		equal(_acts(stage), ["skip_step"], "sent, world %s" % world)


## "End ride" itself still saves.
func test_the_question_of_end_ride_saves() -> void:
	var stage := await _on_the_last_step(false)
	stage.key(KEY_SPACE)
	await stage.frames(3)
	stage.press("End ride")
	await stage.frames(3)
	stage.fixture.sent.clear()
	stage.press("Save ride")
	await stage.frames(3)
	equal(_acts(stage)[0], "save", "saved")


func _hold(stage: Stage, code: Key, pressed: bool, echo := false) -> void:
	var event := InputEventKey.new()
	event.keycode = code
	event.physical_keycode = code
	event.pressed = pressed
	event.echo = echo
	stage.push_input(event, true)


## A key that was down before the question answers nothing, held or let go. (Space went
## down as a pause, so the ride stands still then.)
func test_a_key_that_is_still_down_answers_nothing() -> void:
	for code: Key in [KEY_ENTER, KEY_SPACE, KEY_N]:
		var stage := await _on_the_last_step(true)
		_hold(stage, code, true)
		if code != KEY_N:
			stage.key(KEY_N)
		await stage.frames(3)
		check(_asks(stage), "asked, %s" % OS.get_keycode_string(code))
		stage.fixture.sent.clear()
		for i in 20:
			_hold(stage, code, true, true)
		_hold(stage, code, false)
		await stage.frames(3)
		check(_asks(stage), "still asked, %s" % OS.get_keycode_string(code))
		equal(stage.fixture.sent, [], "nothing sent, %s" % OS.get_keycode_string(code))


## Also where the keyboard is on the button that asked, and Enter goes down again.
func test_the_key_that_pressed_the_button_answers_nothing() -> void:
	var stage := await _on_the_last_step(true)
	((stage.shell.screen as RideScreen).layout as WorldLayout).controls.wake()
	await stage.frames(3)
	_button(stage).grab_focus()
	stage.key(KEY_ENTER)
	await stage.frames(3)
	check(_asks(stage), "asked")
	_hold(stage, KEY_ENTER, true)
	for i in 20:
		_hold(stage, KEY_ENTER, true, true)
	_hold(stage, KEY_ENTER, false)
	await stage.frames(3)
	check(_asks(stage), "still asked")
	equal(stage.fixture.sent, [], "nothing sent")


## Who stops pedalling to answer pauses the ride: the question stays, and no leaves him
## in the pause.
func test_a_pause_leaves_it_open() -> void:
	for world: bool in [false, true]:
		var stage := await _on_the_last_step(world)
		stage.key(KEY_N)
		await stage.frames(3)
		stage.fixture.show_snapshot(0, {"progress": "paused_not_pedalling"})
		await stage.frames(3)
		check(_asks(stage), "still asked, world %s: %s" % [world, stage.texts()])
		stage.press("Keep riding")
		await stage.frames(3)
		check(stage.texts().contains("Paused"), "then the pause")
		equal(stage.fixture.sent, [], "nothing sent")


func test_the_step_running_out_closes_it() -> void:
	for world: bool in [false, true]:
		for how: String in ["finished", "over"]:
			var stage := await _on_the_last_step(world)
			stage.key(KEY_N)
			await stage.frames(3)
			check(_asks(stage), "asked")
			if how == "finished":
				stage.fixture.show_snapshot(0, {"progress": "finished"})
			else:
				stage.fixture.set_area("ride", {"over": {"title": "Ride saved", "ride": null, "problems": [], "offers": []}})
			await stage.frames(5)
			check(not _asks(stage), "gone, %s, world %s: %s" % [how, world, stage.texts()])
			equal(_acts(stage).filter(func(act: Variant) -> bool: return act != null), [], "nothing sent")


## Told from elsewhere that the skip would not end the ride any more: the question goes.
func test_it_goes_where_the_skip_ends_nothing_any_more() -> void:
	var stage := await _on_the_last_step(true)
	stage.key(KEY_N)
	await stage.frames(3)
	var setup: Dictionary = stage.fixture.object_of("ride_setup").duplicate(true)
	setup.ride.skip_ends_ride = false
	stage.fixture.set_area("ride_setup", setup)
	await stage.frames(3)
	check(not _asks(stage), "gone")
	equal(stage.fixture.sent, [], "nothing sent")
