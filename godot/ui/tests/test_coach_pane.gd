extends TestCase
## The coach's drawer: one of it, over the right edge of whichever page is shown.

const PAGES := ["home", "calendar", "plans", "workouts", "settings", "rider", "devices"]


func _field(stage: Stage) -> GrowingField:
	for node: TextEdit in stage.shell.coach_panel.find_children("*", "TextEdit", true, false):
		if str(node.get_meta("focus_key", "")) == "coach message" and node.is_visible_in_tree():
			return node
	return null


func _button(stage: Stage) -> Button:
	for node: Button in stage.shell.find_children("*", "Button", true, false):
		if str(node.get_meta("focus_key", "")) == "coach" and node.is_visible_in_tree():
			return node
	return null


func _press_button(stage: Stage) -> void:
	_button(stage).pressed.emit()
	await stage.frames(5)


func _sends(stage: Stage) -> Array:
	return stage.fixture.chat().commands.filter(
		func(c: Variant) -> bool: return c is Dictionary and c.has("send")).map(
		func(c: Dictionary) -> Dictionary: return c.send)


func _page(stage: Stage) -> Control:
	return stage.shell.screen.get_parent()


func test_the_top_bar_opens_it_over_every_page_whose_place_stays() -> void:
	var stage := await open(Vector2i(1440, 900))
	for name: String in PAGES:
		stage.shell.go(name)
		await stage.frames(4)
		var whole := _page(stage).get_global_rect()
		var wide := _button(stage).size.x
		check(_field(stage) == null, name + ": closed at first")
		equal(_button(stage).theme_type_variation, &"", name + ": not pressed")
		check(_button(stage).get_global_rect().end.x
			<= stage.find_text("Ride").get_global_rect().position.x, name + ": at the left of Ride")
		await _press_button(stage)
		equal(stage.shell.screen_name, name, name + ": the page stays")
		equal(_button(stage).theme_type_variation, &"CoachOpen", name + ": pressed")
		equal(_button(stage).size.x, wide, name + ": as wide")
		check(_field(stage) != null, name + ": the drawer")
		var pane := stage.shell.coach_panel.get_global_rect()
		equal(_page(stage).get_global_rect(), whole, name + ": the page's place is the same")
		equal([pane.end.x, pane.position.y, pane.end.y, pane.size.x],
			[whole.end.x, whole.position.y, whole.end.y, float(Tokens.COACH_WIDTH)],
			name + ": at the right edge, between the bars")
		await _press_button(stage)
		check(_field(stage) == null, name + ": closed again")
		equal(_page(stage).get_global_rect(), whole, name + ": the same still")


func test_it_stays_open_with_its_draft_and_place_from_page_to_page() -> void:
	var stage := await open()
	stage.fixture.chat().delay = 0.0
	stage.shell.ask_coach()
	await stage.frames(5)
	var panel := stage.shell.coach_panel
	for i in 8:
		stage.shell.chat.ask("Question %d" % i)
		await stage.frames(3)
	stage.shell.chat.draft = "Half a question"
	_field(stage).text = "Half a question"
	var scroll := panel.find_children("*", "ScrollContainer", true, false)[0] as ScrollContainer
	scroll.scroll_vertical = 40
	await stage.frames(2)
	for name: String in PAGES:
		stage.shell.go(name)
		await stage.frames(4)
		check(stage.shell.coach_panel == panel and _field(stage) != null, name + ": the same pane")
		equal(_field(stage).text, "Half a question", name + ": the draft")
		equal(scroll.scroll_vertical, 40, name + ": where it was scrolled to")


func test_c_opens_it_and_escape_closes_it_from_inside_only() -> void:
	var stage := await open()
	stage.shell.go("calendar")
	await stage.frames(4)
	stage.key(KEY_C)
	await stage.frames(5)
	check(_field(stage) != null and _field(stage).has_focus(), "open, ready to type")
	stage.key(KEY_ESCAPE)
	await stage.frames(4)
	check(_field(stage) == null, "closed")
	equal(stage.shell.screen_name, "calendar", "the page is not left")
	stage.shell.toggle_coach(true)
	await stage.frames(4)
	_field(stage).release_focus()
	stage.key(KEY_ESCAPE)
	await stage.frames(4)
	equal(stage.shell.screen_name, "calendar", "from the page, Escape is the page's, which stays")
	check(_field(stage) != null, "and the drawer stays")


