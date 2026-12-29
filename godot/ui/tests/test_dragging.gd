extends TestCase
## Sessions dragged to another day, in a plan's week and on the calendar, the
## line that undoes it, and in the week of the home page.

const RONDE := "Ronde van Vlaanderen 160 km"
const BASE := "Base, 8 weeks"
const WINDOW := Vector2i(1280, 720)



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
	await carry(stage, card, middle_of(_days(stage)[to]))
	check(stage.gui_is_dragging(), "it is carried")
	equal(card.modulate.a, 0.0, "its place stays as an outline")
	await let_go(stage, middle_of(_days(stage)[to]))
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
	var to := middle_of(_days(stage)[_other_day(stage, found[2])])
	await carry(stage, found[0], to)
	await let_go(stage, to)
	check(stage.find_text("Undo") != null, "there")
	(_nodes(stage, "Week 3", "Button")[0] as Button).pressed.emit()
	await stage.frames(6)
	check(stage.find_text("Undo") == null, "gone once another week is asked for")


func test_held_over_a_weeks_bar_the_week_opens_and_takes_it() -> void:
	var stage := await _plan_page(BASE)
	var found := _liftable(stage)
	var session: Dictionary = found[1]
	var bar: Control = _nodes(stage, "Week 5", "Button")[0]
	var at := middle_of(bar)
	var from := stage.fixture.sent.size()
	await carry(stage, found[0], at)
	await get_tree().create_timer(DragMove.HOLD_S + 0.2).timeout
	await stage.frames(8)
	equal(_sent(stage, from), [{"open_plan_week": {"week": 5.0}}], "held: it opens")
	check(stage.gui_is_dragging(), "and the card is still carried")
	var plan: Dictionary = stage.fixture.object_of("open_plan").plan
	equal(int(plan.week.week), 5, "week 5")
	var to := _other_day(stage, found[2])
	var day := middle_of(_days(stage)[to])
	pointer(stage, day)
	await stage.frames(2)
	await let_go(stage, day)
	equal(_sent(stage, from + 1), [{"move_plan_session": {"id": str(session.id), "week": 5,
		"weekday": str(plan.week.days[to].weekday)}}], "onto a day of that week")


func test_dropped_on_a_weeks_bar_it_keeps_its_weekday() -> void:
	var stage := await _plan_page(BASE)
	var found := _liftable(stage)
	var session: Dictionary = found[1]
	var at := middle_of(_nodes(stage, "Week 3", "Button")[0])
	var from := stage.fixture.sent.size()
	await carry(stage, found[0], at)
	await let_go(stage, at)
	equal(_sent(stage, from), [{"move_plan_session": {"id": str(session.id), "week": 3,
		"weekday": str(session.weekday)}}], "the same weekday")


func test_a_day_that_is_past_takes_nothing_and_a_ridden_session_stays() -> void:
	var stage := await _plan_page(RONDE)
	var plan: Dictionary = stage.fixture.object_of("open_plan").plan
	var takes: Array = plan.weeks[int(plan.week.week) - 1].drop_days
	check(takes.size() < 7 and not plan.week.days[0].weekday in takes, "Monday is over")
	var found := _liftable(stage)
	var from := stage.fixture.sent.size()
	var monday := middle_of(_days(stage)[0])
	await carry(stage, found[0], monday)
	await let_go(stage, monday)
	equal(_sent(stage, from), [], "nothing is done")
	check(stage.find_text("Undo") == null, "and nothing said")
	var ridden := 0
	for card: SessionCard in _cards(stage):
		if card.card.get("status") == "done":
			ridden += 1
			await carry(stage, card, middle_of(_days(stage)[6]))
			check(not stage.gui_is_dragging(), "a ridden session is not picked up")
			pointer(stage, middle_of(_days(stage)[6]), false)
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
	var past := middle_of(_date(stage, "2026-12-22"))
	await carry(stage, card, past)
	await let_go(stage, past)
	equal(_sent(stage, from), [], "a past day does nothing")
	var saturday := middle_of(_date(stage, "2026-12-26"))
	await carry(stage, card, saturday)
	await let_go(stage, saturday)
	equal(_sent(stage, from), [{"move_session": {"id": id, "to": "2026-12-26"}}], "the move")
	check(stage.texts().contains("Moved to Sat 26"), "the line: " + stage.texts())
	check(stage.press("Undo"), "Undo")
	await stage.frames(6)
	equal(stage.fixture.object_of("calendar"), calendar, "as it was")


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
		await carry(stage, found[0], middle_of(frames[to]))
		if rest:
			equal(rest.modulate.a, 0.0, "the held session takes the rest's place")
		await let_go(stage, middle_of(frames[to]))


## The line of a move meets no card, as far as the page shows the card.
func _check_the_line_is_clear(stage: Stage, when: String) -> void:
	var undo := stage.find_text("Undo")
	check(undo != null, "the line is there " + when)
	if undo == null:
		return
	var line: Node = undo
	while not line is MessageLine:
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
	var at := middle_of(_days(stage)[to])
	await carry(stage, found[0], at)
	await let_go(stage, at)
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
	var saturday := middle_of(_date(stage, "2026-12-27"))
	await carry(stage, card, saturday)
	await let_go(stage, saturday)
	_check_the_line_is_clear(stage, "on the calendar")
	await _scroll_down(stage, 200)
	_check_the_line_is_clear(stage, "on the calendar, scrolled")


