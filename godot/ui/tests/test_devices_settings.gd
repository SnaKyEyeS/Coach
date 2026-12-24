extends TestCase
## The devices and the settings, worked by pointer and keys.


func _on(screen: String) -> Stage:
	var stage := await open()
	stage.shell.go(screen)
	await stage.frames(5)
	return stage


func _click(stage: Stage, control: Control) -> void:
	# What is below the fold is scrolled to first, as the wheel would.
	var holder := control.get_parent()
	while holder:
		if holder is ScrollContainer:
			(holder as ScrollContainer).ensure_control_visible(control)
			await stage.frames(2)
			break
		holder = holder.get_parent()
	stage.click(control.get_global_rect().get_center())
	await stage.frames(5)


func _button(stage: Stage, focus_key: String) -> BaseButton:
	for node in stage.shell.screen.find_children("*", "BaseButton", true, false):
		if str(node.get_meta("focus_key", "")) == focus_key:
			return node
	check(false, "there is a button " + focus_key)
	return null


func _commands(stage: Stage, name_of: String) -> Array:
	return stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has(name_of)) \
		.map(func(c: Dictionary) -> Variant: return c[name_of])


func test_devices_are_searched_for_while_shown() -> void:
	var stage := await _on("devices")
	equal(stage.fixture.object_of("devices").search, "searching", "a search begins by itself")
	await _click(stage, _button(stage, "search"))
	equal(stage.fixture.object_of("devices").search, "idle", "and can be stopped")
	await _click(stage, _button(stage, "search"))
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	equal(stage.shell.screen_name, "home", "Escape leaves")
	equal(stage.fixture.object_of("devices").search, "idle", "and the search ends")


func test_a_device_is_remembered_used_and_forgotten() -> void:
	var stage := await _on("devices")
	stage.fixture.show_devices("found")
	await stage.frames(5)
	await _click(stage, _button(stage, "use D1"))
	check(stage.texts().contains("not in reach yet"), "the remembered one says how it is")
	var forget := _button(stage, "forget D1")
	await _click(stage, forget)
	equal(_commands(stage, "forget_device"), [{"address": "D1"}], "forgotten at once")


func test_the_use_of_a_device_is_chosen_from_its_list() -> void:
	var stage := await _on("devices")
	stage.fixture.show_devices("connected")
	await stage.frames(5)
	var menu := _button(stage, "use of D2") as OptionButton
	await _click(stage, menu)
	check(menu.get_popup().visible, "the list opens")
	# The page is not made anew under an open list.
	stage.fixture.show_devices("lost")
	await stage.frames(5)
	check(is_instance_valid(menu) and menu.get_popup().visible, "and stays open")
	stage.key(KEY_DOWN)
	stage.key(KEY_DOWN)
	stage.key(KEY_ENTER)
	await stage.frames(5)
	equal(_commands(stage, "use_device"), [{"address": "D2", "used_as": "cadence"}], "the second is chosen")


func test_readings_change_without_a_new_page() -> void:
	var stage := await _on("devices")
	stage.fixture.show_devices("connected")
	await stage.frames(5)
	var forget := _button(stage, "forget D2")
	stage.fixture.set_area("readings", {"devices": [{"address": "D2", "value": {"power_w": 201}, "text": "201 W"}]})
	await stage.frames(5)
	check(stage.texts().contains("201 W"), "the new reading is shown")
	check(is_instance_valid(forget) and forget.is_inside_tree(), "on the same page")


func test_no_bluetooth_is_said_with_what_to_do() -> void:
	var stage := await _on("devices")
	stage.fixture.show_devices("off")
	await stage.frames(5)
	check(stage.texts().contains("no adapter found") and stage.texts().contains("switched on"), "in words")


func test_settings_are_changed_by_hand() -> void:
	var stage := await _on("settings")
	await _click(stage, _button(stage, "interface.theme=light"))
	await _click(stage, _button(stage, "coach.freedom=sessions"))
	await _click(stage, _button(stage, "coach.sees_live_ride=true"))
	await _click(stage, _button(stage, "More: route.smoothing"))
	equal(_commands(stage, "set_setting"), [{"key": "interface.theme", "value": "light"},
		{"key": "coach.freedom", "value": "sessions"}, {"key": "coach.sees_live_ride", "value": true},
		{"key": "route.smoothing", "value": 85}], "each as its kind")


func test_a_setting_the_core_adds_appears() -> void:
	var stage := await _on("settings")
	var settings := stage.fixture.object_of("settings").duplicate(true)
	settings.items.append({"key": "bell.loud", "group": "bell", "section": "Bell",
		"label": "Ring loudly", "help": "", "in_use": null,
		"form": "toggle", "default": false, "value": false, "is_set": false, "unavailable": "Not on this computer."})
	stage.fixture.set_area("settings", settings)
	await stage.frames(5)
	check(stage.texts().contains("Ring loudly") and stage.texts().contains("BELL"), "in a card of its group")
	check(_button(stage, "bell.loud=true").disabled, "and off while it has no effect")


func test_the_account_is_connected_and_the_key_not_kept() -> void:
	var stage := await _on("settings")
	stage.fixture.set_area("sync", {"account": "not_connected", "status": "not connected", "differences": []})
	await stage.frames(5)
	var screen := stage.shell.screen
	var fields := screen.find_children("*", "LineEdit", true, false)
	var athlete: LineEdit = fields.filter(func(f: LineEdit) -> bool: return str(f.get_meta("focus_key", "")) == "athlete id")[0]
	var secret: LineEdit = fields.filter(func(f: LineEdit) -> bool: return f.secret)[0]
	await _click(stage, athlete)
	athlete.text = "i42"
	athlete.text_changed.emit("i42")
	await _click(stage, secret)
	for letter in "k1":
		var event := InputEventKey.new()
		event.unicode = letter.unicode_at(0)
		event.pressed = true
		stage.push_input(event, true)
	equal(secret.text, "k1", "typed")
	# A change elsewhere makes the page anew; what was typed is still there.
	stage.fixture.set_area("system", stage.fixture.object_of("system").duplicate(true))
	await stage.frames(5)
	equal(secret.text, "k1", "kept until sent")
	await _click(stage, _button(stage, "Connect"))
	equal(_commands(stage, "connect_intervals"), [{"athlete_id": "i42", "api_key": "k1"}], "sent")
	equal(secret.text, "", "and gone")
	check(not stage.texts().contains("k1"), "and shown nowhere")
	await _click(stage, _button(stage, "Disconnect"))
	equal(_commands(stage, "disconnect_intervals").size(), 1, "and left again")
