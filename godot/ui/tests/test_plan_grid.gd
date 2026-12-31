extends TestCase
## A plan's grid: what is drawn of the core's `plan_grid` and what each thing the
## hand does sends. What a change does to the plan is tested in the core.

const DayCell := preload("res://ui/screens/plan_grid/day_cell.gd")
const BASE := "Base, 8 weeks"


func _plan_id(stage: Stage, name_of: String) -> String:
	for plan: Dictionary in stage.fixture.object_of("plan").plans:
		if plan.name == name_of:
			return str(plan.id)
	return ""


func _at(name_of := BASE, window := Vector2i(1280, 720)) -> Stage:
	var stage := await open(window, "mockup", "ready", "light")
	stage.shell.go("plan_grid", {"open": _plan_id(stage, name_of)})
	await stage.frames(8)
	return stage


func _grid(stage: Stage) -> Dictionary:
	return stage.fixture.object_of("plan_grid").grid


func _node(stage: Stage, path: String) -> Control:
	return stage.shell.find_child(path, true, false) as Control


func _cell(stage: Stage, week: int, weekday: String) -> DayCell:
	return _node(stage, "Day %d %s" % [week, weekday]) as DayCell


## The changes sent since `from`.
func _changes(stage: Stage, from: int) -> Array:
	return stage.fixture.sent.slice(from).map(func(command: Dictionary) -> Variant:
		return command.edit_plan.change if command.has("edit_plan") else command)


func _mouse(stage: Stage, at: Vector2, pressed: Variant = null) -> void:
	var motion := InputEventMouseMotion.new()
	# The engine takes a press that has moved this far for a drag.
	motion.relative = at - stage.get_mouse_position()
	motion.position = at
	motion.global_position = at
	motion.button_mask = MOUSE_BUTTON_MASK_LEFT if pressed != true else 0
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	stage.push_input(motion, true)
	if pressed != null:
		var button := InputEventMouseButton.new()
		button.button_index = MOUSE_BUTTON_LEFT
		button.position = at
		button.global_position = at
		button.pressed = pressed
		stage.push_input(button, true)


## Takes what is at `from` and holds it over `to`.
func _carry(stage: Stage, from: Control, to: Control) -> void:
	var start := from.get_global_rect().get_center()
	var goal := to.get_global_rect().get_center()
	_mouse(stage, start, true)
	_mouse(stage, start.lerp(goal, 0.3))
	await stage.frames(2)
	_mouse(stage, goal)
	await stage.frames(3)


func _let_go(stage: Stage, at: Control) -> void:
	_mouse(stage, at.get_global_rect().get_center(), false)
	await stage.frames(3)


func _cells(stage: Stage, with_sessions: bool) -> Array:
	return stage.shell.screen.find_children("Day *", "Control", true, false).filter(
		func(cell: DayCell) -> bool: return cell.day.sessions.is_empty() != with_sessions)


func test_the_grid_is_drawn_from_the_core_and_has_no_cancel() -> void:
	var stage := await _at()
	var grid := _grid(stage)
	equal(stage.shell.screen.find_children("Day *", "Control", true, false).size(),
		7 * grid.weeks.size(), "seven days a week")
	var texts := stage.texts()
	for words: String in [grid.name, grid.facts_text, "Monday", "Sunday", "Hours · load", "Done",
			grid.weeks[0].hours_text, "load " + grid.weeks[0].load_text, grid.weeks[0].phase.name,
			grid.weeks[0].phase.weeks_text, "WORKOUTS"]:
		check(texts.contains(words), "says " + words)
	check(stage.find_text("Cancel") == null, "no Cancel")
	var strip := _node(stage, "Strip")
	check(strip.get_global_rect().end.x <= 1280.0, "the strip is inside the window")
	check(_node(stage, "Done").get_global_rect().end.x <= 1280.0, "so is Done")


func test_a_workout_dragged_from_the_strip_onto_a_day_is_added_there() -> void:
	var stage := await _at()
	var row := _node(stage, "Strip").find_children("Workout *", "", true, false)[0] as Control
	var cell := _cells(stage, false)[0] as DayCell
	var from := stage.fixture.sent.size()
	await _carry(stage, row, cell)
	check(cell.held, "the day under it is marked")
	check(_hint_says(stage, cell.day.add_text), "it says where: " + str(cell.day.add_text))
	await _let_go(stage, cell)
	equal(_changes(stage, from), [{"add": {"week": cell.week, "weekday": cell.day.weekday,
		"session": {"workout": row.get("id")}}}], "sent once")
	check(not _cell(stage, cell.week, cell.day.weekday).held, "nothing stays marked")


