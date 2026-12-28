extends TestCase
## Sessions dragged to another day, in a plan's week and on the calendar, the
## line that undoes it, and "Move to" for the keyboard.

const RONDE := "Ronde van Vlaanderen 160 km"
const BASE := "Base, 8 weeks"
const WINDOW := Vector2i(1280, 720)

var _pointer := Vector2.ZERO


func _plan_page(name_of: String) -> Stage:
	var stage := await open(WINDOW, "mockup", "ready", "light")
	for plan: Dictionary in stage.fixture.object_of("plan").plans:
		if plan.name == name_of:
			stage.shell.go("plan", {"open": {"open_plan": {"id": plan.id}}})
	await stage.frames(8)
	return stage


func _calendar_page() -> Stage:
	var stage := await open(WINDOW, "mockup", "ready", "light")
	stage.shell.go("calendar")
	await stage.frames(8)
	return stage


func _nodes(stage: Stage, pattern: String, type: String) -> Array:
	return stage.shell.screen.find_children(pattern, type, true, false)


func _cards(stage: Stage) -> Array:
	return _nodes(stage, "*", "BaseButton").filter(func(node: Node) -> bool: return node is SessionCard)


## The columns of the open week, Monday first.
func _days(stage: Stage) -> Array:
	return _nodes(stage, "Days", "HBoxContainer")[0].get_children()


## A day of the calendar.
func _date(stage: Stage, date: String) -> Control:
	for panel: Control in _nodes(stage, "*", "PanelContainer"):
		if panel.get_meta("date", "") == date:
			return panel
	return null


func _middle(control: Control) -> Vector2:
	return control.get_global_rect().get_center()


func _mouse(stage: Stage, at: Vector2, pressed: Variant = null) -> void:
	var event: InputEventMouse
	if pressed == null:
		event = InputEventMouseMotion.new()
	else:
		var button := InputEventMouseButton.new()
		button.button_index = MOUSE_BUTTON_LEFT
		button.pressed = pressed
		event = button
	event.button_mask = 0 if pressed == false else MOUSE_BUTTON_MASK_LEFT
	event.position = at
	event.global_position = at
	# A drag begins once the pointer has gone some way.
	if event is InputEventMouseMotion:
		(event as InputEventMouseMotion).relative = at - _pointer
	_pointer = at
	stage.push_input(event, true)


## Takes a control and carries it, without letting go.
func _carry(stage: Stage, what: Control, to: Vector2) -> void:
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	var from := _middle(what)
	_mouse(stage, from, true)
	_mouse(stage, from + Vector2(20, 4))
	await stage.frames(2)
	_mouse(stage, to)
	await stage.frames(2)


func _drop(stage: Stage, at: Vector2) -> void:
	_mouse(stage, at, false)
	await stage.frames(8)


func _sent(stage: Stage, from: int) -> Array:
	return stage.fixture.sent.slice(from)


## A card of the open week that can be picked up, with its session and its day
## from 0; the last such.
func _liftable(stage: Stage) -> Array:
	var plan: Dictionary = stage.fixture.object_of("open_plan").plan
	var found := []
	for i in 7:
		var cards := _frame(_days(stage)[i]).get_child(0).get_children().filter(func(node: Node) -> bool: return node is SessionCard)
		for at in plan.week.days[i].sessions.size():
			var session: Dictionary = plan.week.days[i].sessions[at]
			if session.is_draggable:
				found = [cards[at], session, i]
	return found


## The rectangle of a day of the open week.
func _frame(column: Node) -> Control:
	return column.get_node("Frame")


## A day that takes it, other than its own.
func _other_day(stage: Stage, from: int) -> int:
	var plan: Dictionary = stage.fixture.object_of("open_plan").plan
	var takes: Array = plan.weeks[int(plan.week.week) - 1].drop_days
	for i in 7:
		if i != from and plan.week.days[i].weekday in takes:
			return i
	return -1


