extends "res://ui/tests/coach_pane_bench.gd"
## The coach's drawer, tried by a reader who did not write it: what holds.


## Each button that asks the coach, by the page it is on: [page, args, press].
func _ways_in(stage: Stage) -> Array:
	var base := _plan_id(stage, "Base, 8 weeks")
	var week := {"open": {"open_plan": {"id": base}}}
	return [
		["plans", {}, "AskForPlan", ""],
		["plan", week, "Ask", "About my plan “Base, 8 weeks”: "],
		["plan_grid", {"open": base}, "Ask", "About my plan “Base, 8 weeks”: "],
		["settings", {}, "Open the coach", ""],
	]


func test_each_page_s_button_opens_it_in_place_with_its_draft() -> void:
	var stage := await open(Vector2i(1280, 720))
	for way: Array in _ways_in(stage):
		await _drawer(stage, false)
		stage.shell.chat.draft = ""
		await _go(stage, way[0], way[1])
		var page: Screen = stage.shell.screen
		var rect := _page(stage).get_global_rect()
		var button := _named(stage, way[2]) as Button
		if button == null:
			button = stage.find_text(way[2]) as Button
		check(button != null, way[0] + ": its button")
		if button == null:
			continue
		button.pressed.emit()
		await stage.frames(6)
		check(_shown(stage), way[0] + ": the drawer")
		equal(stage.shell.screen_name, way[0], way[0] + ": the page stays")
		check(stage.shell.screen == page, way[0] + ": and is not made anew")
		equal(_page(stage).get_global_rect(), rect, way[0] + ": in the same place")
		equal(_field(stage).text, way[3], way[0] + ": the draft")


func test_the_button_of_an_empty_library_opens_it_in_place() -> void:
	var stage := await open()
	stage.fixture.set_area("library", {"workouts": [], "tags": []})
	await _go(stage, "workouts")
	check(stage.press("Ask your coach"), "the button")
	await stage.frames(6)
	check(_shown(stage), "the drawer")
	equal(stage.shell.screen_name, "workouts", "the page stays")


func test_an_open_pop_up_or_menu_keeps_c_from_the_drawer() -> void:
	var stage := await open()
	await _go(stage, "calendar")
	stage.shell.open_ride_menu(true)
	await stage.frames(4)
	stage.key(KEY_C)
	await stage.frames(4)
	check(not _shown(stage) and stage.shell.popover != null, "the menu stays as it is")


func test_a_pop_up_lies_over_the_drawer_and_escape_closes_it_first() -> void:
	var stage := await open()
	await _go(stage, "calendar")
	await _drawer(stage)
	stage.shell.open_ride_menu(true)
	await stage.frames(4)
	var menu := stage.shell.popover
	check(menu.get_parent().get_index() > _page(stage).get_parent().get_parent().get_index(), "above")
	stage.key(KEY_ESCAPE)
	await stage.frames(4)
	check(stage.shell.popover == null and _shown(stage), "the menu goes, the drawer stays")


func test_c_is_a_letter_in_a_field_of_a_page() -> void:
	var stage := await open()
	var base := _plan_id(stage, "Base, 8 weeks")
	await _go(stage, "plan_grid", {"open": base})
	for name_of: String in ["Search"]:
		var field := _named(stage, name_of) as LineEdit
		check(field != null, "the field " + name_of)
		field.text = ""
		field.grab_focus()
		field.edit()
		await _type(stage, "c")
		check(not _shown(stage), name_of + ": no drawer")
		equal(field.text, "c", name_of + ": the letter")


func test_c_is_a_letter_in_the_drawer_s_field() -> void:
	var stage := await open()
	await _go(stage, "calendar")
	await _drawer(stage)
	await _type(stage, "cc")
	equal(_field(stage).text, "cc", "typed")
	check(_shown(stage), "still open")