func _hint_says(stage: Stage, text: String) -> bool:
	return stage.shell.screen.find_children("*", "Label", true, false).any(
		func(label: Label) -> bool: return label.text == text)


func test_a_session_is_dragged_to_another_day() -> void:
	var stage := await _at()
	var full := _cells(stage, true)[0] as DayCell
	var free := _cells(stage, false)[3] as DayCell
	var tile := full.find_children("Session *", "Button", true, false)[0] as Control
	var from := stage.fixture.sent.size()
	await _carry(stage, tile, free)
	await _let_go(stage, free)
	equal(_changes(stage, from), [{"move": {"session": str(full.day.sessions[0].id),
		"week": free.week, "weekday": free.day.weekday}}], "a move")
	check(stage.shell.popover == null, "the drag opened no menu")


func test_a_day_that_takes_nothing_gets_nothing() -> void:
	var stage := await _at()
	var grid := _grid(stage).duplicate(true)
	grid.weeks[0].days[0].accepts = false
	stage.fixture.set_area("plan_grid", {"grid": grid})
	await stage.frames(4)
	var cell := _cell(stage, 1, "monday")
	check(cell.add == null, "no plus on it")
	var row := _node(stage, "Strip").find_children("Workout *", "", true, false)[0] as Control
	var from := stage.fixture.sent.size()
	await _carry(stage, row, cell)
	check(not cell.held, "not marked")
	await _let_go(stage, cell)
	equal(_changes(stage, from), [], "nothing sent")


func test_the_plus_adds_by_the_keyboard() -> void:
	var stage := await _at()
	var cell := _cells(stage, false)[0] as DayCell
	cell.add.grab_focus()
	stage.key(KEY_ENTER)
	await stage.frames(5)
	check(stage.texts().contains(str(cell.day.add_text)), "the pop-up names the day")
	var from := stage.fixture.sent.size()
	stage.key(KEY_ENTER)
	await stage.frames(5)
	var sent := _changes(stage, from)
	check(sent.size() == 1 and sent[0].add.session.has("workout"), "Enter takes the first: %s" % [sent])
	check(stage.shell.popover == null, "closed")


func test_a_ride_without_a_workout_and_a_test_are_added() -> void:
	var stage := await _at()
	var cell := _cells(stage, false)[0] as DayCell
	cell.add.pressed.emit()
	await stage.frames(4)
	check(stage.press("No workout"), "the kind")
	await stage.frames(4)
	(stage.shell.popover.find_child("TitleField", true, false) as LineEdit).text = "Long ride"
	(stage.shell.popover.find_child("LengthField", true, false) as LineEdit).text = "2 h 30"
	var from := stage.fixture.sent.size()
	check(stage.press("Add"), "add")
	await stage.frames(4)
	equal(_changes(stage, from)[0].add.session, {"plain": {"title": "Long ride", "length": "2 h 30"}},
		"as typed")
	cell = _cells(stage, false)[0] as DayCell
	cell.add.pressed.emit()
	await stage.frames(4)
	check(stage.press("FTP test"), "the kind")
	await stage.frames(4)
	from = stage.fixture.sent.size()
	stage.fixture.fail_with = "No."
	check(stage.press("Add"), "add")
	await stage.frames(4)
	equal(_changes(stage, from)[0].add.session, {"test": "ftp"}, "a test")
	check(stage.shell.popover != null and stage.texts().contains("No."), "a refusal is said in it")


func test_a_test_is_named_as_the_core_tells_it() -> void:
	var stage := await _at()
	var grid: Dictionary = stage.fixture.object_of("plan_grid").duplicate(true)
	var told: Dictionary
	for week: Dictionary in grid.grid.weeks:
		for day: Dictionary in week.days:
			for session: Dictionary in day.sessions:
				if told.is_empty():
					told = session
	told.is_test = true
	told.title = "FTP ramp test, indoors"
	stage.fixture.set_area("plan_grid", grid)
	await stage.frames(5)
	var tile: Variant = stage.shell.screen.find_child("Session " + str(told.id), true, false)
	await stage.frames(2)
	equal(tile.drawn_title, "FTP ramp test, indoors", "as told")


func test_a_session_s_menu_by_the_keyboard() -> void:
	var stage := await _at()
	var cell := _cells(stage, true)[0] as DayCell
	var id := str(cell.day.sessions[0].id)
	var tile := cell.find_children("Session *", "Button", true, false)[0] as Button
	tile.grab_focus()
	stage.key(KEY_ENTER)
	await stage.frames(5)
	for words: String in ["Change workout", "Add another here", "Remove"]:
		check(stage.find_text(words) != null, "offers " + words)
	check(stage.find_text("Move to…") == null, "a session is moved by dragging it")
	var from := stage.fixture.sent.size()
	check(stage.press("Remove"), "remove")
	await stage.frames(5)
	equal(_changes(stage, from), [{"remove": id}], "no question for a plan that is not followed")


