extends RealCase
## The first run over the real core: an empty data directory, nothing
## remembered, the coach not signed in.


func _type(stage: Stage, key: String, text: String) -> void:
	for node in stage.shell.find_children("*", "LineEdit", true, false):
		if str(node.get_meta("focus_key", "")) == key:
			(node as LineEdit).grab_focus()
			(node as LineEdit).text = text
			(node as LineEdit).text_submitted.emit(text)
			await stage.frames(3)
			return
	check(false, "no field " + key)


func _figure(stage: Stage, field: String) -> Variant:
	for figure in stage.core.object("rider").get("figures", []):
		if figure.field == field and figure.get("current") != null:
			return figure.current.value.get(field)
	return null


func test_from_an_empty_directory_to_a_saved_ride() -> void:
	var work := OS.get_environment("COACH_TEST_ROOT").path_join("first/coach/agents/claude/work")
	DirAccess.make_dir_recursive_absolute(work)
	FileAccess.open(work.path_join("signed-out"), FileAccess.WRITE).close()
	var stage := await open_real("first")
	var core := stage.core
	await until(func() -> bool: return says("Welcome to Coach"), "the first steps are said")
	check(says("Connect a trainer") and says("Say who you are"), "one for the trainer, one for the rider")

	stage.shell.go("start")
	await until(func() -> bool: return says("Choose a session") and says("search in Devices"),
		"the screen before a ride says what is missing")

	stage.shell.go("rider")
	await until(func() -> bool:
		var way: Variant = core.object("rider").get("test_offer")
		return way is Dictionary and says(str(way.label)) and says("assumed"), "the rider page")
	await _type(stage, "weight_kg", "72")
	await until(func() -> bool: return _figure(stage, "weight_kg") != null, "the weight is kept")
	await _type(stage, "bike", "9.5")
	await until(func() -> bool:
		var rider := core.object("rider")
		return not rider.get("bike_is_assumed", true) and is_equal_approx(rider.bike.mass_kg, 9.5),
		"the bike's weight is kept on an empty profile")
	await _type(stage, "ftp_w", "nonsense")
	await until(func() -> bool: return says("is not a number"), "said")
	await _type(stage, "ftp_w", "5")
	await stage.frames(30)
	check(_figure(stage, "ftp_w") != null or not core.object("notices").is_empty() and says("FTP"),
		"an unlikely FTP is kept or refused aloud")
	await _type(stage, "ftp_w", "220")
	await until(func() -> bool: return _figure(stage, "ftp_w") == 220, "the FTP is kept")

	stage.shell.go("home")
	await stage.frames(3)
	stage.shell.toggle_coach(true)
	stage.shell.chat.check()
	await until(func() -> bool: return says("Sign in") and says("Not signed in"), "the coach says to sign in")

	await take_the_devices()
	stage.shell.go("home")
	await until(func() -> bool: return not says("Welcome to Coach"), "nothing more to set up")
	if not await ride_freely():
		return
	await get_tree().create_timer(8.0).timeout
	stage.key(KEY_SPACE)
	await until(func() -> bool: return says("End ride"), "paused")
	press("End ride")
	await stage.frames(5)
	press("Save ride")
	await until(func() -> bool: return says("Ride saved"), "saved")
