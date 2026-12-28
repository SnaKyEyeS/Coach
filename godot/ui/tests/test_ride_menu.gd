extends TestCase
## A ride without a planned session is always within reach: "Ride" in the top
## bar, and R.


func _button(stage: Stage, focus_key: String) -> BaseButton:
	for node in stage.shell.find_children("*", "BaseButton", true, false):
		if str(node.get_meta("focus_key", "")) == focus_key and node.is_visible_in_tree():
			return node
	return null


func _with_the_coach() -> Stage:
	var stage := await open()
	stage.fixture.chat().delay = 0.0
	stage.press("Ask your coach…")
	await stage.frames(5)
	equal(stage.shell.screen.get(&"coach_open"), true, "the panel is open")
	return stage


func _open_menu(stage: Stage) -> void:
	var button := _button(stage, "ride menu")
	check(button != null, "Ride in the top bar")
	if button:
		button.pressed.emit()
	await stage.frames(5)


func test_it_is_there_with_the_coach_open() -> void:
	var stage := await _with_the_coach()
	await _open_menu(stage)
	check(stage.shell.popover != null, "the menu")
	for key in ["ride ride", "ride ride_free", "ride choose_workout"]:
		check(_button(stage, key) != null, key)
	equal([_button(stage, "ride ride").theme_type_variation, _button(stage, "ride ride_free").theme_type_variation],
		[&"Primary", &"Quiet"], "the core says which one leads")
	var menu := stage.shell.popover.panel_rect()
	var from := _button(stage, "ride menu").get_global_rect()
	check(menu.position.y >= from.end.y and absf(menu.end.x - from.end.x) <= 2.0,
		"under its button: %s from %s" % [menu, from])


func test_it_is_on_every_page_and_not_over_a_ride() -> void:
	var stage := await open()
	for screen in ["rider", "devices", "settings", "workouts"]:
		stage.shell.go(screen)
		await stage.frames(4)
		check(_button(stage, "ride menu") != null, screen)
	stage.fixture.start_ride(false)
	await stage.frames(8)
	equal(stage.shell.screen_name, "ride", "riding")
	check(_button(stage, "ride menu") == null, "not in a ride")
	stage.key(KEY_R)
	await stage.frames(3)
	check(stage.shell.popover == null, "nor by its key")


func test_the_next_session_is_sent_as_the_home_page_sends_it() -> void:
	var home := await open()
	var today := _button(home, "today " + str(home.core.object("home").today.sessions[0].id))
	today.pressed.emit()
	await home.frames(5)
	var sent: Array = home.fixture.sent.duplicate()
	close()
	for pair in [["ride ride", sent], ["ride ride_free", [{"choose": {"ride": "free"}}]]]:
		var stage := await open()
		stage.shell.go("rider")
		await stage.frames(4)
		await _open_menu(stage)
		var before: int = stage.fixture.sent.size()
		_button(stage, pair[0]).pressed.emit()
		await stage.frames(5)
		equal(stage.fixture.sent.slice(before), pair[1], pair[0])
		equal(stage.shell.screen_name, "start", pair[0] + ": before the ride")
		check(stage.shell.popover == null, "the menu is gone")

func test_choosing_a_workout_goes_to_the_workouts() -> void:
	var stage := await open()
	await _open_menu(stage)
	_button(stage, "ride choose_workout").pressed.emit()
	await stage.frames(5)
	equal(stage.shell.screen_name, "workouts", "there")
	check(stage.shell.popover == null, "the menu is gone")


func test_r_opens_and_closes_it() -> void:
	var stage := await open()
	stage.key(KEY_R)
	await stage.frames(5)
	check(stage.shell.popover != null, "R opens it")
	equal(stage.gui_get_focus_owner(), _button(stage, "ride ride"), "the first entry has the keyboard")
	stage.key(KEY_R)
	await stage.frames(3)
	check(stage.shell.popover == null, "R closes it")
	stage.key(KEY_R)
	await stage.frames(3)
	stage.key(KEY_ESCAPE)
	await stage.frames(3)
	check(stage.shell.popover == null, "so does Escape")


func test_an_r_that_is_typed_opens_nothing() -> void:
	var stage := await _with_the_coach()
	var inputs := stage.shell.screen.find_children("*", "TextEdit", true, false) \
		+ stage.shell.screen.find_children("*", "LineEdit", true, false)
	check(not inputs.is_empty(), "the coach's input")
	if inputs.is_empty():
		return
	(inputs[0] as Control).grab_focus()
	stage.key(KEY_R)
	await stage.frames(3)
	check(stage.shell.popover == null, "it is a letter")