func test_a_click_on_the_page_leaves_it_open() -> void:
	var stage := await open()
	stage.shell.go("calendar")
	await stage.frames(4)
	stage.shell.toggle_coach(true)
	await stage.frames(4)
	stage.click(_page(stage).get_global_rect().position + Vector2(8, 8))
	await stage.frames(4)
	check(_field(stage) != null and stage.shell.popover == null, "open, and nothing dimmed")


func test_closing_does_not_stop_the_coach_and_the_button_says_how_it_stands() -> void:
	var stage := await open()
	# Without the change that waits in the mock-up, which keeps the dot.
	var proposals: Dictionary = stage.fixture.object_of("proposals").duplicate(true)
	proposals.pending = []
	stage.fixture.set_area("proposals", proposals)
	var coach := stage.fixture.chat()
	coach.delay = 0.0
	coach.script_name = "quiet"
	stage.shell.ask_coach()
	await stage.frames(4)
	var wide := _button(stage).size.x
	stage.shell.chat.ask("How was my week?")
	await stage.frames(3)
	await _press_button(stage)
	check(not "cancel" in coach.commands, "not stopped")
	var mark := _button(stage).get_node("Mark") as Control
	check(mark.visible and mark.get_meta("working"), "working")
	equal(_button(stage).size.x, wide, "as wide while working")
	coach._say({"text": {"conversation": coach.ID, "text": "A steady week."}})
	coach._say({"turn_ended": {"conversation": coach.ID, "outcome": "answered", "usage": null}})
	await stage.frames(3)
	check(mark.visible and mark.get_meta("unread") and not mark.get_meta("working"), "unread")
	equal(_button(stage).size.x, wide, "as wide with the dot")
	await _press_button(stage)
	check(stage.texts().contains("A steady week."), "the answer is there")
	check(not (_button(stage).get_node("Mark") as Control).visible, "and read")


func test_the_dots_move_only_while_a_turn_runs_and_nothing_else_does() -> void:
	var stage := await open()
	TopBar.held_phase = -1.0
	var coach := stage.fixture.chat()
	coach.delay = 0.0
	coach.script_name = "quiet"
	stage.shell.ask_coach()
	await stage.frames(4)
	var bar := stage.shell.get(&"_top_bar") as TopBar
	check(not bar.is_processing(), "still before")
	var rect := _button(stage).get_global_rect()
	stage.shell.chat.ask("How was my week?")
	await stage.frames(3)
	bar = stage.shell.get(&"_top_bar") as TopBar
	check(bar.is_processing(), "moving while the turn runs")
	var until := Time.get_ticks_msec() + int(Tokens.WAVE_S * 1000.0) + 100
	var seen := {}
	while Time.get_ticks_msec() < until:
		await stage.frames(1)
		seen[_button(stage).get_global_rect()] = true
	equal(seen.keys(), [rect], "the button stays as it is through a whole wave")
	equal(_button(stage).alignment, HORIZONTAL_ALIGNMENT_CENTER, "its word in the middle")
	var at := bar.badge()
	check(at.y < 6.0 and at.x > rect.size.x - 10.0, "the mark is at the top right corner, on the outline: %s in %s" % [at, rect.size])
	coach._say({"turn_ended": {"conversation": coach.ID, "outcome": "answered", "usage": null}})
	await stage.frames(3)
	check(not (stage.shell.get(&"_top_bar") as TopBar).is_processing(), "still after")
	check(TopBar.lift(0, 0.2) > TopBar.lift(2, 0.2), "a wave from the left")


func test_it_slides_in_and_out() -> void:
	var stage := await open()
	stage.shell.set_slide(0.1)
	stage.shell.toggle_coach(true)
	await stage.frames(1)
	var panel := stage.shell.coach_panel
	await get_tree().create_timer(0.3).timeout
	equal(panel.get_global_rect().end.x, stage.shell.size.x, "in")
	stage.shell.toggle_coach(false)
	await get_tree().create_timer(0.3).timeout
	check(not panel.visible, "out")


func test_typing_at_the_home_page_s_field_goes_on_in_the_pane() -> void:
	var stage := await open()
	var ask := stage.find_text("Ask your coach…") as Button
	ask.grab_focus()
	for letter in ["r", "c"]:
		var event := InputEventKey.new()
		event.keycode = letter.to_upper().unicode_at(0) as Key
		event.unicode = letter.unicode_at(0)
		event.pressed = true
		stage.push_input(event, true)
		await stage.frames(4)
		if letter == "r":
			check(stage.shell.popover == null, "no menu of rides")
			equal(_field(stage).text, "r", "the letter is there")