func test_a_session_is_dragged_to_another_day_of_its_week_and_back_by_undo() -> void:
	var stage := await _plan_page(BASE)
	var found := _liftable(stage)
	var card: Control = found[0]
	var session: Dictionary = found[1]
	var to := _other_day(stage, found[2])
	var week := int(session.week)
	var wanted := {"move_plan_session": {"id": str(session.id), "week": week,
		"weekday": str(stage.fixture.object_of("open_plan").plan.week.days[to].weekday)}}
	var from := stage.fixture.sent.size()
	await _carry(stage, card, _middle(_days(stage)[to]))
	check(stage.gui_is_dragging(), "it is carried")
	equal(card.modulate.a, 0.0, "its place stays as an outline")
	await _drop(stage, _middle(_days(stage)[to]))
	equal(_sent(stage, from), [wanted], "the move, and nothing else: the card was not pressed")
	check(stage.shell.popover == null, "no pop-up")
	equal(stage.shell.moved_id(), str(session.id), "the card that landed is outlined")
	check(stage.texts().contains("Moved to "), "the line says it: " + stage.texts())
	check(stage.press("Undo"), "Undo")
	await stage.frames(6)
	equal(_sent(stage, from + 1), [{"undo_move": {"id": 1}}], "the core's undo")
	check(stage.find_text("Undo") == null, "the line is gone")
	equal(stage.shell.moved_id(), "", "and the outline")


func test_the_line_goes_at_the_next_thing_done() -> void:
	var stage := await _plan_page(BASE)
	var found := _liftable(stage)
	var to := _middle(_days(stage)[_other_day(stage, found[2])])
	await _carry(stage, found[0], to)
	await _drop(stage, to)
	check(stage.find_text("Undo") != null, "there")
	(_nodes(stage, "Week 3", "Button")[0] as Button).pressed.emit()
	await stage.frames(6)
	check(stage.find_text("Undo") == null, "gone once another week is asked for")


func test_held_over_a_weeks_bar_the_week_opens_and_takes_it() -> void:
	var stage := await _plan_page(BASE)
	var found := _liftable(stage)
	var session: Dictionary = found[1]
	var bar: Control = _nodes(stage, "Week 5", "Button")[0]
	var at := _middle(bar)
	var from := stage.fixture.sent.size()
	await _carry(stage, found[0], at)
	await get_tree().create_timer(DragMove.HOLD_S + 0.2).timeout
	await stage.frames(8)
	equal(_sent(stage, from), [{"open_plan_week": {"week": 5.0}}], "held: it opens")
	check(stage.gui_is_dragging(), "and the card is still carried")
	var plan: Dictionary = stage.fixture.object_of("open_plan").plan
	equal(int(plan.week.week), 5, "week 5")
	var to := _other_day(stage, found[2])
	var day := _middle(_days(stage)[to])
	_mouse(stage, day)
	await stage.frames(2)
	await _drop(stage, day)
	equal(_sent(stage, from + 1), [{"move_plan_session": {"id": str(session.id), "week": 5,
		"weekday": str(plan.week.days[to].weekday)}}], "onto a day of that week")


func test_dropped_on_a_weeks_bar_it_keeps_its_weekday() -> void:
	var stage := await _plan_page(BASE)
	var found := _liftable(stage)
	var session: Dictionary = found[1]
	var at := _middle(_nodes(stage, "Week 3", "Button")[0])
	var from := stage.fixture.sent.size()
	await _carry(stage, found[0], at)
	await _drop(stage, at)
	equal(_sent(stage, from), [{"move_plan_session": {"id": str(session.id), "week": 3,
		"weekday": str(session.weekday)}}], "the same weekday")