func test_a_click_under_the_drawer_presses_nothing_of_the_page() -> void:
	var stage := await open(Vector2i(1280, 720))
	var base := _plan_id(stage, "Base, 8 weeks")
	await _go(stage, "plan_grid", {"open": base})
	var done := _named(stage, "Done") as Button
	var presses := [0]
	done.pressed.connect(func() -> void: presses[0] += 1)
	await _drawer(stage)
	var at := done.get_global_rect().get_center()
	check(_pane(stage).has_point(at), "Done lies under the drawer at this size")
	stage.click(at)
	await stage.frames(4)
	equal(presses[0], 0, "not pressed through it")
	equal(stage.shell.screen_name, "plan_grid", "the grid stays")
	await _drawer(stage, false)
	stage.click(at)
	await stage.frames(6)
	equal(stage.shell.screen_name, "plan", "and pressed once it is closed")


## Changed with the cure of the marked day under the drawer: the drawer is out of
## the way while something is carried, so nothing can be dropped on it, and the
## drop goes to the day that is then seen.
func test_what_is_dropped_where_the_drawer_was_goes_to_the_day_seen_there() -> void:
	var stage := await open(Vector2i(1000, 700), "mockup", "ready", "light")
	await _go(stage, "plan_grid", {"open": _plan_id(stage, "Base, 8 weeks")})
	await _drawer(stage)
	var found := _day_under_the_drawer(stage)
	check(not found.is_empty(), "a day lies under the drawer")
	var sent := stage.fixture.sent.size()
	await _carry_workout(stage, found[1])
	check(stage.gui_is_dragging(), "it is carried")
	check(not _shown(stage), "with the drawer out of the way")
	await _let_go(stage, found[1])
	check(not stage.gui_is_dragging(), "and let go")
	equal(stage.fixture.sent.slice(sent).filter(func(c: Dictionary) -> bool: return c.has("edit_plan")).size(),
		1, "added once, to the day")
	check(_shown(stage), "and the drawer is back")


func test_closed_while_it_works_the_answer_and_one_dot_wait() -> void:
	var stage := await open()
	await _working(stage)
	await _drawer(stage, false)
	await _go(stage, "workouts")
	check(_mark(stage).get_meta("working"), "working, on another page")
	var coach := stage.fixture.chat()
	coach._say({"text": {"conversation": coach.ID, "text": "Fine."}})
	await _end(stage)
	check(not _mark(stage).get_meta("working") and _mark(stage).get_meta("unread"), "unread")
	await _drawer(stage)
	check(stage.texts().contains("Fine."), "the answer")
	check(not _mark(stage).visible, "read")
	await _drawer(stage, false)
	check(not _mark(stage).visible, "and stays read")


func test_a_failure_while_closed_is_marked_and_said_on_opening() -> void:
	for kind: String in ["service", "not_logged_in", "usage_limit"]:
		var stage := await open()
		var coach := stage.fixture.chat()
		await _working(stage)
		await _drawer(stage, false)
		coach._say({"message": {"conversation": coach.ID, "message": coach._message("app", coach.FAILURES[kind])}})
		coach._say({"trouble": coach._failure(kind)})
		await _end(stage, "failed")
		check(_mark(stage).visible and _mark(stage).get_meta("unread"), kind + ": the dot")
		coach.readiness = kind
		await _drawer(stage)
		var said: String = coach.FAILURES[kind]
		check(stage.texts().contains(said.get_slice(".", 0)) or stage.texts().contains("signed in"),
			kind + ": said")


func test_a_proposal_that_comes_while_closed_is_marked() -> void:
	var stage := await open()
	await _drawer(stage)
	await _drawer(stage, false)
	var proposals: Dictionary = stage.fixture.object_of("proposals").duplicate(true)
	var next: Dictionary = proposals.pending[0].duplicate(true)
	next.id = "01a29e96-9b40-7000-8000-00000000f009"
	next.source = "coach"
	proposals.pending.append(next)
	stage.fixture.set_area("proposals", proposals)
	await stage.frames(5)
	check(_mark(stage).visible and _mark(stage).get_meta("unread"), "the dot")


