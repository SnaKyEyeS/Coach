extends TestCase
## Where to ride: the World and Route rows before a ride, and their pickers.

const KWAREMONT := "gpx-kwaremont"


func _button(stage: Stage, focus_key: String) -> Button:
	for node in stage.shell.find_children("*", "Button", true, false):
		if str(node.get_meta("focus_key", "")) == focus_key and node.is_visible_in_tree() \
				and not node.is_queued_for_deletion():
			return node
	return null


func _picker(stage: Stage) -> Picker:
	if stage.shell.popover == null:
		return null
	var found := stage.shell.popover.find_children("*", "VBoxContainer", true, false).filter(
		func(n: Node) -> bool: return n is Picker)
	return null if found.is_empty() else found[0]


func _open(row: String) -> Stage:
	var stage := await open(Vector2i(1440, 900))
	stage.shell.go("start")
	await stage.frames(4)
	stage.fixture.sent.clear()
	_button(stage, row).pressed.emit()
	await stage.frames(8)
	return stage


func _sent(stage: Stage) -> Array:
	return stage.fixture.sent.map(func(c: Dictionary) -> String: return str(c.keys()[0]))


func _place(stage: Stage) -> Dictionary:
	return stage.fixture.object_of("preparation").chosen_place


func _click(stage: Stage, key: String, twice := false) -> void:
	var button := _button(stage, key)
	check(button != null, key)
	if button == null:
		return
	button.pressed.emit()
	if twice:
		var event := InputEventMouseButton.new()
		event.button_index = MOUSE_BUTTON_LEFT
		event.pressed = true
		event.double_click = true
		button.gui_input.emit(event)
	await stage.frames(5)


func test_the_rows_say_where_the_ride_is() -> void:
	var stage := await open(Vector2i(1440, 900))
	stage.shell.go("start")
	await stage.frames(4)
	for pair in [["world", "No world"], ["route", "Flat road"]]:
		var row := _button(stage, pair[0])
		check(row != null and not row.find_children("*", "Label", true, false).filter(
			func(l: Label) -> bool: return l.text == pair[1]).is_empty(), "%s says %s" % [pair[0], pair[1]])


func test_a_picker_is_filled_while_it_is_open() -> void:
	var stage := await _open("world")
	check(_picker(stage) is WorldPicker, "the worlds")
	equal(_sent(stage), ["open_routes"], "asked for")
	var worlds := _picker(stage).worlds()
	equal(_picker(stage).choices().size(), worlds.size(), "a card for each")
	equal(_picker(stage).selected, "none", "No world is chosen")
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	check(stage.shell.popover == null, "Escape closes it")
	equal(_sent(stage), ["open_routes", "close_routes"], "and the core is told")


func test_a_click_selects_and_the_button_uses() -> void:
	var stage := await _open("world")
	var world := _picker(stage).worlds()[1]
	await _click(stage, "choice " + WorldPicker.name_of(world.id))
	equal(_picker(stage).selected, WorldPicker.name_of(world.id), "selected")
	check(not "choose_route" in _sent(stage), "not yet used")
	_picker(stage).use_button.pressed.emit()
	await stage.frames(8)
	check(stage.shell.popover == null, "closed")
	equal([_place(stage).world_id, _place(stage).route_id], [world.id, "main"], "used")


func test_a_double_click_selects_and_uses() -> void:
	var stage := await _open("world")
	var world := _picker(stage).worlds()[2]
	await _click(stage, "choice " + WorldPicker.name_of(world.id), true)
	check(stage.shell.popover == null, "closed")
	equal(_place(stage).world_id, world.id, "used")
	equal(_sent(stage).count("choose_route"), 1, "sent once")


func test_arrows_move_and_enter_uses() -> void:
	var stage := await _open("route")
	equal(_picker(stage).selected, "flat", "the chosen one has the keyboard")
	stage.key(KEY_DOWN)
	await stage.frames(3)
	equal(_picker(stage).selected, KWAREMONT, "the next one")
	check(stage.find_text("This workout gets", stage.shell.popover) != null or _says(stage, "This workout gets"),
		"how far the workout gets")
	stage.key(KEY_ENTER)
	await stage.frames(8)
	check(stage.shell.popover == null, "closed")
	equal(_place(stage).route_id, KWAREMONT, "used")


func _says(stage: Stage, words: String) -> bool:
	return stage.shell.popover.find_children("*", "Label", true, false).any(
		func(l: Label) -> bool: return words in l.text)


func test_a_double_click_on_a_route_uses_it() -> void:
	var stage := await _open("route")
	await _click(stage, "choice " + KWAREMONT, true)
	check(stage.shell.popover == null, "closed")
	equal(_place(stage).route_id, KWAREMONT, "used")


func test_an_imported_file_is_selected() -> void:
	var stage := await _open("route")
	var picker := _picker(stage) as RoutePicker
	var before := picker.choices().size()
	picker.import_files(PackedStringArray(["/home/rider/Muur.gpx"]))
	await stage.frames(8)
	# Not the last one sent on a slow machine: the map of the choice that rested may follow it.
	var imports := stage.fixture.sent.filter(func(command: Dictionary) -> bool: return command.has("import_file"))
	equal(imports, [{"import_file": {"path": "/home/rider/Muur.gpx"}}], "the core's command, once")
	equal(picker.choices().size(), before + 1, "it is listed")
	equal(picker.selected, "gpx-Muur", "and selected")


func test_removing_a_route_asks_first() -> void:
	var stage := await _open("route")
	await _click(stage, "choice " + KWAREMONT)
	await _click(stage, "remove " + KWAREMONT)
	check(not "delete_course" in _sent(stage), "not before the answer")
	await _click(stage, "yes remove " + KWAREMONT)
	await stage.frames(5)
	check("delete_course" in _sent(stage), "removed")
	check(_button(stage, "choice " + KWAREMONT) == null, "gone from the list")
	check(stage.shell.popover != null, "the picker stays")


func test_a_world_has_its_own_routes() -> void:
	var stage := await _open("world")
	var world := _picker(stage).worlds()[1]
	await _click(stage, "choice " + WorldPicker.name_of(world.id), true)
	_button(stage, "route").pressed.emit()
	await stage.frames(8)
	equal(_picker(stage).choices(), ["main"], "the loop")
	check(stage.find_text("Import GPX files…", stage.shell.popover) == null, "no import in a world")


func test_the_dialog_fits_a_small_window() -> void:
	for row in ["world", "route"]:
		var stage := await open(Vector2i(1280, 720))
		stage.shell.go("start")
		await stage.frames(4)
		_button(stage, row).pressed.emit()
		await stage.frames(8)
		var panel := stage.shell.popover.panel_rect()
		check(Rect2(Vector2.ZERO, Vector2(1280, 720)).encloses(panel), "%s picker: %s" % [row, panel])
		close()


func test_several_files_at_once() -> void:
	var stage := await _open("route")
	var picker := _picker(stage) as RoutePicker
	var before := picker.choices().size()
	var said: Array = []
	stage.core.failed.connect(func(why: String) -> void: said.append(why))
	stage.fixture.fail_with = "It has no road."
	picker.import_files(PackedStringArray(["/r/broken.gpx", "/r/Muur.gpx", "/r/Bosberg.gpx"]))
	await stage.frames(12)
	equal(picker.choices().size(), before + 2, "the routes are listed")
	equal(picker.selected, "gpx-Bosberg", "the last one is selected")
	equal(said.size(), 1, "the refused file is said")
	check(not said.is_empty() and str(said[0]) == "broken.gpx: It has no road.", "by its name")