func test_the_strip_folds_and_is_searched() -> void:
	var stage := await _at()
	var wide := _cell(stage, 1, "monday").size.x
	var search := _node(stage, "Strip").find_child("Search", true, false) as LineEdit
	search.text = "no such workout"
	search.text_changed.emit(search.text)
	await stage.frames(3)
	equal(_node(stage, "Strip").find_children("Workout *", "", true, false).size(), 0, "none found")
	check(stage.press("Hide ›"), "fold")
	await stage.frames(5)
	check(_node(stage, "Strip") == null, "away")
	check(_cell(stage, 1, "monday").size.x > wide, "the days have its room")
	check(stage.press("Workouts ›"), "unfold")
	await stage.frames(5)
	equal((_node(stage, "Strip").find_child("Search", true, false) as LineEdit).text,
		"no such workout", "what was searched for stays")


func test_weeks_and_phases_from_their_menus() -> void:
	var stage := await _at()
	var last := _grid(stage).weeks.size() as int
	var more := _node(stage, "Week %d" % last).find_child("WeekMore", true, false) as Button
	more.pressed.emit()
	await stage.frames(4)
	var from := stage.fixture.sent.size()
	check(stage.press("Add a week"), "add")
	await stage.frames(4)
	equal(_changes(stage, from), ["add_week"], "one more")
	(_node(stage, "Week 1").find_child("Number", true, false) as Button).pressed.emit()
	await stage.frames(5)
	var name_field := stage.shell.popover.find_child("PhaseName", true, false) as LineEdit
	name_field.text = "Start"
	from = stage.fixture.sent.size()
	check(stage.press("Name them"), "name")
	await stage.frames(4)
	var sent: Dictionary = _changes(stage, from)[0].name_phase
	equal([sent.first_week, sent.last_week, sent.name], [1, 4, "Start"], "the phase's weeks")


func test_done_leads_back_to_the_week_view_and_escape_does_too() -> void:
	for by_key in [false, true]:
		var stage := await _at()
		var from := stage.fixture.sent.size()
		if by_key:
			stage.key(KEY_ESCAPE)
		else:
			check(stage.press("Done"), "done")
		await stage.frames(6)
		equal(stage.shell.screen_name, "plan", "the week view")
		var sent := stage.fixture.sent.slice(from).map(func(c: Dictionary) -> String: return c.keys()[0])
		check("close_plan_grid" in sent and not "undo_plan_edit" in sent, "nothing is taken back: %s" % [sent])


func test_the_week_view_leads_to_the_grid() -> void:
	var stage := await open(Vector2i(1280, 720), "mockup", "ready", "light")
	var id := _plan_id(stage, BASE)
	stage.shell.go("plan", {"open": {"open_plan": {"id": id}}})
	await stage.frames(8)
	check(stage.press("Edit plan"), "the button")
	await stage.frames(8)
	equal(stage.shell.screen_name, "plan_grid", "the grid")


func test_a_new_plan_opens_its_empty_grid() -> void:
	var stage := await open(Vector2i(1280, 720), "mockup", "ready", "light")
	stage.shell.go("plans")
	await stage.frames(6)
	check(stage.press("New plan"), "new")
	await stage.frames(5)
	_type(stage, "PlanName", "Spring build")
	var from := stage.fixture.sent.size()
	check(stage.press("Create"), "create")
	await stage.frames(10)
	equal(stage.fixture.sent[from], {"create_plan": {"name": "Spring build", "weeks": 8, "goal": "",
		"goal_date": ""}}, "what was asked")
	equal(stage.shell.screen_name, "plan_grid", "its grid")
	equal(stage.shell.screen.find_children("Session *", "Button", true, false).size(), 0, "empty")
	equal(stage.shell.screen.find_children("Add", "Button", true, false).size(), 56, "a plus a day")


## A row is as tall as its fullest day; the outline of an empty one is the whole
## of it, as a drop's is.
func test_an_empty_days_plus_is_outlined_as_the_whole_day() -> void:
	var stage := await _at()
	var seen := 0
	for cell: Control in stage.shell.screen.find_children("Day *", "Control", true, false):
		var add := cell.find_child("Add", true, false) as Control
		if add:
			seen += 1
			equal(add.get_global_rect(), cell.get_global_rect(), str(cell.name))
	check(seen > 0, "there are empty days")


## As typing does: the field says that it changed.
func _type(stage: Stage, field: String, text: String) -> void:
	var line := stage.shell.popover.find_child(field, true, false) as LineEdit
	line.text = text
	line.text_changed.emit(text)