func test_a_day_that_is_past_takes_nothing_and_a_ridden_session_stays() -> void:
	var stage := await _plan_page(RONDE)
	var plan: Dictionary = stage.fixture.object_of("open_plan").plan
	var takes: Array = plan.weeks[int(plan.week.week) - 1].drop_days
	check(takes.size() < 7 and not plan.week.days[0].weekday in takes, "Monday is over")
	var found := _liftable(stage)
	var from := stage.fixture.sent.size()
	var monday := _middle(_days(stage)[0])
	await _carry(stage, found[0], monday)
	await _drop(stage, monday)
	equal(_sent(stage, from), [], "nothing is done")
	check(stage.find_text("Undo") == null, "and nothing said")
	var ridden := 0
	for card: SessionCard in _cards(stage):
		if card.card.get("status") == "done":
			ridden += 1
			await _carry(stage, card, _middle(_days(stage)[6]))
			check(not stage.gui_is_dragging(), "a ridden session is not picked up")
			_mouse(stage, _middle(_days(stage)[6]), false)
	check(ridden > 0, "there is one to try")


func test_a_day_of_the_calendar_takes_a_card_and_a_past_one_does_not() -> void:
	var stage := await _calendar_page()
	var calendar: Dictionary = stage.fixture.object_of("calendar")
	var card: SessionCard = null
	for one: SessionCard in _cards(stage):
		if one.card.get("drag") != null:
			card = one
			break
	var id := str(card.card.session)
	var from := stage.fixture.sent.size()
	var past := _middle(_date(stage, "2026-12-22"))
	await _carry(stage, card, past)
	await _drop(stage, past)
	equal(_sent(stage, from), [], "a past day does nothing")
	var saturday := _middle(_date(stage, "2026-12-26"))
	await _carry(stage, card, saturday)
	await _drop(stage, saturday)
	equal(_sent(stage, from), [{"move_session": {"id": id, "to": "2026-12-26"}}], "the move")
	check(stage.texts().contains("Moved to Sat 26"), "the line: " + stage.texts())
	check(stage.press("Undo"), "Undo")
	await stage.frames(6)
	equal(stage.fixture.object_of("calendar"), calendar, "as it was")


func test_move_to_by_keyboard_in_a_plan_that_is_not_followed() -> void:
	var stage := await _plan_page(BASE)
	var found := _liftable(stage)
	var session: Dictionary = found[1]
	(found[0] as Control).grab_focus()
	stage.key(KEY_ENTER)
	await stage.frames(4)
	await _press_by_key(stage, "Move to")
	var plan: Dictionary = stage.fixture.object_of("open_plan").plan
	var to := _other_day(stage, found[2])
	var from := stage.fixture.sent.size()
	await _press_by_key(stage, str(plan.move_days[to].label))
	equal(_sent(stage, from), [{"move_plan_session": {"id": str(session.id),
		"week": int(session.week), "weekday": str(plan.move_days[to].weekday)}}],
		"the same command as a drag")
	check(stage.find_text("Undo") != null, "with its line")


## One rectangle for each day, the same for all of a row, with what the day says
## inside; what a drag outlines is that rectangle and no other.
func test_a_day_has_one_rectangle_and_a_drop_outlines_it() -> void:
	for plan_name: String in [RONDE, BASE]:
		var stage := await _plan_page(plan_name)
		var frames := _days(stage).map(func(column: Node) -> Control: return _frame(column))
		var rect := (frames[0] as Control).get_global_rect()
		var rests := 0
		for i in 7:
			var one := (frames[i] as Control).get_global_rect()
			equal([one.position.y, one.end.y], [rect.position.y, rect.end.y], "%s: day %d is as tall" % [plan_name, i])
			var words := stage.find_text("Rest", _days(stage)[i])
			if words:
				rests += 1
				check(one.encloses(words.get_global_rect()), "%s: Rest is inside day %d" % [plan_name, i])
		check(rests > 0, "%s: a day of rest" % plan_name)
		var found := _liftable(stage)
		var drag := _nodes(stage, "DragMove", "Control")[0] as DragMove
		var places: Array = drag.get(&"_targets").filter(func(place: DragMove.Target) -> bool: return not place.is_bar)
		for i in 7:
			var shown := drag.rect_of(places[i])
			shown.position += drag.global_position
			equal(shown, (frames[i] as Control).get_global_rect(), "%s: what is drawn of day %d" % [plan_name, i])
		var to := _other_day(stage, found[2])
		var rest := stage.find_text("Rest", _days(stage)[to])
		await _carry(stage, found[0], _middle(frames[to]))
		if rest:
			equal(rest.modulate.a, 0.0, "the held session takes the rest's place")
		await _drop(stage, _middle(frames[to]))