## The strip of the home page, on the fixtures' week: Fri 25 is today.
func _home_page(layout := "plan") -> Stage:
	var stage := await open(WINDOW, "mockup", "ready", "light")
	stage.fixture.show_home(layout)
	await stage.frames(8)
	return stage


func _day_of(stage: Stage, date: String) -> BaseButton:
	for node: BaseButton in _nodes(stage, "Day " + date, "BaseButton"):
		return node
	return null


func test_a_session_of_the_strip_is_dragged_to_a_day_and_back_by_undo() -> void:
	var stage := await _home_page()
	var session := str(stage.fixture.object_of("home").week.days[4].calendar_day.cards[0].session)
	var head: Control = _nodes(stage, "WeekHead", "HBoxContainer")[0]
	var high := head.size.y
	var row := head.get_parent().get_child(1) as Control
	var place := row.global_position
	var from := stage.fixture.sent.size()
	# A day with nothing on it, which is no button.
	var saturday := middle_of(row.get_child(5))
	await carry(stage, _day_of(stage, "2026-12-25"), saturday)
	check(stage.gui_is_dragging(), "it is carried")
	await let_go(stage, saturday)
	equal(_sent(stage, from), [{"move_session": {"id": session, "to": "2026-12-26"}}], "the move")
	check(stage.shell.popover == null, "no pop-up")
	check(stage.texts().contains("Moved to Sat 26"), "the line: " + stage.texts())
	check(stage.find_text("Undo", stage.shell.status.message) != null, "in the bar at the foot")
	equal([head.size.y, row.global_position], [high, place], "nothing moved for it")
	check(stage.press("Undo"), "Undo")
	await stage.frames(6)
	equal(_sent(stage, from + 1), [{"undo_move": {"id": 1}}], "the core's undo")
	equal([head.size.y, row.global_position], [high, place], "nor when it went")


func test_a_past_day_of_the_strip_takes_nothing() -> void:
	var stage := await _home_page()
	var from := stage.fixture.sent.size()
	var tuesday := middle_of(_nodes(stage, "WeekHead", "HBoxContainer")[0].get_parent().get_child(1).get_child(1))
	await carry(stage, _day_of(stage, "2026-12-25"), tuesday)
	await let_go(stage, tuesday)
	equal(_sent(stage, from), [], "nothing is done")


func test_each_of_two_sessions_of_a_day_of_the_strip_is_carried_by_its_picture() -> void:
	var stage := await _home_page("two")
	var cards: Array = stage.fixture.object_of("home").week.days[4].calendar_day.cards
	var pictures := _day_of(stage, "2026-12-25").find_children("*", "Control", true, false).filter(
		func(node: Node) -> bool: return node is ProfileView)
	equal(pictures.size(), 2, "one each")
	var from := stage.fixture.sent.size()
	var saturday := middle_of(_nodes(stage, "WeekHead", "HBoxContainer")[0].get_parent().get_child(1).get_child(5))
	await carry(stage, pictures[1], saturday)
	await let_go(stage, saturday)
	equal(_sent(stage, from), [{"move_session": {"id": str(cards[1].session), "to": "2026-12-26"}}],
		"that of the picture")


func test_after_a_drop_in_the_strip_the_whole_day_is_outlined() -> void:
	var stage := await _home_page()
	var to := middle_of(_nodes(stage, "WeekHead", "HBoxContainer")[0].get_parent().get_child(1).get_child(5))
	await carry(stage, _day_of(stage, "2026-12-25"), to)
	await let_go(stage, to)
	var cell := _day_of(stage, "2026-12-25").get_child(0) as Control
	var drag := _nodes(stage, "DragMove", "Control")[0] as DragMove
	var outlined := drag.moved_rect()
	outlined.position += drag.global_position
	equal(outlined, cell.get_global_rect(), "the cell's own rectangle")


func test_after_a_drop_the_whole_day_is_outlined_on_the_calendar_and_in_a_plan() -> void:
	var stage := await _calendar_page()
	var card: SessionCard = null
	for one: SessionCard in _cards(stage):
		if one.card.get("drag") != null:
			card = one
			break
	var saturday := _date(stage, "2026-12-26") as Control
	await carry(stage, card, middle_of(saturday))
	await let_go(stage, middle_of(saturday))
	_is_marked(stage, _date(stage, "2026-12-26"), "on the calendar")
	stage = await _plan_page(RONDE)
	var found := _liftable(stage)
	var to := _other_day(stage, found[2])
	var at := middle_of(_days(stage)[to])
	await carry(stage, found[0], at)
	await let_go(stage, at)
	_is_marked(stage, _frame(_days(stage)[to]), "in a plan's week")


func _is_marked(stage: Stage, day: Control, where: String) -> void:
	var drag := _nodes(stage, "DragMove", "Control")[0] as DragMove
	var outlined := drag.moved_rect()
	outlined.position += drag.global_position
	equal(outlined, day.get_global_rect(), "the day's own rectangle " + where)


func test_the_strip_is_dragged_with_the_coach_s_drawer_open() -> void:
	var stage := await _home_page()
	stage.shell.toggle_coach(true)
	await stage.frames(8)
	var from := stage.fixture.sent.size()
	var saturday := middle_of(_nodes(stage, "WeekHead", "HBoxContainer")[0].get_parent().get_child(1).get_child(5))
	await carry(stage, _day_of(stage, "2026-12-25"), saturday)
	await let_go(stage, saturday)
	check(stage.shell.coach_open, "still open")
	# Under the drawer or not, at most the one move is sent.
	check(_sent(stage, from).size() <= 1, "nothing else is done")
