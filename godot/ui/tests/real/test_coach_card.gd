extends RealCase
## Settings > Coach against the real host, with the stand-in for Claude Code: what
## its card says as the program and the sign-in come and go.


func _card() -> Control:
	return _stage.shell.screen.find_child("CoachCard", true, false)


func _action() -> Button:
	return button_of("coach action") as Button


func _list(key: String) -> OptionButton:
	return button_of(key) as OptionButton


func test_the_card_follows_the_program_and_the_sign_in() -> void:
	var marker := OS.get_environment("HOME").path_join("fake-logged-out")
	var program := OS.get_environment("COACH_FAKE")
	DirAccess.remove_absolute(marker)
	var stage := await open_real("card")
	stage.shell.go("coach_settings")
	if not await until(func() -> bool: return _card() != null and says("Ready"), "ready"):
		return
	check(says("Your rides and plan go to Anthropic.") and says("no account is stored here"), "the quiet lines")
	check(_list("coach.provider") == null and says("Claude Code"), "one coach: its name, no list")

	var model := _list("coach.model")
	var haiku := -1
	for i in model.item_count:
		if model.get_item_text(i).begins_with("Haiku"):
			haiku = i
	model.item_selected.emit(haiku)
	await until(func() -> bool: return _list("coach.model") != null and _list("coach.model").selected == haiku,
		"the model is kept")

	FileAccess.open(marker, FileAccess.WRITE).close()
	press("coach action")
	if not await until(func() -> bool: return _action() != null and _action().text == "Sign in", "signed out"):
		return
	stage.shell.go("settings")
	await stage.frames(5)
	stage.shell.go("coach_settings")
	await until(func() -> bool: return _action() != null and _action().text == "Sign in", "as it was left")

	DirAccess.remove_absolute(marker)
	DirAccess.rename_absolute(program, program + ".away")
	# Looked at again as the page opens.
	stage.shell.go("settings")
	await stage.frames(5)
	stage.shell.go("coach_settings")
	var is_gone := func() -> bool:
		return says("Claude Code is not installed") and _action() != null and _action().text == "Look again"
	await until(is_gone, "gone")
	check(button_of("coach link") != null, "with where to get it")
	DirAccess.rename_absolute(program + ".away", program)
	press("coach action")
	var is_back := func() -> bool:
		return says("Ready") and _action() != null and _action().tooltip_text == "Look again"
	await until(is_back, "found again")
