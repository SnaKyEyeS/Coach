extends RealCase
## A ride from a file asked about over the real core, however it was brought
## in: from the Workouts page, from the Calendar, and dropped on the window.


func _ride_shown() -> String:
	for week: Dictionary in _stage.core.object("calendar").get("weeks", []):
		for day: Dictionary in week.days:
			for card: Dictionary in day.cards:
				if card.ride != null:
					return str(card.ride)
	return ""


func _question() -> String:
	var question: Variant = _stage.core.object("link_question").get("question")
	return str(question.title_text) if question is Dictionary else ""


## A file of a short ride of today, which is then no ride of this app any more.
func _file_of_a_ride() -> String:
	var core := _stage.core
	await take_the_devices()
	if not await ride_freely():
		return ""
	await get_tree().create_timer(3.0).timeout
	_stage.key(KEY_SPACE)
	await until(func() -> bool: return button_of("go_on") != null, "paused", 10.0)
	press("End ride")
	await _stage.frames(3)
	press("save")
	await until(func() -> bool: return says("Ride saved"), "saved")
	_stage.shell.go("calendar")
	await until(func() -> bool: return not _ride_shown().is_empty(), "on the calendar")
	var ride := _ride_shown()
	var said: Dictionary = await core.send({"fit_file": {"id": ride}})
	var path := OS.get_environment("COACH_TEST_ROOT").path_join("elsewhere.fit")
	DirAccess.copy_absolute(str(said.answer.path), path)
	await core.act("delete_ride", {"id": ride})
	await until(func() -> bool: return _ride_shown().is_empty(), "gone")
	return path


func test_every_way_of_importing_a_ride_brings_the_question() -> void:
	var stage := await open_real("ride_link")
	var core := stage.core
	var path := await _file_of_a_ride()
	if path.is_empty():
		return
	var today := Time.get_date_string_from_system()
	var workout := ProjectSettings.globalize_path("res://").path_join("../examples/workouts/2-endurance-1h.json")
	await core.act("import_file", {"path": workout})
	await until(func() -> bool: return not core.object("library").get("workouts", []).is_empty(), "a workout")
	await core.act("schedule", {"workout": core.object("library").workouts[0].id, "date": today})
	equal(_question(), "", "no ride yet")
	for way: String in ["workouts", "calendar", "drop"]:
		var page := "home" if way == "drop" else way
		stage.shell.go(page)
		await stage.frames(8)
		if way == "drop":
			stage.shell.drop_files(PackedStringArray([path]))
		else:
			stage.shell.screen.call(&"ask_for_file")
			await stage.frames(3)
			var dialog := stage.shell.screen.get(&"file_dialog" if way == "workouts" else &"_file_dialog") as FileDialog
			dialog.hide()
			dialog.files_selected.emit(PackedStringArray([path]))
		if not await until(func() -> bool: return not _question().is_empty(), way + ": asked"):
			return
		stage.shell.go("calendar")
		await until(func() -> bool: return stage.shell.link_card.visible and says(_question()), way + ": the card")
		await until(func() -> bool: return not _ride_shown().is_empty(), way + ": the ride on its day")
		await core.act("delete_ride", {"id": _ride_shown()})
		await until(func() -> bool: return _question().is_empty() and _ride_shown().is_empty(), way + ": gone again")
