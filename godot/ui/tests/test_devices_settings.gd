extends TestCase
## The settings, and leaving the Devices screen, worked by pointer and keys.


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


func test_the_devices_head_is_the_names_alone() -> void:
	var stage := await _on("devices")
	check(not stage.texts().contains("Esc"), "no key named")
	equal(stage.shell.screen.find_children("*", "Button", true, false).filter(
		func(node: Node) -> bool: return (node as Button).text == "×"), [], "no cross")
	var line := stage.shell.screen.find_children("*", "TitleSwitch", true, false)[0].get_parent()
	equal(line.get_child_count(), 1, "nothing beside the names")
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	equal(stage.shell.screen_name, "devices", "Escape stays")


func test_settings_are_changed_by_hand() -> void:
	var stage := await _on("settings")
	await _click(stage, _button(stage, "interface.theme=light"))
	await _click(stage, _button(stage, "More: route.smoothing"))
	stage.shell.go("coach_settings")
	await stage.frames(5)
	await _click(stage, _button(stage, "coach.freedom=sessions"))
	await _click(stage, _button(stage, "coach.sees_live_ride=true"))
	equal(_commands(stage, "set_setting"), [{"key": "interface.theme", "value": "light"},
		{"key": "route.smoothing", "value": 85}, {"key": "coach.freedom", "value": "sessions"},
		{"key": "coach.sees_live_ride", "value": true}], "each as its kind")


func test_a_setting_the_core_adds_appears() -> void:
	var stage := await _on("settings")
	var settings := stage.fixture.object_of("settings").duplicate(true)
	settings.items.append({"key": "bell.loud", "group": "bell", "section": "Bell",
		"label": "Ring loudly", "help": "",
		"form_kind": "toggle", "default": false, "value": false, "is_set": false,
		"unavailable_text": "Not on this computer."})
	stage.fixture.set_area("settings", settings)
	await stage.frames(5)
	check(stage.texts().contains("Ring loudly") and stage.texts().contains("BELL"), "in a card of its group")
	check(_button(stage, "bell.loud=true").disabled, "and off while it has no effect")


func test_a_folder_is_chosen_with_a_dialog_and_never_typed() -> void:
	var stage := await _on("settings")
	var row := _button(stage, "routes.folder choose").get_parent()
	equal(row.find_children("*", "Button", true, false).size(), 1, "nothing to clear")
	check(row.find_children("*", "LineEdit", true, false).is_empty(), "no field to type in")
	equal((row as FolderField).shown.text, "None", "said quietly")
	var long := "/home/rider/" + "a very long name of a folder/".repeat(6) + "Downloads"
	var settings := stage.fixture.object_of("settings").duplicate(true)
	for item: Dictionary in settings.items:
		if item.key == "routes.folder":
			item.value = long
			item.value_text = long
	stage.fixture.set_area("settings", settings)
	await stage.frames(6)
	row = _button(stage, "routes.folder choose").get_parent()
	var shown := (row as FolderField).shown
	check(shown.text.begins_with("/home") and shown.text.ends_with("Downloads") and "…" in shown.text,
		"cut in the middle: " + shown.text)
	equal(shown.tooltip_text, long, "the whole in the tooltip")
	stage.fixture.sent.clear()
	await _click(stage, _button(stage, "routes.folder clear"))
	equal(_commands(stage, "set_setting"), [{"key": "routes.folder", "value": ""}], "cleared")
	await _click(stage, _button(stage, "routes.folder choose"))
	var dialog: FileDialog = stage.shell.screen.get("folder_dialog")
	equal([dialog.file_mode, dialog.use_native_dialog], [FileDialog.FILE_MODE_OPEN_DIR, true], "the computer's own")
	stage.fixture.sent.clear()
	dialog.dir_selected.emit("/home/rider/GPX")
	await stage.frames(3)
	equal(_commands(stage, "set_setting"), [{"key": "routes.folder", "value": "/home/rider/GPX"}], "what was chosen")
	dialog.hide()


func test_a_setting_without_help_is_its_label_and_values() -> void:
	var stage := await _on("settings")
	var row := _button(stage, "worlds.quality=low").get_parent()
	while not row.has_meta("setting"):
		row = row.get_parent()
	var words := row.get_child(0)
	equal(words.get_children().map(func(one: Node) -> String: return (one as Label).text),
		["Quality of the worlds"], "no line under it")


func test_a_long_choice_is_a_list_that_sends_the_core_s_command() -> void:
	var stage := await _on("coach_settings")
	var lists := {}
	for list: OptionButton in stage.shell.screen.find_children("*", "OptionButton", true, false):
		lists[str(list.get_meta("focus_key", ""))] = list
	check(lists.has("coach.model") and lists.has("coach.effort"), "the model and the effort: %s" % str(lists.keys()))
	if not lists.has("coach.effort"):
		return
	var effort: OptionButton = lists["coach.effort"]
	equal([effort.item_count, effort.get_item_text(effort.selected)], [5, "Medium"], "the core's words")
	check(not stage.texts().contains("A change counts from your next message"), "no help, no line")
	stage.fixture.sent.clear()
	effort.show_popup()
	await stage.frames(2)
	stage.fixture.set_area("settings", stage.fixture.object_of("settings"))
	await stage.frames(4)
	check(is_instance_valid(effort) and effort.is_inside_tree(), "an open list is not taken away")
	effort.get_popup().hide()
	await stage.frames(5)
	if not is_instance_valid(effort) or not effort.is_inside_tree():
		effort = stage.shell.screen.find_children("*", "OptionButton", true, false).filter(
			func(l: OptionButton) -> bool: return str(l.get_meta("focus_key", "")) == "coach.effort")[0]
	effort.item_selected.emit(2)
	await stage.frames(5)
	equal(stage.fixture.sent, [{"set_setting": {"key": "coach.effort", "value": "high"}}], "as offered")


func test_the_account_is_connected_and_the_key_not_kept() -> void:
	var stage := await _on("settings")
	stage.fixture.set_area("sync", {"account": "not_connected", "state_text": "not connected", "differences": []})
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


func test_a_battery_is_said_only_when_it_is_low() -> void:
	var stage := await open()
	stage.shell.go("start")
	await stage.frames(4)
	check(not stage.texts().contains("Battery low"), "nothing while it is not")
	stage.fixture.low_battery()
	await stage.frames(4)
	check(stage.texts().contains("Battery low, 15 %"), "before a ride")
	check(stage.find_text("Ready") != null, "the trainer is still just ready")
	var preparation: Dictionary = stage.fixture.object_of("preparation").duplicate(true)
	preparation.devices[2].battery_low_text = "Battery low, 9 %"
	stage.fixture.set_area("preparation", preparation)
	await stage.frames(4)
	check(stage.texts().contains(preparation.devices[2].text) and stage.texts().contains("Battery low, 9 %"),
		"one that is not ready keeps its sentence, with the battery after it")
	stage.shell.go("devices")
	await stage.frames(4)
	stage.fixture.set_area("devices", DeviceStates.of("battery_low"))
	await stage.frames(4)
	check(stage.texts().contains("Battery low, 15 %"), "on the devices screen")
