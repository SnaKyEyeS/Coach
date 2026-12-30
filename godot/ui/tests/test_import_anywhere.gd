extends TestCase
## "Import…" at the head of the Calendar, files dropped on the window, and the
## one size of the buttons at the head of the pages.


func _on(page: String, window := Vector2i(1280, 720)) -> Stage:
	var stage := await open(window)
	stage.shell.go(page)
	await stage.frames(6)
	return stage


func _named(stage: Stage, name_of: String) -> Button:
	return stage.shell.screen.find_child(name_of, true, false) as Button


func _imports(stage: Stage) -> Array:
	return stage.fixture.sent.filter(
		func(command: Dictionary) -> bool: return command.has("import_file"))


func _said_in_the_bar(stage: Stage) -> String:
	var words: PackedStringArray = []
	for label: Label in stage.shell.status.message.find_children("*", "Label", true, false):
		if label.is_visible_in_tree() and not label.is_queued_for_deletion():
			words.append(label.text)
	return " ".join(words)


func test_import_ends_where_sundays_column_does() -> void:
	for window: Vector2i in [Vector2i(1280, 720), Vector2i(1920, 1080), Vector2i(1000, 700)]:
		var stage := await _on("calendar", window)
		var grid: Control = stage.shell.screen.get(&"_grid")
		var sunday := (grid.get_child(0).get_child(6) as Control).get_global_rect()
		var day := (grid.get_child(1).get_child(6) as Control).get_global_rect()
		var bring := _named(stage, "Import").get_global_rect()
		equal(bring.end.x, sunday.end.x, "%s: the heading of Sunday" % window)
		equal(bring.end.x, day.end.x, "%s: Sunday's day" % window)


func test_the_calendar_imports_what_the_dialog_gives() -> void:
	var stage := await _on("calendar")
	_named(stage, "Import").pressed.emit()
	await stage.frames(3)
	var dialogs := stage.shell.screen.find_children("*", "FileDialog", true, false)
	equal(dialogs.size(), 1, "the computer's own dialog")
	(dialogs[0] as FileDialog).files_selected.emit(PackedStringArray(["/made/up/ramp.zwo"]))
	await stage.frames(8)
	equal(_imports(stage), [{"import_file": {"path": "/made/up/ramp.zwo"}}], "one file")
	check(not _said_in_the_bar(stage).is_empty(), "the bar says what came in")


func test_files_dropped_on_any_page_are_imported_and_said() -> void:
	for page: String in ["home", "calendar", "settings", "workouts", "plans"]:
		var stage := await _on(page)
		var height: float = stage.shell.status.size.y
		stage.shell.drop_files(PackedStringArray(["/made/up/ramp.zwo"]))
		await stage.frames(8)
		equal(_imports(stage).size(), 1, page + ": imported")
		# The lists of workouts and plans say it under their headings.
		equal(_said_in_the_bar(stage).is_empty(), page in ["workouts", "plans"], page + ": in the bar")
		equal(stage.shell.status.size.y, height, page + ": the bar is as tall")


func test_what_the_bar_says_of_an_import_is_put_away() -> void:
	var stage := await _on("home")
	stage.shell.drop_files(PackedStringArray(["/made/up/ramp.zwo", "/made/up/two.zwo"]))
	await stage.frames(10)
	check(_said_in_the_bar(stage).contains("Imported"), "counted: " + _said_in_the_bar(stage))
	for button: Button in stage.shell.status.message.find_children("*", "Button", true, false):
		if str(button.get_meta("focus_key", "")) == "dismiss imported":
			button.pressed.emit()
	await stage.frames(5)
	equal(_said_in_the_bar(stage), "", "put away")


func test_a_drop_is_refused_in_a_ride_and_while_the_core_is_away() -> void:
	var stage := await _on("ride")
	equal(stage.shell.screen_name, "ride", "a ride is on screen")
	stage.shell.drop_files(PackedStringArray(["/made/up/ramp.zwo"]))
	await stage.frames(6)
	equal(_imports(stage), [], "not in a ride")
	stage = await _on("calendar")
	stage.fixture.set_status("lost")
	await stage.frames(5)
	stage.shell.drop_files(PackedStringArray(["/made/up/ramp.zwo"]))
	await stage.frames(6)
	equal(_imports(stage), [], "not without the core")
	check(_named(stage, "Import").disabled, "as the button")


func test_the_buttons_at_the_head_of_the_pages_are_one_size() -> void:
	for one: Array in [["calendar", ["Import"]], ["workouts", ["Import", "New"]], ["plans", ["Import"]]]:
		var stage := await _on(one[0])
		for name_of: String in one[1]:
			equal(_named(stage, name_of).size.y, float(Tokens.BAR_BUTTON), "%s: %s" % [one[0], name_of])