func test_a_new_plan_is_not_offered_until_what_it_needs_is_filled() -> void:
	var stage := await open(Vector2i(1280, 720), "mockup", "ready", "light")
	stage.shell.go("plans")
	await stage.frames(6)
	stage.press("New plan")
	await stage.frames(5)
	var create := stage.shell.popover.find_child("Create", true, false) as Button
	var problem := stage.shell.popover.find_child("Problem", true, false) as Label
	check(create.disabled, "no name yet")
	_type(stage, "PlanName", "Test")
	check(not create.disabled, "a name is enough")
	_type(stage, "GoalDate", "3 Apr 2027")
	check(create.disabled, "a date wants the goal's name")
	_type(stage, "Goal", "RVV")
	check(not create.disabled, "both")
	_type(stage, "GoalDate", "")
	check(not create.disabled, "a goal needs no date")
	for change: Callable in [
		func() -> void: _type(stage, "PlanName", "Test 2"),
		func() -> void: _type(stage, "Goal", "RVV 160"),
		func() -> void: _type(stage, "GoalDate", "4 Apr 2027"),
		func() -> void: (stage.shell.popover.find_child("Length", true, false) as Stepper).stepped.emit(1),
	]:
		stage.fixture.fail_with = "The plan's name is too long."
		create.pressed.emit()
		await stage.frames(4)
		check(problem.visible and problem.text == "The plan's name is too long.", "the refusal is said")
		change.call()
		check(not problem.visible, "and goes when a field changes")
	# The answer comes after the rider has typed on.
	stage.fixture.fail_with = "The plan's name is too long."
	create.pressed.emit()
	_type(stage, "PlanName", "Test 3")
	await stage.frames(4)
	check(not problem.visible, "a refusal of what is no longer there is not said")


func test_the_last_change_is_undone() -> void:
	var stage := await _at()
	var grid := _grid(stage).duplicate(true)
	var undo := {"undo_plan_edit": {"id": grid.id}}
	grid.last_change = {"text": "Removed Endurance", "offer": {"action": "undo", "label": "Undo",
		"command": undo, "refused_text": null, "confirm_text": null, "about_text": null,
		"is_advised": false, "is_chosen": false}}
	stage.fixture.set_area("plan_grid", {"grid": grid})
	await stage.frames(4)
	check(stage.texts().contains("Removed Endurance"), "says what")
	var from := stage.fixture.sent.size()
	check(stage.press("Undo"), "undo")
	stage.key(KEY_Z, true)
	await stage.frames(4)
	equal(stage.fixture.sent.slice(from), [undo, undo], "by the button and by Ctrl+Z")


func test_seventeen_weeks_scroll_under_their_bars() -> void:
	var stage := await _at("Ronde van Vlaanderen 160 km")
	var scroll := stage.shell.screen.find_child("Scroll", true, false) as ScrollContainer
	var bars := _node(stage, "Bars")
	check(scroll.get_v_scroll_bar().max_value > scroll.size.y, "it scrolls")
	var top := bars.global_position.y
	var row := _node(stage, "Strip").find_children("Workout *", "", true, false)[0] as Control
	var start := row.get_global_rect().get_center()
	var low := Vector2(scroll.get_global_rect().get_center().x, scroll.get_global_rect().end.y - 6.0)
	_mouse(stage, start, true)
	_mouse(stage, start.lerp(low, 0.5))
	await stage.frames(2)
	_mouse(stage, low)
	await stage.frames(8)
	check(scroll.scroll_vertical > 0, "held at the edge, the rows move")
	equal(bars.global_position.y, top, "the bars stay")
	_mouse(stage, low, false)
	await stage.frames(2)


## What a move of the week did is said in the bar at the foot.
func test_the_line_of_a_move_is_under_the_plan_s_page() -> void:
	for window: Vector2i in [Vector2i(1280, 720), Vector2i(960, 720)]:
		var stage := await open(window, "mockup", "ready", "light")
		stage.shell.go("plan", {"open": {"open_plan": {"id": _plan_id(stage, BASE)}}})
		await stage.frames(8)
		var id := str(stage.fixture.object_of("open_plan").plan.week.days.filter(
			func(day: Dictionary) -> bool: return not day.sessions.is_empty())[0].sessions[0].id)
		stage.shell.carry_out({"move_plan_session": {"id": id, "week": 1, "weekday": "friday"}})
		await stage.frames(8)
		var line: Control = stage.shell.status.message
		check(stage.find_text("Undo", line) != null, "the move is said")
		check(line.get_global_rect().position.y >= stage.shell.screen.get_global_rect().end.y - 0.5,
			"under the page, so over nothing of it, at %d" % window.x)