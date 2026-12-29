extends TestCase
## Boxes hold what is in them: a question grows with its words, and no outline
## of a field or ring of what has the keyboard is cut off by what it stands in.

const QUESTION := "Stop following “Ronde van Vlaanderen 160 km”? Its 74 sessions that were not ridden leave the calendar. What was ridden stays."


func _ask(stage: Stage, words: String) -> void:
	var actions := PlanActions.new(stage.core, stage.shell)
	stage.shell.add_child(actions)
	actions.press(CoreTypes.Offer.new({"action": "unfollow", "label": "Stop following", "command": {},
		"refused_text": null, "confirm_text": words}), {"id": "x"})


func _buttons_inside(stage: Stage, of: String) -> void:
	var panel := stage.shell.popover.get(&"_panel") as Control
	var buttons := stage.shell.popover.find_children("*", "Button", true, false).filter(
		func(one: Button) -> bool: return one.text != "" and one.is_visible_in_tree())
	equal(buttons.size(), 2, "two answers, " + of)
	for button: Button in buttons:
		check(panel.get_global_rect().encloses(button.get_global_rect()),
			"%s inside %s, %s" % [button.get_global_rect(), panel.get_global_rect(), of])


func test_a_question_is_as_tall_as_its_words_at_every_size() -> void:
	for zoom: int in [100, 125, 150]:
		for window: Vector2i in [Vector2i(1280, 720), Vector2i(960, 600), Vector2i(1920, 1080)]:
			for words: String in [QUESTION, QUESTION + " " + QUESTION]:
				var stage := await open(window)
				stage.fixture.set_setting("interface.zoom", zoom)
				await stage.frames(6)
				_ask(stage, words)
				await stage.frames(8)
				_buttons_inside(stage, "%s at %d %%, %d letters" % [window, zoom, words.length()])


## The words may take another line after the box has been measured, and no one
## says that the least height changed: the box still follows what is laid out.
func test_a_question_follows_words_that_grow_unannounced() -> void:
	var stage := await open()
	_ask(stage, "Sure?")
	await stage.frames(6)
	var content := (stage.shell.popover.get(&"_gutter") as Control).get_child(0) as Control
	for one: Dictionary in content.minimum_size_changed.get_connections():
		if (one.callable as Callable).get_object() == stage.shell.popover:
			content.minimum_size_changed.disconnect(one.callable)
	(content.find_children("*", "Label", true, false)[0] as Label).text = QUESTION
	await stage.frames(8)
	_buttons_inside(stage, "grown")


## The controls under `under` whose ring would be cut by a box that clips them,
## as {control: what cuts it}.
func _cut_of(under: Control) -> Dictionary:
	var cut := {}
	for control: Control in under.find_children("*", "Control", true, false):
		if control.focus_mode != Control.FOCUS_ALL or not control.is_visible_in_tree() \
				or not (control is LineEdit or control is Button or control is CheckBox):
			continue
		var ring := control.get_theme_stylebox("focus") as StyleBoxFlat
		if ring == null:
			continue
		var rect := control.get_global_rect()
		var around := rect.grow_individual(ring.expand_margin_left, ring.expand_margin_top,
			ring.expand_margin_right, ring.expand_margin_bottom)
		var above := control.get_parent() as Control
		while above:
			if above is ScrollContainer or above.clip_contents:
				var room := above.get_global_rect().grow(0.5)
				# What is scrolled out of sight is not cut by this.
				if room.encloses(rect) and not room.encloses(around):
					cut[control] = "%s %s by %s %s" % [control.name, around, above.get_class(), room]
			above = above.get_parent() as Control
	return cut


func _cut(under: Control) -> PackedStringArray:
	return PackedStringArray(_cut_of(under).values())


## At the edge of a page that scrolls, the ring is whole once its control has the
## keyboard: the page brings both into view.
func _cut_with_the_keyboard(stage: Stage, under: Control) -> PackedStringArray:
	var still := PackedStringArray()
	for control: Control in _cut_of(under):
		control.grab_focus()
		await stage.frames(4)
		if _cut_of(under).has(control):
			still.append(_cut_of(under)[control])
	return still


func test_no_ring_is_cut_in_a_pop_up() -> void:
	var stage := await open()
	var pop_ups := {
		"a new plan": func() -> void:
			stage.shell.go("plans")
			await stage.frames(6)
			check(stage.press("New plan"), "New plan")
			,
		"following a plan": func() -> void:
			for plan: Dictionary in stage.fixture.object_of("plan").plans:
				if plan.name == "Base, 8 weeks":
					stage.shell.go("plan", {"open": {"open_plan": {"id": plan.id}}})
			await stage.frames(8)
			stage.press("Follow this plan…")
			,
		"a question": func() -> void: _ask(stage, QUESTION),
		"the gears": func() -> void:
			stage.shell.go("settings")
			await stage.frames(6)
			stage.shell.screen.open_gearing()
			,
	}
	for what: String in pop_ups:
		stage.shell.close_popover()
		await (pop_ups[what] as Callable).call()
		await stage.frames(8)
		check(stage.shell.popover != null, what + " is up")
		if stage.shell.popover == null:
			continue
		equal(_cut(stage.shell.popover), PackedStringArray(), what)


func test_no_ring_is_cut_on_a_page() -> void:
	var stage := await open()
	for screen: String in ["home", "calendar", "plans", "workouts", "settings", "rider", "devices"]:
		stage.shell.go(screen)
		await stage.frames(8)
		equal(await _cut_with_the_keyboard(stage, stage.shell.screen), PackedStringArray(), screen)
	var pages: Dictionary = JSON.parse_string(
		FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/editor.json"))
	stage.fixture.set_area("workout_editor", {"editor": pages["sweet spot"].state.workout_editor.editor})
	stage.shell.go("workouts")
	await stage.frames(3)
	stage.shell.show_editor()
	await stage.frames(8)
	equal(_cut(stage.shell.editor_dialog), PackedStringArray(), "the workout editor")


func test_no_ring_is_cut_in_the_editor_s_question_on_leaving() -> void:
	var pages: Dictionary = JSON.parse_string(
		FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/editor.json"))
	var editor: Dictionary = pages["sweet spot"].state.workout_editor.editor
	editor.is_changed = true
	editor.cancel.confirm_text = "Discard your changes?"
	for window: Vector2i in [Vector2i(1280, 720), Vector2i(2560, 1440)]:
		var stage := await open(window)
		stage.fixture.set_area("workout_editor", {"editor": editor})
		stage.shell.go("workouts")
		await stage.frames(3)
		stage.shell.show_editor()
		await stage.frames(6)
		stage.key(KEY_ESCAPE)
		await stage.frames(8)
		check(stage.shell.popover != null, "asked")
		if stage.shell.popover != null:
			equal(_cut(stage.shell.popover), PackedStringArray(), "at %s" % window)
