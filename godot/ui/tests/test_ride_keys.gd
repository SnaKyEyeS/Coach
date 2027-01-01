extends TestCase
## The keys of a ride: a held key is one step, nothing acts under a question, and
## what the core offers is bound.


func _riding() -> Stage:
	var stage := await open()
	stage.fixture.start_ride(false)
	stage.fixture.hold()
	await stage.frames(5)
	return stage


func _acts(stage: Stage) -> Array:
	return stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has("act")).map(
		func(c: Dictionary) -> Variant: return c.act.action)


func test_a_held_key_is_one_step() -> void:
	for code in [KEY_UP, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_SPACE, KEY_N, KEY_B, KEY_E, KEY_P]:
		var stage := await _riding()
		stage.key(code)
		for i in 20:
			stage.key(code, false, true)
		await stage.frames(3)
		equal(_acts(stage).size(), 1, "%s held" % OS.get_keycode_string(code))


func test_what_the_core_offers_is_bound() -> void:
	var stage := await _riding()
	for code in [KEY_B, KEY_E, KEY_P]:
		stage.key(code)
	await stage.frames(3)
	equal(_acts(stage), ["back", {"extend_step": 60}, "switch_power_source"], "the three")


func test_no_key_acts_under_a_question() -> void:
	for question in ["End the ride?", "Discard this ride?"]:
		var stage := await _riding()
		stage.key(KEY_SPACE)
		await stage.frames(3)
		stage.press("End ride")
		await stage.frames(3)
		if question == "Discard this ride?":
			stage.press("Discard ride")
			await stage.frames(3)
		check(stage.texts().contains(question), question)
		var before := _acts(stage).size()
		for code in [KEY_SPACE, KEY_UP, KEY_DOWN, KEY_N, KEY_B, KEY_E, KEY_P]:
			stage.key(code)
		await stage.frames(3)
		equal(_acts(stage).size(), before, question + " nothing done")
		check(stage.texts().contains(question), question + " still asked")


func test_the_keys_are_told_where_the_ride_stands_still_and_not_while_riding() -> void:
	var stage := await _riding()
	check(not stage.texts().contains("Space"), "a clean screen")
	stage.key(KEY_SPACE)
	await stage.frames(3)
	for words in ["Space  carry on", "N  skip to Easy · 95 W", "B  back", "E  one minute more", "P  power meter"]:
		check(stage.texts().contains(words), words)


## On the last step N ends the workout, and with it the ride: it is told so, in the
## core's words, also once he goes there during the pause.
func test_the_key_that_skips_says_where_to() -> void:
	var stage := await _riding()
	stage.key(KEY_SPACE)
	await stage.frames(3)
	check(stage.texts().contains("N  skip to Easy · 95 W"), "to the next step")
	var setup: Dictionary = stage.core.object("ride_setup").duplicate(true)
	for offer: Dictionary in setup.ride.offers:
		if offer.action == "skip":
			offer.label = "Skip to the end"
	stage.fixture.set_area("ride_setup", setup)
	await stage.frames(3)
	check(stage.texts().contains("N  skip to the end"), "to the end: " + stage.texts())
