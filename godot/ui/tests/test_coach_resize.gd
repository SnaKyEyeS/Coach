extends "res://ui/tests/coach_pane_bench.gd"
## The coach's drawer is made wider and narrower by its left edge.

const NARROW := float(Tokens.COACH_WIDTH)
const SAID := "Could you move Saturday's long ride to Sunday and keep Friday easy, as the legs are heavy?"


func _drawer_at(window := Vector2i(1440, 900), page := "calendar", look := "dark") -> Stage:
	var stage := await open(window, "mockup", "ready", look)
	stage.fixture.chat().delay = 0.0
	stage.fixture.chat().script_name = "quiet"
	stage.shell.go(page)
	await stage.frames(5)
	stage.shell.toggle_coach(true)
	await stage.frames(8)
	return stage


func _pane(stage: Stage) -> Rect2:
	return stage.shell.coach_panel.get_global_rect()


func _grip(stage: Stage) -> EdgeGrip:
	return stage.shell.find_child("Grip", true, false) as EdgeGrip


## The pointer takes the edge and lets go of it at `x`.
func _pull(stage: Stage, x: float) -> void:
	var from := middle_of(_grip(stage))
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	pointer(stage, from)
	pointer(stage, from, true)
	pointer(stage, Vector2(x, from.y))
	await stage.frames(3)
	await let_go(stage, Vector2(x, from.y))


func _widest(stage: Stage) -> float:
	return floorf(float(stage.size_2d_override.x) * CoachSide.WIDEST)


func test_dragging_the_edge_changes_the_width_and_the_right_edge_stays() -> void:
	var stage := await _drawer_at()
	var right := _pane(stage).end.x
	equal(_pane(stage).size.x, NARROW, "as before by default")
	await _pull(stage, right - 600.0)
	equal([_pane(stage).size.x, _pane(stage).end.x], [600.0, right], "wider")
	await _pull(stage, right - 450.0)
	equal([_pane(stage).size.x, _pane(stage).end.x], [450.0, right], "narrower again")
	equal(_grip(stage).get_global_rect().get_center().x, _pane(stage).position.x, "the grip on its line")


func test_the_width_follows_while_it_is_held() -> void:
	var stage := await _drawer_at()
	var from := middle_of(_grip(stage))
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	pointer(stage, from)
	check(_grip(stage).is_lit(), "lit under the pointer")
	equal(_grip(stage).mouse_default_cursor_shape, Control.CURSOR_HSIZE, "which is for resizing")
	pointer(stage, from, true)
	pointer(stage, Vector2(from.x - 200.0, from.y))
	await stage.frames(3)
	equal(_pane(stage).size.x, NARROW + 200.0, "live")
	check(_grip(stage).is_lit() and _pane(stage).has_area(), "lit, and the drawer has not stepped aside")
	check(stage.shell.coach_panel.visible and not stage.gui_is_dragging(), "nothing is carried")
	await let_go(stage, Vector2(from.x - 200.0, from.y))
	pointer(stage, Vector2(40, from.y))
	await stage.frames(3)
	check(not _grip(stage).is_lit(), "unlit once away")
	equal(_pane(stage).size.x, NARROW + 200.0, "and it stays")


func test_it_has_a_least_and_a_most() -> void:
	var stage := await _drawer_at()
	await _pull(stage, 5000.0)
	equal(_pane(stage).size.x, NARROW, "never narrower")
	await _pull(stage, 0.0)
	equal(_pane(stage).size.x, _widest(stage), "two thirds of the window at most")


func test_a_double_click_gives_the_width_it_had() -> void:
	var stage := await _drawer_at()
	await _pull(stage, 500.0)
	var at := middle_of(_grip(stage))
	for double: bool in [false, true]:
		for pressed: bool in [true, false]:
			var event := InputEventMouseButton.new()
			event.button_index = MOUSE_BUTTON_LEFT
			event.pressed = pressed
			event.double_click = double and pressed
			event.position = at
			event.global_position = at
			stage.push_input(event, true)
	await stage.frames(5)
	equal(_pane(stage).size.x, NARROW, "back")
	pointer(stage, at - Vector2(100, 0))
	await stage.frames(3)
	equal(_pane(stage).size.x, NARROW, "and not held any more")


func test_a_click_on_the_edge_changes_nothing() -> void:
	var stage := await _drawer_at()
	await _pull(stage, 500.0)
	var wide := _pane(stage).size.x
	stage.set_window(Vector2i(800, 900))
	await stage.frames(8)
	stage.click(middle_of(_grip(stage)))
	stage.set_window(Vector2i(1440, 900))
	await stage.frames(8)
	equal(_pane(stage).size.x, wide, "the width that was chosen")