func test_a_message_says_which_page_it_was_sent_from() -> void:
	var stage := await open()
	stage.fixture.chat().delay = 0.0
	stage.shell.go("calendar")
	await stage.frames(4)
	stage.shell.ask_coach()
	await stage.frames(4)
	stage.shell.chat.ask("How was my week?")
	await stage.frames(3)
	stage.shell.go("workouts")
	await stage.frames(4)
	stage.shell.chat.ask("And these?")
	await stage.frames(3)
	equal(_sends(stage), [{"text": "How was my week?", "at": {"page": "calendar"}},
		{"text": "And these?", "at": {"page": "workouts"}}], "the page of each")


func test_a_ride_asked_about_from_its_pop_up_is_told_once() -> void:
	var stage := await open()
	stage.fixture.chat().delay = 0.0
	stage.shell.go("calendar")
	await stage.frames(4)
	stage.shell.ask_coach({"page": "ride", "id": "abc"})
	await stage.frames(4)
	stage.shell.chat.ask("About my ride: how was it?")
	await stage.frames(3)
	stage.shell.chat.ask("And now?")
	await stage.frames(3)
	# The core pins what was asked about; the interface says where the rider is.
	equal(stage.fixture.chat().commands.filter(
		func(c: Variant) -> bool: return c is Dictionary and c.has("ask_about")),
		[{"ask_about": {"subject": {"page": "ride", "id": "abc"}}}], "asked about once")
	equal(_sends(stage).map(func(s: Dictionary) -> Dictionary: return s.at),
		[{"page": "calendar"}, {"page": "calendar"}], "the page")


func test_in_a_narrow_window_it_stays_inside() -> void:
	for case in [[Vector2i(1100, 700), 100], [Vector2i(1280, 720), 175], [Vector2i(800, 600), 175]]:
		var stage := await open(case[0])
		stage.fixture.set_setting("interface.zoom", case[1])
		await stage.frames(6)
		stage.shell.go("calendar")
		await stage.frames(4)
		var whole := _page(stage).get_global_rect()
		stage.shell.toggle_coach(true)
		await stage.frames(5)
		var how := "%s at %d %%" % [case[0], case[1]]
		equal(_page(stage).get_global_rect(), whole, how + ": the page's place is the same")
		var pane := stage.shell.coach_panel.get_global_rect()
		check(pane.end.x <= stage.shell.size.x and pane.position.x >= 0.0, how + ": in the window: %s" % pane)
		close()


func test_it_gives_way_to_a_ride_and_comes_back() -> void:
	var stage := await open()
	stage.shell.toggle_coach(true)
	await stage.frames(5)
	stage.fixture.start_ride(false)
	await stage.frames(8)
	equal(stage.shell.screen_name, "ride", "riding")
	check(_field(stage) == null and _button(stage) == null, "neither the pane nor its button")
	stage.key(KEY_C)
	await stage.frames(3)
	check(stage.shell.coach_open and _field(stage) == null, "C does nothing there")


## What is seen of a control: its own rectangle and what its look, at rest and
## with the keyboard, reaches beyond it.
func _seen(control: Control) -> Rect2:
	var seen := control.get_global_rect()
	for state in ["normal", "focus"]:
		var box := control.get_theme_stylebox(state) as StyleBoxFlat
		# A button's ring is for the keyboard alone, around it.
		if box == null or state == "focus" and control is Button:
			continue
		seen = seen.merge(control.get_global_rect().grow_individual(box.expand_margin_left,
			box.expand_margin_top, box.expand_margin_right, box.expand_margin_bottom))
	return seen


func _are_level(field: Control, button: Control, how: String) -> void:
	equal([_seen(field).position.y, _seen(field).size.y], [_seen(button).position.y, _seen(button).size.y],
		how + ": top and height")