func test_it_hides_for_a_ride_and_a_turn_goes_on_across_it() -> void:
	var stage := await open()
	await _working(stage)
	stage.shell.chat.draft = "After the ride"
	stage.fixture.start_ride(false)
	await stage.frames(8)
	check(not _shown(stage), "hidden")
	check(not "cancel" in stage.fixture.chat().commands, "not stopped")
	stage.key(KEY_C)
	await stage.frames(3)
	check(not _shown(stage), "C does nothing")
	var coach := stage.fixture.chat()
	coach._say({"text": {"conversation": coach.ID, "text": "Said in the ride."}})
	await _end(stage)
	Summary.finish(stage)
	await stage.frames(10)
	check(_shown(stage), "back on the summary")
	check(stage.texts().contains("Said in the ride."), "with the answer")


func test_on_the_unfinished_ride_page_it_opens_and_tells_the_page() -> void:
	var stage := await open()
	stage.fixture.chat().delay = 0.0
	stage.fixture.interrupt()
	await _go(stage, "home")
	equal(stage.shell.screen_name, "recover", "the page")
	stage.key(KEY_C)
	await stage.frames(6)
	check(_shown(stage), "open")
	stage.shell.chat.ask("What now?")
	await stage.frames(3)
	equal(_sends(stage)[-1].at, {"page": "recover"}, "told where")


func test_every_page_is_named_to_the_core_as_it_names_it() -> void:
	var stage := await open()
	stage.fixture.chat().delay = 0.0
	for name_of: String in ["home", "calendar", "plans", "workouts", "settings", "rider", "devices"]:
		await _go(stage, name_of)
		stage.shell.chat.ask("Where?")
		await stage.frames(3)
		equal(_sends(stage)[-1].at, {"page": name_of}, name_of)
	equal(stage.texts().contains("The rider is looking at"), false, "nothing of it is shown")


## Window and zoom: the drawer in the window, the field and Send in it, the end
## of a long conversation in sight.
func test_at_each_size_and_zoom_it_fits_and_shows_the_newest() -> void:
	var long_word := "a".repeat(300)
	var bad := PackedStringArray()
	for window: Vector2i in [Vector2i(1000, 700), Vector2i(1280, 720), Vector2i(1920, 1080), Vector2i(2560, 1440)]:
		for zoom: int in [100, 125, 150, 175]:
			var theme := "light" if zoom in [125, 175] else "dark"
			var stage := await open(window, "mockup", "ready", theme)
			stage.fixture.set_setting("interface.zoom", zoom)
			stage.fixture.chat().delay = 0.0
			await _go(stage, "calendar")
			await _drawer(stage)
			for i in 6:
				stage.shell.chat.ask("%d %s" % [i, long_word])
				await stage.frames(5)
			await stage.frames(5)
			var how := "%s %d" % [window, zoom]
			var pane := _pane(stage)
			var whole := Rect2(Vector2.ZERO, stage.shell.size)
			if not whole.grow(0.5).encloses(pane):
				bad.append(how + ": pane %s in %s" % [pane, whole])
			if pane.size.x > Tokens.COACH_WIDTH + 0.5:
				bad.append(how + ": %s wide" % pane.size.x)
			for control: Control in [_field(stage), stage.shell.coach_panel.find_child("*", false, false)]:
				if not pane.grow(0.5).encloses(control.get_global_rect()):
					bad.append(how + ": %s outside" % control.get_class())
			for button: Button in stage.shell.coach_panel.find_children("*", "Button", true, false):
				if button.text == "→" and not pane.grow(0.5).encloses(button.get_global_rect()):
					bad.append(how + ": Send outside")
			var scroll := stage.shell.coach_panel.find_children("*", "ScrollContainer", true, false)[0] as ScrollContainer
			var bar := scroll.get_v_scroll_bar()
			if bar.max_value - bar.page - bar.value > 2.0:
				bad.append(how + ": not at the newest, %s short" % (bar.max_value - bar.page - bar.value))
			await _picture(stage, "size-%dx%d-%d-%s" % [window.x, window.y, zoom, theme])
	equal(bad, PackedStringArray(), "sizes")