func test_a_smaller_window_holds_it_and_room_gives_the_width_back() -> void:
	var stage := await _drawer_at()
	await _pull(stage, 500.0)
	equal(_pane(stage).size.x, 940.0, "as dragged")
	stage.set_window(Vector2i(900, 900))
	await stage.frames(8)
	equal(_pane(stage).size.x, 600.0, "held to two thirds")
	equal(_pane(stage).end.x, 900.0, "at the window's edge")
	stage.set_window(Vector2i(500, 900))
	await stage.frames(8)
	check(_pane(stage).size.x <= NARROW and _pane(stage).position.x >= 0.0, "inside a tiny one: %s" % _pane(stage))
	stage.set_window(Vector2i(1440, 900))
	await stage.frames(8)
	equal(_pane(stage).size.x, 940.0, "given back")


func test_it_is_as_wide_after_it_was_closed() -> void:
	var stage := await _drawer_at()
	await _pull(stage, 700.0)
	stage.shell.toggle_coach(false)
	await stage.frames(5)
	check(not _grip(stage).visible, "no edge without a drawer")
	stage.shell.go("plans")
	stage.shell.toggle_coach(true)
	await stage.frames(8)
	equal(_pane(stage).size.x, 740.0, "as left")


func _rects(node: Node, into: Array) -> Array:
	if node is Control and (node as Control).is_visible_in_tree():
		into.append((node as Control).get_global_rect())
	for child in node.get_children():
		_rects(child, into)
	return into


func test_the_page_under_it_does_not_change() -> void:
	for page: String in ["home", "calendar", "plans", "workouts", "settings"]:
		var stage := await _drawer_at(Vector2i(1440, 900), page)
		var before := _rects(stage.shell.screen, [])
		await _pull(stage, 0.0)
		equal(_rects(stage.shell.screen, []), before, page)


func test_a_session_is_not_carried_from_the_edge() -> void:
	var stage := await _drawer_at(Vector2i(1440, 900), "calendar")
	var before := stage.fixture.sent.size()
	var from := middle_of(_grip(stage))
	await carry(stage, _grip(stage), from + Vector2(-300, 120))
	check(not stage.gui_is_dragging() and stage.shell.coach_panel.visible, "nothing carried")
	await let_go(stage, from + Vector2(-300, 120))
	var sent: Array = stage.fixture.sent.slice(before).map(func(c: Dictionary) -> String: return c.keys()[0])
	equal(sent, ["set_setting"], "the width alone: no session moved")


func _talk(stage: Stage) -> void:
	stage.fixture.chat().script_name = "answer"
	stage.shell.chat.ask(SAID)
	await stage.frames(12)


func test_what_is_inside_follows_the_width() -> void:
	var stage := await _drawer_at()
	await _talk(stage)
	var field := _field(stage)
	field.insert_text_at_caret("and then the long ride on the flat road by the river, not the hills, if it is dry")
	await stage.frames(8)
	var bubble := (stage.find_text(SAID) as Label)
	var narrow := [field.size.x, field.shown_lines(), field.size.y, bubble.size.x, bubble.get_line_count()]
	await _pull(stage, _pane(stage).end.x - 900.0)
	await stage.frames(8)
	bubble = stage.find_text(SAID) as Label
	check(field.size.x > narrow[0], "the field is wider")
	check(field.shown_lines() < narrow[1] and field.size.y < narrow[2], "on fewer lines: %d" % field.shown_lines())
	equal(field.size.y, float(Tokens.TARGET_LARGE + (field.shown_lines() - 1) * field.get_line_height()), "as high")
	check(bubble.size.x > narrow[3] and bubble.get_line_count() < narrow[4], "the message too")
	await _pull(stage, _pane(stage).end.x - NARROW)
	await stage.frames(8)
	bubble = stage.find_text(SAID) as Label
	equal(_pane(stage).size.x, NARROW, "and narrow again")
	equal([field.size.x, field.shown_lines(), field.size.y, bubble.size.x, bubble.get_line_count()], narrow,
		"everything as before")
	for view: String in ["earlier", "notes", "talk"]:
		stage.shell.coach_panel.show_view(view)
		await _pull(stage, 400.0)
		await _pull(stage, _pane(stage).end.x - NARROW)
		equal(_pane(stage).size.x, NARROW, view + ": can be made narrow again")


func test_no_text_is_selected_by_dragging_the_edge() -> void:
	var stage := await _drawer_at()
	await _talk(stage)
	await _pull(stage, 300.0)
	for answer: RichTextLabel in stage.shell.coach_panel.find_children("*", "RichTextLabel", true, false):
		equal(answer.get_selected_text(), "", "no selection")
	check(stage.shell.coach_panel.find_children("*", "RichTextLabel", true, false).size() > 0, "an answer is there")


