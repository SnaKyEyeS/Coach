extends TestCase
## The first run: nothing remembered, no figure of the rider, the coach not
## signed in. Every screen says what to do next, and nothing typed is dropped
## without a word.


func _empty() -> Stage:
	return await open(Vector2i(1440, 900), "golden:empty")


func _field(stage: Stage, key: String) -> LineEdit:
	for node in stage.shell.find_children("*", "LineEdit", true, false):
		if str(node.get_meta("focus_key", "")) == key:
			return node
	return null


func _type(stage: Stage, key: String, text: String) -> void:
	var field := _field(stage, key)
	field.grab_focus()
	field.text = text
	field.text_submitted.emit(text)
	await stage.frames(3)


func test_home_says_the_first_steps() -> void:
	var stage := await _empty()
	stage.fixture.show_home("first")
	await stage.frames(4)
	check(stage.texts().contains("Welcome to Coach"), "welcomed")
	stage.press("Rider")
	await stage.frames(3)
	equal(stage.shell.screen_name, "rider", "leads there")
	stage.shell.go("home")
	await stage.frames(3)
	stage.press("Devices")
	await stage.frames(3)
	equal(stage.shell.screen_name, "devices", "leads there")


func test_the_bike_s_weight_can_be_set_on_an_empty_profile() -> void:
	var stage := await _empty()
	var rider: Dictionary = stage.core.object("rider").duplicate(true)
	# As the core gives it: a usual bike, assumed.
	rider.bike = {"drag_area_m2": 0.32, "drivetrain_efficiency": 0.975, "is_default": false,
		"mass_kg": 8.0, "name": "Road bike", "rolling_resistance": 0.004, "wheel_circumference_mm": 2105}
	rider.bike_is_assumed = true
	stage.fixture.set_area("rider", rider)
	stage.shell.go("rider")
	await stage.frames(3)
	check(stage.texts().contains("assumed"), "said to be assumed")
	await _type(stage, "bike", "9,5")
	var sent := stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has("set_bike"))
	equal(sent.size(), 1, "sent")
	if sent.size() == 1:
		equal(sent[0].set_bike.bike.mass_kg, 9.5, "the weight typed")


func test_nothing_typed_on_the_rider_page_is_dropped_silently() -> void:
	var stage := await _empty()
	var rider: Dictionary = stage.core.object("rider").duplicate(true)
	rider.bike = null
	stage.fixture.set_area("rider", rider)
	stage.shell.go("rider")
	await stage.frames(3)
	await _type(stage, "bike", "8")
	check(stage.texts().contains("no bike to set the weight on"), "no bike: said")
	await _type(stage, "weight_kg", "seventy")
	check(stage.texts().contains("“seventy” is not a number."), "not a number: said")


func test_a_half_typed_value_survives_news_of_the_core() -> void:
	var stage := await _empty()
	stage.shell.go("rider")
	await stage.frames(3)
	var field := _field(stage, "height_cm")
	field.grab_focus()
	field.text = "18"
	stage.fixture.set_area("rider", stage.core.object("rider").duplicate(true))
	await stage.frames(3)
	field = _field(stage, "height_cm")
	equal(field.text, "18", "still there")
	check(field.has_focus(), "still being typed in")
	equal(stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has("set_figure")), [], "not sent half typed")
	field.text = "182"
	field.text_submitted.emit("182")
	await stage.frames(3)
	check(stage.fixture.sent.any(func(c: Dictionary) -> bool: return c.has("set_figure")), "and sent")


func test_the_core_s_way_to_the_tests_is_there_without_an_ftp() -> void:
	var stage := await _empty()
	var rider: Dictionary = stage.core.object("rider").duplicate(true)
	rider.test_offer = {"action": "ride_test", "label": "Find your FTP",
		"command": {"choose": {"ride": {"ftp_test": "ramp"}}}, "about_text": null, "confirm_text": null,
		"refused_text": null, "is_advised": false, "is_chosen": false}
	stage.fixture.set_area("rider", rider)
	stage.shell.go("rider")
	await stage.frames(3)
	check(stage.press("Find your FTP"), "under the core's label")
	await stage.frames(5)
	check(stage.fixture.sent.any(func(c: Dictionary) -> bool:
		return c.has("choose") and c.choose.ride == {"ftp_test": "ramp"}), "chosen")
	equal(stage.shell.screen_name, "start", "to the screen before the ride")


func test_an_account_half_given_is_said() -> void:
	var stage := await _empty()
	stage.shell.go("settings")
	await stage.frames(3)
	_field(stage, "athlete id").text = "i1"
	_field(stage, "athlete id").text_changed.emit("i1")
	stage.press("Connect")
	await stage.frames(3)
	check(stage.texts().contains("Give both"), "said")
