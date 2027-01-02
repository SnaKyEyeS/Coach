extends RealCase
## Settings > Coach against the real host, with the stand-in for the agent: what
## its card says as the program and the sign-in come and go.


func _card() -> Control:
	return _stage.shell.screen.find_child("CoachCard", true, false)


func _action() -> Button:
	return button_of("coach action") as Button


func _list(key: String) -> OptionButton:
	return button_of(key) as OptionButton


func test_the_card_follows_the_program_and_the_sign_in() -> void:
	var program := OS.get_environment("COACH_FAKE")
	var stage := await open_real("card")
	stage.shell.go("coach_settings")
	if not await until(func() -> bool: return _card() != null and says("Ready"), "ready"):
		return
	check(says("Your rides and plan go to Anthropic.") and says("kept by this app"), "the quiet lines")
	check(_list("coach.provider") == null and says("Claude Code"), "one coach: its name, no list")

	var model := _list("coach.model")
	var haiku := -1
	for i in model.item_count:
		if model.get_item_text(i).begins_with("Haiku"):
			haiku = i
	model.item_selected.emit(haiku)
	await until(func() -> bool: return _list("coach.model") != null and _list("coach.model").selected == haiku,
		"the model is kept")

	var work := OS.get_environment("COACH_TEST_ROOT").path_join("card/coach/agents/claude/work")
	var marker := work.path_join("signed-out")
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
		return says("Claude Code is not installed") and _action() != null and _action().text == "Install"
	await until(is_gone, "gone: it offers to install it")
	# Not pressed: that would fetch the real one.
	DirAccess.rename_absolute(program + ".away", program)
	stage.shell.go("settings")
	await stage.frames(5)
	stage.shell.go("coach_settings")
	var is_back := func() -> bool:
		return says("Ready") and _action() != null and _action().tooltip_text == "Look again"
	await until(is_back, "found again")