func _commands(stage: Stage) -> Array:
	return stage.fixture.sent.filter(func(command: Dictionary) -> bool:
		var body: Variant = command.values()[0] if command.size() == 1 else null
		return body is Dictionary and body.get("key") == CoachSide.SETTING)


func _kept(stage: Stage) -> int:
	return int(stage.shell.setting(CoachSide.SETTING, -1))


func test_the_width_at_start_is_the_core_s() -> void:
	var fixture := Stage.Fixture.new("mockup", "ready")
	fixture.set_setting(CoachSide.SETTING, 612)
	var stage := Stage.new(Vector2i(1440, 900), "mockup", "ready", "dark", fixture)
	add_child(stage)
	await stage.frames(6)
	stage.shell.toggle_coach(true)
	await stage.frames(8)
	equal(_pane(stage).size.x, 612.0, "as kept")
	equal(fixture.sent.filter(func(c: Dictionary) -> bool: return c.has("set_setting")), [], "nothing written")
	remove_child(stage)
	stage.queue_free()


func test_a_width_the_core_says_later_is_taken() -> void:
	var stage := await _drawer_at()
	equal([_kept(stage), _pane(stage).size.x], [0, NARROW], "none chosen")
	stage.fixture.set_setting(CoachSide.SETTING, 500)
	await stage.frames(5)
	equal(_pane(stage).size.x, 500.0, "as said")


func test_a_drag_s_end_sends_the_width_once_and_nothing_before() -> void:
	var stage := await _drawer_at()
	var from := middle_of(_grip(stage))
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	pointer(stage, from)
	pointer(stage, from, true)
	for x: float in [from.x - 40.0, from.x - 90.0, from.x - 200.0]:
		pointer(stage, Vector2(x, from.y))
		await stage.frames(3)
	equal(_commands(stage), [], "nothing while it is held")
	await let_go(stage, Vector2(from.x - 200.0, from.y))
	equal(_commands(stage), [{"set_setting": {"key": CoachSide.SETTING, "value": int(NARROW) + 200}}], "once")
	equal(_kept(stage), int(NARROW) + 200, "kept")
	stage.click(middle_of(_grip(stage)))
	await stage.frames(5)
	equal(_commands(stage).size(), 1, "a click sends nothing")


func test_a_drawer_closed_under_the_hand_still_tells_its_width() -> void:
	var stage := await _drawer_at()
	var from := middle_of(_grip(stage))
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	pointer(stage, from)
	pointer(stage, from, true)
	pointer(stage, from - Vector2(100, 0))
	await stage.frames(3)
	stage.shell.toggle_coach(false)
	await stage.frames(5)
	equal(_commands(stage), [{"set_setting": {"key": CoachSide.SETTING, "value": int(NARROW) + 100}}], "told")


func test_a_double_click_gives_the_default_back_to_the_core() -> void:
	var stage := await _drawer_at()
	await _pull(stage, 500.0)
	var at := middle_of(_grip(stage))
	for pressed: bool in [true, false]:
		var event := InputEventMouseButton.new()
		event.button_index = MOUSE_BUTTON_LEFT
		event.pressed = pressed
		event.double_click = pressed
		event.position = at
		event.global_position = at
		stage.push_input(event, true)
	await stage.frames(5)
	equal(_commands(stage).back(), {"reset_setting": {"key": CoachSide.SETTING}}, "reset")
	equal(_commands(stage).size(), 2, "and no width with it")
	equal([_kept(stage), _pane(stage).size.x], [0, NARROW], "none chosen again")


func test_a_kept_width_the_window_does_not_allow_is_held_and_not_written() -> void:
	var stage := await _drawer_at(Vector2i(900, 900))
	stage.fixture.set_setting(CoachSide.SETTING, 3000)
	await stage.frames(6)
	equal(_pane(stage).size.x, 600.0, "two thirds of the window")
	stage.click(middle_of(_grip(stage)))
	await stage.frames(5)
	equal([_commands(stage), _kept(stage)], [[], 3000], "nothing written")
	stage.set_window(Vector2i(1440, 900))
	await stage.frames(8)
	equal(_pane(stage).size.x, 960.0, "more with more room")


func test_the_settings_page_has_no_row_for_the_width() -> void:
	var stage := await open()
	check(stage.fixture.object_of("settings").items.any(
		func(item: Dictionary) -> bool: return item.key == CoachSide.SETTING), "the core has it")
	for page: String in ["settings", "coach_settings"]:
		stage.shell.go(page)
		await stage.frames(8)
		var rows: Array = stage.shell.screen.find_children("*", "Control", true, false) \
			.filter(func(node: Node) -> bool: return node.has_meta("setting")) \
			.map(func(node: Node) -> String: return str(node.get_meta("setting")))
		check(not rows.is_empty() and not rows.has(CoachSide.SETTING), page + ": no row of it")
		check(not stage.texts().contains("coach's drawer"), page + ": nor its name")
