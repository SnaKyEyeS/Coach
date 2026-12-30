extends TestCase
## The workout editor: what is drawn of the core's draft, and what each thing the
## hand does sends. The draft is the core's example, a sweet spot with a repeat;
## what a command does to it is tested in the core.


## One of the core's whole pages of the editor, the given fields replaced:
## "sweet spot" (a step of its repeat chosen), "repeat chosen", "problem" or
## "empty".
static func _draft(with := {}, which := "sweet spot") -> Dictionary:
	var pages: Dictionary = JSON.parse_string(
		FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/editor.json"))
	var editor: Dictionary = pages[which].state.workout_editor.editor
	editor.merge(with, true)
	return editor


func _at_the_editor(editor: Dictionary, window := Vector2i(1280, 720)) -> Stage:
	var stage := await open(window)
	stage.fixture.set_area("workout_editor", {"editor": editor})
	stage.shell.go("workouts")
	await stage.frames(3)
	stage.shell.show_editor()
	await stage.frames(6)
	return stage


func _is_open(stage: Stage) -> bool:
	return stage.shell.editor_dialog != null


func _named(stage: Stage, path: String) -> Control:
	return stage.shell.editor_dialog.find_child(path, true, false) as Control


func _list(stage: Stage) -> StepList:
	return _named(stage, "Steps") as StepList


func _shape(stage: Stage) -> ShapeView:
	return _named(stage, "Shape") as ShapeView


## The changes sent since `from`.
func _changes(stage: Stage, from: int) -> Array:
	return stage.fixture.sent.slice(from).map(func(command: Dictionary) -> Variant:
		return command.get("change_workout_draft", {}).get("change", command))


func _mouse(stage: Stage, at: Vector2, pressed: Variant = null) -> void:
	var motion := InputEventMouseMotion.new()
	motion.position = at
	motion.global_position = at
	motion.button_mask = MOUSE_BUTTON_MASK_LEFT if pressed == null else 0
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	stage.push_input(motion, true)
	if pressed != null:
		var button := InputEventMouseButton.new()
		button.button_index = MOUSE_BUTTON_LEFT
		button.position = at
		button.global_position = at
		button.pressed = pressed
		stage.push_input(button, true)


## Presses at `from`, pulls to `to`, lets go.
func _pull(stage: Stage, from: Vector2, to: Vector2) -> void:
	_mouse(stage, from, true)
	_mouse(stage, from.lerp(to, 0.5))
	await stage.frames(2)
	_mouse(stage, to)
	await stage.frames(2)
	_mouse(stage, to, false)
	await stage.frames(2)


func test_the_draft_is_drawn_in_the_cores_words() -> void:
	var editor := _draft()
	var stage := await _at_the_editor(editor)
	var texts := stage.texts()
	for words: String in [editor.name, editor.facts_text, editor.sentence_text, "repeat · 45 min in all",
			"12 min", "87–92 %", "Step 2", "in all 3 repeats", "183–193 W at FTP 210 W", "85–95 rpm",
			"Warm-up", "Intervals"]:
		check(texts.contains(words), "says " + words)
	equal(_list(stage).get_child_count(), editor.rows.size(), "a row each")
	equal(_shape(stage).hit(Vector2(-50, -50)), {}, "nothing beside the shape")
	check((_named(stage, "Save") as Button).disabled == false, "it can be saved")


func test_what_is_typed_and_chosen_is_sent() -> void:
	var stage := await _at_the_editor(_draft())
	var from := stage.fixture.sent.size()
	var name_field := _named(stage, "Name") as LineEdit
	name_field.text = "Mine"
	name_field.text_changed.emit("Mine")
	var described := _named(stage, "Description") as LineEdit
	described.text = "Easy"
	described.text_changed.emit("Easy")
	(_named(stage, "Tags").get_child(0) as Button).pressed.emit()
	(_named(stage, "AddTag") as Button).pressed.emit()
	await stage.frames(3)
	var tag := _named(stage, "NewTag") as LineEdit
	tag.text = "hills"
	tag.text_submitted.emit("hills")
	(_named(stage, "Adds").get_child(4) as Button).pressed.emit()
	(_list(stage).row_of(1)).pressed.emit()
	await stage.frames(3)
	equal(_changes(stage, from), [{"name": "Mine"}, {"description": "Easy"}, {"remove_tag": 0},
		{"add_tag": "hills"}, {"add": "intervals"}, {"choose": 1}], "each sends its change")
	check(name_field.text == "Mine", "what is typed stands")


func test_the_fields_send_their_changes() -> void:
	var stage := await _at_the_editor(_draft())
	var from := stage.fixture.sent.size()
	var fields := _named(stage, "Fields")
	(fields.find_child("Minutes", true, false) as Stepper).more.pressed.emit()
	await stage.frames(2)
	(fields.find_child("Seconds", true, false) as Stepper).committed.emit("30")
	(fields.find_child("Target 1", true, false) as Stepper).committed.emit("90,5")
	(fields.find_child("Cadence 1", true, false) as Stepper).less.pressed.emit()
	(fields.find_child("kind", true, false) as Segmented).chosen.emit("2")
	(fields.find_child("unit", true, false) as Segmented).chosen.emit("1")
	var cue := (fields.find_child("Cue", true, false) as TextField)
	cue.edit.text = "Hold it"
	cue.edit.text_submitted.emit("Hold it")
	(stage.find_text("Duplicate step", fields) as Button).pressed.emit()
	await stage.frames(3)
	var step := func(what: Variant) -> Dictionary: return {"step": {"id": 3, "change": what}}
	equal(_changes(stage, from), [
		step.call({"minutes": 11.0}), step.call({"seconds": 30.0}),
		step.call({"value": {"index": 0, "value": 90.5}}),
		step.call({"cadence": {"index": 0, "rpm": 80.0}}),
		{"step": {"id": 3.0, "change": {"kind": "ramp"}}}, {"step": {"id": 3.0, "change": {"unit": "watts"}}}, step.call({"cue": "Hold it"}),
		{"duplicate": 3.0}], "each sends its change")
	var before := stage.fixture.sent.size()
	(fields.find_child("Seconds", true, false) as Stepper).committed.emit("soon")
	await stage.frames(2)
	equal(stage.fixture.sent.size(), before, "what is no number is not sent")


func test_a_problem_is_said_and_keeps_from_saving() -> void:
	var stage := await _at_the_editor(_draft({}, "problem"))
	var texts := stage.texts()
	for words: String in ["2 things to put right in step 4", "Lasts 0 s, outside 1 s to 6 h.",
			"Asks for 250 % of FTP, above the cap of 200 %.", "Sprint"]:
		check(texts.contains(words), "says " + words)
	check((_named(stage, "Save") as Button).disabled, "Save is not available")


func test_an_edge_of_a_block_is_pulled() -> void:
	var stage := await _at_the_editor(_draft())
	var shape := _shape(stage)
	var at := shape.get_global_rect().position
	var box := shape.place_of(CoreTypes.workout_editor(stage.shell.core).editor.shape.blocks[1])
	var plot := shape.plot()
	var right := Vector2(box.right - 1.0, (box.to + plot.end.y) / 2.0)
	equal(shape.hit(right), {"index": 1, "edge": "length"}, "its right edge")
	equal(shape.hit(Vector2((box.left + box.right) / 2.0, box.to + 1.0)), {"index": 1, "edge": "target"},
		"its top")
	equal(shape.hit(Vector2((box.left + box.right) / 2.0, plot.end.y - 3.0)), {"index": 1, "edge": ""},
		"the block")
	var from := stage.fixture.sent.size()
	await _pull(stage, at + right, at + right + Vector2(plot.size.x / 10.0, 0))
	var sent := _changes(stage, from)
	equal(sent.front(), {"drag_start": {"block": 1, "edge": "length"}}, "taken hold of")
	equal(sent.back(), {"drag_end": {"keep": true}}, "let go")
	check(sent.size() >= 3 and sent[-2].has("drag"), "and where it went")
	if sent.size() >= 3:
		check(absf(sent[-2].drag - (box.right - 1.0 - plot.position.x + plot.size.x / 10.0) / plot.size.x) < 0.01,
			"a tenth of the axis further than the edge: %s" % sent[-2].drag)
	from = stage.fixture.sent.size()
	var top := Vector2((box.left + box.right) / 2.0, box.to)
	await _pull(stage, at + top, at + top - Vector2(0, plot.size.y / 10.0))
	sent = _changes(stage, from)
	equal(sent.front(), {"drag_start": {"block": 1, "edge": "target"}}, "the top")
	if sent.size() >= 3:
		check(absf(sent[-2].drag - (plot.end.y - box.to) / plot.size.y - 0.1) < 0.01, "a tenth higher")


func test_escape_lets_go_of_an_edge_without_keeping_it() -> void:
	var stage := await _at_the_editor(_draft())
	var shape := _shape(stage)
	var at := shape.get_global_rect().position
	var box := shape.place_of(CoreTypes.workout_editor(stage.shell.core).editor.shape.blocks[1])
	var right := at + Vector2(box.right - 1.0, (box.to + shape.plot().end.y) / 2.0)
	var from := stage.fixture.sent.size()
	_mouse(stage, right, true)
	_mouse(stage, right + Vector2(40, 0))
	stage.key(KEY_ESCAPE)
	await stage.frames(2)
	_mouse(stage, right + Vector2(60, 0), false)
	await stage.frames(2)
	equal(_changes(stage, from).back(), {"drag_end": {"keep": false}}, "not kept")
	check(stage.shell.popover == null, "and the page is not left")


func test_a_row_is_carried_by_its_grip() -> void:
	var stage := await _at_the_editor(_draft())
	var list := _list(stage)
	var first := list.row_of(1)
	var last := list.row_of(5)
	var from := stage.fixture.sent.size()
	var grip := last.get_global_rect().position + Vector2(8, 16)
	await _pull(stage, grip, first.get_global_rect().position + Vector2(8, 4))
	equal(_changes(stage, from), [{"carry": {"id": 5, "before": 1, "into": null}}], "before the first")
	# Below the last step of the repeat: indented it goes into it.
	from = stage.fixture.sent.size()
	var inner := list.row_of(4)
	grip = list.row_of(1).get_global_rect().position + Vector2(8, 16)
	await _pull(stage, grip, inner.get_global_rect().position + Vector2(8, inner.size.y - 3))
	equal(_changes(stage, from), [{"carry": {"id": 1, "before": null, "into": 2}}], "into the repeat")
	# A repeat is not carried into itself.
	equal(list.drop_at(Vector2(30, (list.row_of(3).get_parent() as Control).position.y + 2), 2), {}, "not in itself")


func test_the_menu_of_a_row_sends_what_it_offers() -> void:
	var stage := await _at_the_editor(_draft())
	var from := stage.fixture.sent.size()
	(_list(stage).row_of(2).find_child("More", true, false) as Button).pressed.emit()
	await stage.frames(3)
	check(stage.shell.popover != null, "a menu")
	(stage.shell.popover.find_child("ungroup", true, false) as Button).pressed.emit()
	await stage.frames(3)
	equal(_changes(stage, from), [{"ungroup": 2.0}], "sent")
	check(stage.shell.popover == null, "and closed")


func test_delete_removes_the_chosen_step_wherever_the_keyboard_is() -> void:
	var stage := await _at_the_editor(_draft())
	var wanted: Dictionary = {"remove": 3.0}
	for where: String in ["its row", "another row", "nowhere", "Save"]:
		var from := stage.fixture.sent.size()
		match where:
			"its row":
				_list(stage).row_of(3).grab_focus()
			"another row":
				_list(stage).row_of(1).grab_focus()
			"nowhere":
				stage.gui_release_focus()
			"Save":
				(_named(stage, "Save") as Button).grab_focus()
		stage.key(KEY_DELETE)
		await stage.frames(2)
		equal(_changes(stage, from), [wanted], "with the keyboard on " + where)


func test_delete_in_a_field_edits_the_text_and_a_repeat_stays() -> void:
	var stage := await _at_the_editor(_draft())
	var fields: Array = stage.shell.editor_dialog.find_children("*", "LineEdit", true, false).filter(
		func(line: LineEdit) -> bool: return line.is_visible_in_tree())
	check(fields.size() > 2, "text and number fields")
	for line: LineEdit in fields:
		var from := stage.fixture.sent.size()
		line.grab_focus()
		line.edit()
		line.caret_column = 0
		stage.key(KEY_DELETE)
		await stage.frames(2)
		check(not stage.fixture.sent.slice(from).any(func(command: Dictionary) -> bool:
			return command.get("change_workout_draft", {}).get("change", {}).has("remove")),
			"no step removed from %s" % line.name)
	stage = await _at_the_editor(_draft({}, "repeat chosen"))
	var before := stage.fixture.sent.size()
	stage.key(KEY_DELETE)
	await stage.frames(2)
	equal(_changes(stage, before), [], "a repeat is removed from its menu only")


func test_alt_with_an_arrow_moves_a_row() -> void:
	var stage := await _at_the_editor(_draft())
	var from := stage.fixture.sent.size()
	_list(stage).row_of(3).grab_focus()
	for pressed in [true, false]:
		var key := InputEventKey.new()
		key.keycode = KEY_DOWN
		key.alt_pressed = true
		key.pressed = pressed
		stage.push_input(key, true)
	await stage.frames(2)
	equal(_changes(stage, from), [{"nudge": {"id": 3, "down": true}}], "sent")


func test_tab_goes_from_the_name_through_the_rows_to_the_fields() -> void:
	var stage := await _at_the_editor(_draft())
	(_named(stage, "Name") as LineEdit).grab_focus()
	var seen := PackedStringArray()
	for i in 60:
		stage.key(KEY_TAB)
		var focus := stage.gui_get_focus_owner()
		if focus:
			seen.append(str(focus.get_meta("focus_key", "")))
	var order := ["description", "row 1", "row 3", "add Warm-up", "Less: minutes 3", "cue 3", "chosen remove"]
	var at := -1
	for key: String in order:
		var found := seen.find(key)
		check(found > at, "%s comes after what is above it: %s" % [key, seen])
		at = found


func test_leaving_with_changes_asks_once() -> void:
	var stage := await _at_the_editor(_draft({"is_changed": true}))
	stage.shell.go("home")
	await stage.frames(3)
	check(_is_open(stage), "still here")
	check(stage.texts().contains("Discard your changes?"), "asked")
	stage.key(KEY_ESCAPE)
	await stage.frames(3)
	check(stage.shell.popover == null, "Escape keeps editing")
	stage.key(KEY_ESCAPE)
	await stage.frames(3)
	check(stage.shell.popover != null, "Escape again is Cancel")
	var from := stage.fixture.sent.size()
	(stage.shell.popover.find_child("Leave", true, false) as Button).pressed.emit()
	await stage.frames(8)
	equal(stage.fixture.sent.slice(from), [{"close_workout_editor": null}], "let go of")
	check(not _is_open(stage), "and gone")
	equal(stage.shell.screen_name, "workouts", "from where it was opened")


func test_without_changes_the_page_is_left_at_once() -> void:
	var editor := _draft({"is_changed": false})
	editor.cancel.confirm_text = null
	var stage := await _at_the_editor(editor)
	var from := stage.fixture.sent.size()
	stage.shell.go("home")
	await stage.frames(3)
	equal(stage.shell.screen_name, "home", "gone")
	check(not _is_open(stage), "the dialog too")
	equal(stage.fixture.sent.slice(from), [{"close_workout_editor": null}], "and the draft let go of")


func test_save_sends_and_the_page_goes_with_the_draft() -> void:
	var stage := await _at_the_editor(_draft())
	var from := stage.fixture.sent.size()
	(_named(stage, "Save") as Button).pressed.emit()
	await stage.frames(3)
	equal(stage.fixture.sent.slice(from), [{"save_workout_draft": null}], "sent")
	stage.fixture.set_area("workout_editor", {"editor": null})
	await stage.frames(5)
	check(not _is_open(stage), "back to the library")


func _box(stage: Stage) -> Control:
	return _named(stage, "Question")


## The core's page after "Save" on a workout that sessions to come ride.
func _asking() -> Dictionary:
	return _draft({}, "used")


func test_saving_a_used_workout_asks_in_the_cores_words_and_moves_nothing() -> void:
	for window: Vector2i in [Vector2i(1280, 720), Vector2i(1920, 1080), Vector2i(1000, 700)]:
		var editor := _asking()
		var question: Dictionary = editor.question
		var without := editor.duplicate(true)
		without.question = null
		var stage := await _at_the_editor(without, window)
		check(not _box(stage).visible, "%s: nothing asked yet" % window)
		var places := func() -> Array:
			return ["Name", "Cancel", "Save", "Close", "Description", "Facts", "Shape", "Steps",
				"Fields"].map(func(one: String) -> Rect2: return _named(stage, one).get_global_rect())
		var before: Array = places.call()
		stage.fixture.set_area("workout_editor", {"editor": editor})
		await stage.frames(5)
		var box := _box(stage).get_global_rect()
		check(_box(stage).visible, "%s: asked" % window)
		equal(places.call(), before, "%s: nothing moved" % window)
		var save := _named(stage, "Save").get_global_rect()
		check(box.position.y >= save.end.y, "%s: under Save" % window)
		check(absf(box.end.x - _named(stage, "Close").get_global_rect().end.x) <= 1.0,
			"%s: at the row's end" % window)
		check(stage.shell.editor_dialog.panel_rect().encloses(box), "%s: within the dialog" % window)
		for words: String in [question.title_text, question.text, "Save as a copy",
				question.change.label]:
			check(stage.texts().contains(words), "%s: says %s" % [window, words])


func test_the_two_answers_send_the_cores_commands() -> void:
	for answer: String in ["copy", "change"]:
		var editor := _asking()
		var stage := await _at_the_editor(editor)
		var from := stage.fixture.sent.size()
		var button := _named(stage, "Copy" if answer == "copy" else "ChangeThem")
		stage.click(button.get_global_rect().get_center())
		await stage.frames(3)
		var command: Variant = editor.question[answer].command
		equal(stage.fixture.sent.slice(from),
			[command if command is Dictionary else {command: null}], answer)


func test_cancel_escape_the_cross_and_a_click_beside_take_the_box_away() -> void:
	for way: String in ["beside", "cross", "cancel", "escape"]:
		var editor := _asking()
		editor.is_changed = true
		var stage := await _at_the_editor(editor, Vector2i(1920, 1080))
		var from := stage.fixture.sent.size()
		match way:
			"beside":
				stage.click(Vector2(60, 400))
			"cross":
				stage.click(_named(stage, "Close").get_global_rect().get_center())
			"cancel":
				stage.click(_named(stage, "Cancel").get_global_rect().get_center())
			"escape":
				stage.key(KEY_ESCAPE)
		await stage.frames(5)
		equal(_changes(stage, from), ["keep_editing"], way)
		check(_is_open(stage) and stage.shell.popover == null, way + " asks nothing else")


func test_the_keyboard_goes_to_the_box_and_back_to_save() -> void:
	var editor := _asking()
	var without := editor.duplicate(true)
	without.question = null
	var stage := await _at_the_editor(without)
	(_named(stage, "Save") as Button).grab_focus()
	stage.fixture.set_area("workout_editor", {"editor": editor})
	await stage.frames(5)
	equal(stage.gui_get_focus_owner(), _box(stage), "the box has it")
	stage.key(KEY_TAB)
	await stage.frames(2)
	equal(stage.gui_get_focus_owner(), _named(stage, "Copy"), "Tab goes to the answers")
	stage.fixture.set_area("workout_editor", {"editor": without})
	await stage.frames(5)
	check(not _box(stage).visible, "gone")
	equal(stage.gui_get_focus_owner(), _named(stage, "Save"), "back")


func test_a_new_draft_is_empty_and_ready_for_its_name() -> void:
	var stage := await _at_the_editor(_draft({}, "empty"))
	equal(stage.gui_get_focus_owner(), _named(stage, "Name"), "the name has the keyboard")
	for words: String in ["Needs a name and a step", "No steps yet"]:
		check(stage.texts().contains(words), "says " + words)
	for words: String in ["must not be empty", "no steps.", "0 s"]:
		check(not stage.texts().contains(words), "does not say " + words)
	var line := _named(stage, "Refused") as Label
	equal(line.get_theme_color("font_color"), Tokens.c("muted"), "quietly")
	check((_named(stage, "Save") as Button).disabled, "Save is not available")


func test_a_draft_that_waits_is_asked_about_before_it_is_replaced() -> void:
	var stage := await open(Vector2i(1280, 720))
	var pages: Dictionary = JSON.parse_string(
		FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/editor.json"))
	stage.fixture.set_area("library", pages.library.state.library)
	stage.fixture.set_area("workout_editor", {"editor": _draft({"is_changed": true})})
	stage.shell.go("workouts")
	await stage.frames(5)
	var from := stage.fixture.sent.size()
	(stage.shell.screen.find_child("New", true, false) as Button).pressed.emit()
	await stage.frames(3)
	check(stage.texts().contains("Discard your changes?"), "asked")
	equal(stage.fixture.sent.size(), from, "nothing replaced yet")
	(stage.shell.popover.find_child("Stay", true, false) as Button).pressed.emit()
	await stage.frames(5)
	check(_is_open(stage), "back to it")
	equal(stage.fixture.sent.size(), from, "and it is kept")
	stage.fixture.set_area("workout_editor", {"editor": _draft({"is_changed": true})})
	# A ride takes the screen, and the draft waits.
	stage.shell.go("ride")
	await stage.frames(3)
	stage.shell.go("workouts")
	await stage.frames(5)
	from = stage.fixture.sent.size()
	(stage.shell.screen.find_child("New", true, false) as Button).pressed.emit()
	await stage.frames(3)
	(stage.shell.popover.find_child("Leave", true, false) as Button).pressed.emit()
	await stage.frames(5)
	equal(stage.fixture.sent[from], {"open_workout_editor": {"of": "new"}}, "replaced on his word")


func test_every_way_out_passes_the_question() -> void:
	var stage := await _at_the_editor(_draft({"is_changed": true}))
	var ways := {
		"the calendar": func() -> void: stage.press("Calendar"),
		"the workouts": func() -> void: stage.press("Workouts"),
		"the plans": func() -> void: stage.press("Plans"),
		"the settings": func() -> void: stage.press("Settings"),
		"the mark": func() -> void:
			var marks := stage.shell.find_children("*", "Button", true, false).filter(
				func(button: Button) -> bool: return button.accessibility_name == "Home")
			(marks[0] as Button).pressed.emit(),
		"Ride": func() -> void:
			stage.press("Ride")
			await stage.frames(3)
			var menu := stage.shell.popover.find_child("Panel", true, false).find_children("*", "Button", true, false)
			(menu[0] as Button).pressed.emit(),
		"closing the window": func() -> void: stage.shell.request_close(),
	}
	var closed := [false]
	stage.shell.close_wanted.connect(func() -> void: closed[0] = true)
	for way: String in ways:
		await ways[way].call()
		await stage.frames(5)
		check(_is_open(stage), "still here after " + way)
		check(stage.texts().contains("Discard your changes?"), "asked after " + way)
		stage.shell.close_popover()
		await stage.frames(3)
	check(not closed[0], "the window stays")


func test_a_workout_changed_meanwhile_offers_a_copy() -> void:
	var editor := _draft({"overtaken_text": "This workout was changed meanwhile."})
	editor.save.label = "Save as a copy"
	editor.save.command = "save_workout_draft_as_copy"
	var stage := await _at_the_editor(editor)
	check(stage.texts().contains("This workout was changed meanwhile."), "said")
	var from := stage.fixture.sent.size()
	check(stage.press("Save as a copy"), "offered")
	await stage.frames(3)
	equal(stage.fixture.sent.slice(from), [{"save_workout_draft_as_copy": null}], "sent")


func test_a_chosen_repeat_says_how_often() -> void:
	var stage := await _at_the_editor(_draft({}, "repeat chosen"))
	var texts := stage.texts()
	for words: String in ["Repeat", "steps 2 and 3", "Times", "Ungroup", "+ Step"]:
		check(texts.contains(words), "says " + words)
	var from := stage.fixture.sent.size()
	(_named(stage, "Fields").find_child("Times", true, false) as Stepper).more.pressed.emit()
	await stage.frames(2)
	equal(_changes(stage, from), [{"times": {"id": 2, "times": 4}}], "sent")


func test_the_workouts_page_leads_in() -> void:
	var pages: Dictionary = JSON.parse_string(
		FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/editor.json"))
	var library: Dictionary = pages.library.state.library
	var stage := await open(Vector2i(1280, 720))
	stage.fixture.set_area("library", library)
	stage.shell.go("workouts")
	await stage.frames(5)
	var from := stage.fixture.sent.size()
	(stage.shell.screen.find_child("New", true, false) as Button).pressed.emit()
	await stage.frames(5)
	equal(stage.fixture.sent[from], {"open_workout_editor": {"of": "new"}}, "a new one")
	check(_is_open(stage), "in the editor")
	equal(stage.shell.screen_name, "workouts", "over the library")
	stage.shell.close_editor()
	await stage.frames(5)
	var id: String = library.workouts[0].id
	for action: String in ["edit", "duplicate"]:
		(stage.shell.screen.find_child("More", true, false) as Button).pressed.emit()
		await stage.frames(3)
		from = stage.fixture.sent.size()
		(stage.shell.popover.find_child(action, true, false) as Button).pressed.emit()
		await stage.frames(5)
		equal(stage.fixture.sent[from], {"open_workout_editor": {"of": {action: id}}}, action)
		stage.shell.close_editor()
		await stage.frames(5)
	(stage.shell.screen.find_child("More", true, false) as Button).pressed.emit()
	await stage.frames(3)
	(stage.shell.popover.find_child("delete", true, false) as Button).pressed.emit()
	await stage.frames(3)
	check(stage.texts().contains("Delete the workout"), "deleting is asked first")


func test_it_is_a_box_of_its_own_size_over_the_page() -> void:
	for window: Vector2i in [Vector2i(1280, 720), Vector2i(1920, 1080), Vector2i(2560, 1440)]:
		var stage := await _at_the_editor(_draft(), window)
		var panel := stage.shell.editor_dialog.panel_rect()
		equal(panel.size, Vector2(1200, 640), "%s: its size" % window)
		check(absf(panel.get_center().x - window.x / 2.0) <= 1.0, "%s: in the middle" % window)
		var bar := stage.shell.find_children("*", "DeviceStatus", true, false)[0] as Control
		check(stage.shell.editor_dialog.get_global_rect().end.y <= bar.global_position.y + 0.5,
			"%s: the device bar in sight" % window)


func test_in_a_small_window_it_takes_all_the_room() -> void:
	var stage := await _at_the_editor(_draft(), Vector2i(1000, 700))
	var dialog := stage.shell.editor_dialog
	equal(dialog.panel_rect(), Rect2(Vector2.ZERO, dialog.size), "all of it")
	equal(dialog.size.x, 1000.0, "the window's width")


func test_a_click_beside_it_and_the_cross_are_cancel() -> void:
	for way: String in ["beside", "cross", "cancel", "escape"]:
		var stage := await _at_the_editor(_draft({"is_changed": true}), Vector2i(1920, 1080))
		match way:
			"beside":
				stage.click(Vector2(60, 400))
			"cross":
				stage.click(_named(stage, "Close").get_global_rect().get_center())
			"cancel":
				stage.click(_named(stage, "Cancel").get_global_rect().get_center())
			"escape":
				stage.key(KEY_ESCAPE)
		await stage.frames(5)
		check(_is_open(stage) and stage.shell.popover != null, way + " asks")
		check(stage.texts().contains("Discard your changes?"), way + ": the question")


func test_the_keyboard_is_in_the_dialog_and_comes_back_to_it_and_to_the_page() -> void:
	var stage := await open(Vector2i(1280, 720))
	var pages: Dictionary = JSON.parse_string(
		FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/editor.json"))
	stage.fixture.set_area("library", pages.library.state.library)
	stage.shell.go("workouts")
	await stage.frames(5)
	var new_button := stage.shell.screen.find_child("New", true, false) as Button
	new_button.grab_focus()
	stage.fixture.set_area("workout_editor", {"editor": _draft({"is_changed": true})})
	stage.shell.show_editor()
	await stage.frames(6)
	var dialog := stage.shell.editor_dialog
	for i in 40:
		stage.key(KEY_TAB)
		check(dialog.is_ancestor_of(stage.gui_get_focus_owner()), "Tab stays inside")
	stage.key(KEY_R)
	check(stage.shell.popover == null, "no ride menu over it")
	_list(stage).row_of(3).grab_focus()
	stage.key(KEY_DELETE)
	await stage.frames(2)
	equal(stage.fixture.sent.back().get("change_workout_draft", {}).get("change"), {"remove": 3.0},
		"Delete reaches the step")
	dialog.editor.cancel()
	await stage.frames(3)
	(stage.shell.popover.find_child("Stay", true, false) as Button).pressed.emit()
	await stage.frames(5)
	check(dialog.is_ancestor_of(stage.gui_get_focus_owner()), "back in the dialog")
	stage.fixture.set_area("workout_editor", {"editor": null})
	await stage.frames(5)
	check(not _is_open(stage), "gone")
	equal(stage.gui_get_focus_owner(), stage.shell.screen.find_child("New", true, false),
		"the keyboard is where it was")