## The line of a move meets no card, as far as the page shows the card.
func _check_the_line_is_clear(stage: Stage, when: String) -> void:
	var undo := stage.find_text("Undo")
	check(undo != null, "the line is there " + when)
	if undo == null:
		return
	var line: Node = undo
	while not (line is UndoLine or line is MessageLine):
		line = line.get_parent()
	var rect := (line as Control).get_global_rect()
	check(Rect2(Vector2.ZERO, Vector2(WINDOW)).encloses(rect), "the line is in the window %s: %s" % [when, rect])
	for card: SessionCard in _cards(stage):
		var above := card.get_parent()
		while not above is ScrollContainer:
			above = above.get_parent()
		var shown := card.get_global_rect()
		while above:
			if above is ScrollContainer:
				shown = shown.intersection((above as Control).get_global_rect())
			above = above.get_parent()
		check(not shown.intersects(rect), "a card under the line %s: %s and %s" % [when, shown, rect])


func _scroll_down(stage: Stage, by: int) -> void:
	for page: ScrollContainer in _nodes(stage, "*", "ScrollContainer"):
		if page.has_meta("scroll_key") and page.get_meta("scroll_key") in ["plan", "calendar"]:
			page.scroll_vertical += by
	await stage.frames(3)


func test_the_line_of_a_move_lies_over_no_card_in_a_tall_week_and_scrolled() -> void:
	var stage := await _plan_page(RONDE)
	var found := _liftable(stage)
	# Onto a day that has a session: two on it, the week grows.
	var plan: Dictionary = stage.fixture.object_of("open_plan").plan
	var takes: Array = plan.weeks[int(plan.week.week) - 1].drop_days
	var to := -1
	for i in 7:
		if i != found[2] and plan.week.days[i].weekday in takes and not plan.week.days[i].sessions.is_empty():
			to = i
	var at := _middle(_days(stage)[to])
	await _carry(stage, found[0], at)
	await _drop(stage, at)
	equal(stage.fixture.object_of("open_plan").plan.week.days[to].sessions.size(), 2, "two on a day")
	_check_the_line_is_clear(stage, "in the week")
	await _scroll_down(stage, 60)
	_check_the_line_is_clear(stage, "in the week, scrolled")


func test_the_line_of_a_move_lies_over_no_card_of_the_calendar() -> void:
	var stage := await _calendar_page()
	var card: SessionCard = null
	for one: SessionCard in _cards(stage):
		if one.card.get("drag") != null:
			card = one
			break
	var saturday := _middle(_date(stage, "2026-12-27"))
	await _carry(stage, card, saturday)
	await _drop(stage, saturday)
	_check_the_line_is_clear(stage, "on the calendar")
	await _scroll_down(stage, 200)
	_check_the_line_is_clear(stage, "on the calendar, scrolled")


## Goes to a button by Tab and presses it.
func _press_by_key(stage: Stage, text: String) -> void:
	for i in 40:
		var held := stage.gui_get_focus_owner()
		if held is Button and (held as Button).text == text:
			stage.key(KEY_ENTER)
			await stage.frames(6)
			return
		stage.key(KEY_TAB)
		await stage.frames(1)
	check(false, "Tab never reaches " + text)