func test_a_long_proposal_and_the_waiting_line_stay_in_the_drawer() -> void:
	var stage := await open(Vector2i(1000, 700))
	var coach := stage.fixture.chat()
	coach.delay = 0.0
	var long := "Sweet spot with a very long name indeed ".repeat(6)
	var proposals: Dictionary = stage.fixture.object_of("proposals").duplicate(true)
	var changed := 0
	for one: Dictionary in proposals.pending:
		one.reason = long
		for line: Dictionary in one.get("lines", []):
			line.text = long + "x".repeat(200)
			changed += 1
	check(changed > 0, "there are lines to make long")
	stage.fixture.set_area("proposals", proposals)
	await _working(stage)
	coach._say({"tool": {"conversation": coach.ID, "call": "c", "tool": "propose", "state": "waiting",
		"text": "Proposing a change", "waiting_text": "Waiting for your answer"}})
	await stage.frames(8)
	check(stage.texts().contains("very long name"), "the long proposal is drawn")
	var pane := _pane(stage)
	check(pane.size.x <= Tokens.COACH_WIDTH + 0.5, "as wide as ever: %s" % pane.size.x)
	check(pane.end.x <= stage.shell.size.x + 0.5, "in the window: %s" % pane)
	await _picture(stage, "long-proposal")


func _connections(stage: Stage) -> Array:
	return [stage.shell.chat.changed.get_connections().size(), stage.core.changed.get_connections().size(),
		stage.core.event.get_connections().size(), stage.shell.coach_panel.visibility_changed.get_connections().size()]


func test_opening_closing_and_changing_page_fifty_times_grows_nothing() -> void:
	var stage := await open()
	stage.fixture.chat().delay = 0.0
	await _go(stage, "calendar")
	await _drawer(stage)
	stage.shell.chat.ask("How was my week?")
	await stage.frames(6)
	var nodes := stage.shell.find_children("*", "Node", true, false).size()
	var listening := _connections(stage)
	for i in 50:
		stage.shell.toggle_coach(false)
		await stage.frames(2)
		stage.shell.toggle_coach(true)
		await stage.frames(2)
	equal(stage.shell.find_children("*", "Node", true, false).size(), nodes, "nodes after opening")
	equal(_connections(stage), listening, "who listens after opening")
	for i in 50:
		stage.shell.go("workouts" if i % 2 == 0 else "calendar")
		await stage.frames(3)
	await stage.frames(6)
	equal(stage.shell.find_children("*", "Node", true, false).size(), nodes, "nodes after the pages")
	equal(_connections(stage), listening, "who listens after the pages")


func test_it_opens_over_the_page_before_a_ride_which_stays() -> void:
	var stage := await open(Vector2i(1280, 720))
	stage.fixture.chat().delay = 0.0
	await _go(stage, "start")
	var page: Screen = stage.shell.screen
	var rect := _page(stage).get_global_rect()
	_coach_button(stage).pressed.emit()
	await stage.frames(6)
	check(_shown(stage), "open")
	check(stage.shell.screen == page, "the page is not made anew")
	equal(_page(stage).get_global_rect(), rect, "in its place")
	stage.shell.chat.ask("About this?")
	await stage.frames(3)
	equal(_sends(stage)[-1].at, {"page": "start"}, "told where")


## The editor is a dialog over its page: the drawer stays open under it, and is
## there again as the editor goes.
func test_the_editor_opens_over_the_drawer_which_stays() -> void:
	var stage := await open(Vector2i(1280, 720))
	var pages: Dictionary = JSON.parse_string(
		FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/editor.json"))
	await _go(stage, "workouts")
	await _drawer(stage)
	var page: Screen = stage.shell.screen
	stage.fixture.set_area("workout_editor", pages["sweet spot"].state.workout_editor)
	stage.shell.show_editor()
	await stage.frames(8)
	check(stage.shell.screen == page and _shown(stage), "both as they were")
	check(stage.shell.editor_dialog.is_ancestor_of(_owner(stage)), "the keyboard is the editor's")
	stage.shell.close_editor()
	await stage.frames(8)
	check(_shown(stage), "the drawer is there")