func test_a_field_and_its_button_are_level() -> void:
	for look: String in ["dark", "light"]:
		for zoom: int in [Tokens.ZOOM_RANGE.x, 100, 150, Tokens.ZOOM_RANGE.y]:
			var stage := await open(Vector2i(1440, 900), "mockup", "ready", look)
			stage.fixture.set_setting("interface.zoom", zoom)
			await stage.frames(4)
			stage.shell.ask_coach()
			await stage.frames(10)
			var how := "%s at %d %%" % [look, zoom]
			var field := _field(stage)
			check(field.has_focus(), how + ": the field has the keyboard")
			_are_level(field, field.get_parent().get_child(1), how)
			var answer: Array = stage.shell.coach_panel.find_children("*", "Button", true, false).filter(
				func(node: Node) -> bool: return (node as Button).text == "Answer…")
			check(not answer.is_empty(), how + ": a proposal to answer")
			if not answer.is_empty():
				(answer[0] as Button).pressed.emit()
				await stage.frames(10)
				var given: Array = stage.shell.coach_panel.find_children("*", "TextEdit", true, false).filter(
					func(node: Node) -> bool: return node.has_meta("answer_of"))
				check(given.size() == 1, how + ": its field")
				if given.size() == 1:
					_are_level(given[0], given[0].get_parent().get_child(1), how + ", the answer")
			close()


## Passing messages stay readable: the drawer ends above the bar they are said in.
func test_the_drawer_leaves_the_bar_s_messages_readable() -> void:
	for window: Vector2i in [Vector2i(1280, 720), Vector2i(2560, 1440)]:
		var stage := await open(window)
		stage.shell.go("calendar")
		await stage.frames(3)
		stage.shell.toggle_coach(true)
		stage.core.failed.emit("The ride could not be sent.")
		stage.shell.call("_say_moved", {"text": "Endurance moved to Saturday",
			"undo": {"label": "Undo", "command": "undo_move"}})
		await stage.frames(8)
		var message := stage.shell.status.message
		var pane := stage.shell.coach_panel.get_global_rect()
		check(message.is_visible_in_tree(), "said")
		check(pane.end.y <= stage.shell.status.get_global_rect().position.y + 0.5, "above the bar")
		check(message.get_global_rect().position.y >= pane.end.y - 0.5, "nothing over it")
		# The first of the two; the other is counted.
		check(stage.texts().contains("could not be sent"), "readable")
		for button: Button in message.find_children("*", "Button", true, false):
			if button.text == "×":
				button.pressed.emit()
		await stage.frames(5)
		check(stage.press("Undo"), "the move's Undo can be pressed")
		await stage.frames(3)
		check(stage.fixture.sent.any(func(command: Dictionary) -> bool: return command.has("undo_move")),
			"and undoes")


func test_the_editor_stands_over_it_and_takes_c_and_escape() -> void:
	var stage := await open()
	var pages: Dictionary = JSON.parse_string(
		FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/editor.json"))
	var editor: Dictionary = pages["sweet spot"].state.workout_editor.editor
	editor.is_changed = true
	editor.cancel.confirm_text = "Discard your changes?"
	stage.fixture.set_area("workout_editor", {"editor": editor})
	stage.shell.go("workouts")
	await stage.frames(3)
	stage.shell.toggle_coach(true)
	await stage.frames(5)
	stage.shell.show_editor()
	await stage.frames(8)
	var dialog := stage.shell.editor_dialog
	check(dialog.is_ancestor_of(stage.gui_get_focus_owner()), "the keyboard is the editor's")
	stage.key(KEY_C)
	await stage.frames(3)
	check(stage.shell.coach_open, "C does not reach under it")
	var name_field := dialog.find_child("Name", true, false) as LineEdit
	name_field.grab_focus()
	name_field.edit()
	stage.key(KEY_C)
	await stage.frames(3)
	check(stage.shell.coach_open, "nor from a field")
	stage.key(KEY_ESCAPE)
	await stage.frames(3)
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	check(stage.shell.popover != null and stage.shell.coach_open, "Escape asks to leave first")
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	check(stage.shell.popover == null and stage.shell.editor_dialog != null and stage.shell.coach_open,
		"then closes the question")


func test_c_typed_in_a_question_s_field_is_a_letter() -> void:
	var stage := await open()
	stage.shell.go("plans")
	await stage.frames(5)
	check(stage.press("New plan"), "New plan")
	await stage.frames(6)
	var field := stage.shell.popover.find_child("PlanName", true, false) as LineEdit
	field.grab_focus()
	field.edit()
	stage.key(KEY_C)
	await stage.frames(3)
	check(not stage.shell.coach_open, "the drawer stays shut")
