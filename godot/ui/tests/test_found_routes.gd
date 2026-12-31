extends TestCase
## The routes that turn up in the watched folder, offered where a route is chosen.


func _offer(action: String, label: String, command: Dictionary, about: Variant = null) -> Dictionary:
	return {"action": action, "label": label, "command": command, "refused_text": null,
		"confirm_text": null, "about_text": about, "is_advised": false, "is_chosen": false}


func _route(id: String, name_of: String) -> Dictionary:
	return {"id": id, "name": name_of, "file_name": name_of + ".gpx", "length_m": 2200.0,
		"length_text": "2.2 km", "ascent_m": 60.0, "ascent_text": "60 m", "text": name_of,
		"offers": [_offer("import", "Import", {"import_found": {"id": id}}),
			_offer("ignore", "Ignore", {"ignore_found": {"ids": [id]}})]}


func _finds() -> Dictionary:
	return {"folder_path": "/home/rider/Routes", "problem_text": null,
		"waiting": 2, "waiting_text": "2 new routes in your folder",
		"arrived": [_route("a", "Koppenberg"), _route("b", "Paterberg")],
		"there_already": [_route("c", "Muur")],
		"put_away": _offer("ignore", "Leave the rest", {"ignore_found": {"ids": ["c"]}},
			"They are not offered again.")}


func _picker(window := Vector2i(1440, 900)) -> Stage:
	var stage := await open(window)
	stage.shell.go("start")
	await stage.frames(4)
	for node in stage.shell.find_children("*", "Button", true, false):
		if str(node.get_meta("focus_key", "")) == "route" and node.is_visible_in_tree():
			(node as Button).pressed.emit()
			break
	await stage.frames(8)
	return stage


func _line(stage: Stage) -> FoundRoutes:
	return stage.shell.popover.find_child("Found", true, false) as FoundRoutes


func _in_list(stage: Stage, path: String) -> Button:
	return (_line(stage).find_child("FoundList", false, false) as HangList).panel.find_child(path, true, false) as Button


func test_the_finds_are_told_in_a_line_that_moves_nothing() -> void:
	var stage := await _picker()
	var line := _line(stage)
	check(not line.visible, "nothing to tell")
	var picker := line.get_parent().get_parent() as Picker
	var before := [picker.body.get_global_rect(), picker.head.size, stage.shell.popover.panel_rect()]
	stage.fixture.set_area("found_routes", _finds())
	await stage.frames(5)
	check(line.visible and line.text == "2 new routes in your folder", "the core's sentence")
	equal([picker.body.get_global_rect(), picker.head.size, stage.shell.popover.panel_rect()],
		before, "nothing moved")
	check(not line.is_open(), "nothing pops up by itself")


func test_the_list_sends_the_core_s_offers() -> void:
	var stage := await _picker()
	stage.fixture.set_area("found_routes", _finds())
	await stage.frames(3)
	_line(stage).pressed.emit()
	await stage.frames(5)
	var list: Control = (_line(stage).find_child("FoundList", false, false) as HangList).panel
	check(Rect2(Vector2.ZERO, Vector2(1440, 900)).encloses(list.get_global_rect()), "in the window")
	for name_of: String in ["Koppenberg", "Paterberg", "Muur"]:
		check(stage.find_text(name_of, list) != null, "lists " + name_of)
	stage.fixture.sent.clear()
	_in_list(stage, "import a").pressed.emit()
	_in_list(stage, "ignore b").pressed.emit()
	(stage.find_text("Leave the rest", list) as Button).pressed.emit()
	await stage.frames(3)
	equal(stage.fixture.sent.filter(func(c: Dictionary) -> bool:
		return c.has("import_found") or c.has("ignore_found")), [{"import_found": {"id": "a"}},
		{"ignore_found": {"ids": ["b"]}}, {"ignore_found": {"ids": ["c"]}}], "as offered")


func test_escape_closes_the_list_and_then_the_picker() -> void:
	var stage := await _picker()
	stage.fixture.set_area("found_routes", _finds())
	await stage.frames(3)
	_line(stage).pressed.emit()
	await stage.frames(5)
	stage.key(KEY_ESCAPE)
	await stage.frames(3)
	check(stage.shell.popover != null and not _line(stage).is_open(), "the list alone")
	stage.key(KEY_ESCAPE)
	await stage.frames(3)
	check(stage.shell.popover == null, "then the dialog")


func test_the_line_goes_with_the_last_find() -> void:
	var stage := await _picker()
	stage.fixture.set_area("found_routes", _finds())
	await stage.frames(3)
	_line(stage).pressed.emit()
	await stage.frames(5)
	stage.fixture.set_area("found_routes", {"folder_path": "/home/rider/Routes",
		"problem_text": null, "waiting": null, "waiting_text": null, "arrived": [], "there_already": [],
		"put_away": null})
	await stage.frames(3)
	check(not _line(stage).visible and not _line(stage).is_open(), "gone, and the list with it")


func test_a_world_has_no_line() -> void:
	var stage := await open(Vector2i(1440, 900))
	stage.fixture.set_area("found_routes", _finds())
	stage.shell.go("start")
	await stage.frames(4)
	for node in stage.shell.find_children("*", "Button", true, false):
		if str(node.get_meta("focus_key", "")) == "world" and node.is_visible_in_tree():
			(node as Button).pressed.emit()
			break
	await stage.frames(8)
	check(stage.shell.popover.find_child("Found", true, false) == null, "not among the worlds")
