extends TestCase


func _stepper(stage: Stage, key: String) -> Stepper:
	for node in stage.shell.find_children("*", "", true, false):
		if node is Stepper and node.is_visible_in_tree() \
				and str((node as Stepper).less.get_meta("focus_key")) == "Less: " + key:
			return node
	return null


func _settings(zoom := 100) -> Stage:
	var stage := await open()
	if zoom != 100:
		stage.fixture.set_setting("interface.zoom", zoom)
	stage.shell.go("settings")
	await stage.frames(5)
	return stage


func _middle(control: Control) -> float:
	return control.get_global_rect().get_center().y


func test_the_parts_stand_on_one_line() -> void:
	for zoom in [100, 150]:
		var stage := await _settings(zoom)
		var stepper := _stepper(stage, "route.smoothing")
		var unit: Label = stepper.get_child(1)
		var middle := _middle(stepper.less)
		for part: Control in [stepper.more, stepper.field.edit, unit]:
			check(absf(_middle(part) - middle) <= 0.5, "%s is on the line at %d %%" % [part.get_class(), zoom])
		equal(stepper.less.size, stepper.more.size, "the buttons are of one size")
		equal([stepper.less.size.y, stepper.field.edit.size.y], [34.0, 34.0], "as high as the number")
		equal(stepper.size.y, 36.0, "not stretched by the row")


func test_the_buttons_and_the_typed_number_change_the_setting() -> void:
	var stage := await _settings()
	_stepper(stage, "route.smoothing").more.pressed.emit()
	await stage.frames(3)
	equal(stage.fixture.sent.back(), {"set_setting": {"key": "route.smoothing", "value": 85}}, "one step up")
	_stepper(stage, "route.smoothing").field.committed.emit("900")
	await stage.frames(3)
	equal(stage.fixture.sent.back(), {"set_setting": {"key": "route.smoothing", "value": 300}}, "held in its range")
	check(_stepper(stage, "route.smoothing").more.disabled, "no further up")


func test_the_intensity_is_stepped_before_a_ride() -> void:
	var stage := await open()
	stage.shell.go("start")
	await stage.frames(5)
	var stepper := _stepper(stage, "intensity")
	check(stepper.field == null, "the number is only shown")
	stepper.less.pressed.emit()
	await stage.frames(3)
	equal(stage.fixture.sent.back(), {"choose_intensity": {"percent": 99}}, "one percent down")


func test_no_tooltip_shows_a_setting_s_key() -> void:
	var stage := await open()
	var keys: Array = stage.fixture.object_of("settings").items.map(
		func(item: Dictionary) -> String: return str(item.key))
	for page in ["home", "settings", "start", "rider", "devices", "workouts"]:
		stage.shell.go(page)
		await stage.frames(5)
		for node in stage.shell.find_children("*", "Control", true, false):
			var said := (node as Control).tooltip_text
			for key: String in keys:
				check(not said.contains(key), "%s: “%s”" % [page, said])


func test_quick_presses_all_count_and_stop_at_the_end() -> void:
	var stage := await _settings()
	var sent := stage.fixture.sent.size()
	for i in 4:
		_stepper(stage, "route.smoothing").more.pressed.emit()
	equal(stage.fixture.sent.slice(sent).map(func(one: Dictionary) -> float: return one.set_setting.value),
		[85.0, 95.0, 105.0, 115.0],
		"four presses are four steps, before any answer")
	await stage.frames(5)
	for i in 40:
		_stepper(stage, "route.smoothing").more.pressed.emit()
	equal(int(stage.fixture.sent.back().set_setting.value), 300, "never past the limit")
	check(_stepper(stage, "route.smoothing").more.disabled, "and no further, though not yet answered")
