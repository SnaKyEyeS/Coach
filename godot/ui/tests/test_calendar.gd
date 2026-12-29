extends TestCase
## The calendar on its own page.


func _calendar(window := Vector2i(1440, 900)) -> Stage:
	var stage := await open(window)
	stage.shell.go("calendar")
	await stage.frames(4)
	return stage


func test_calendar_shows_the_weeks_in_order_with_today() -> void:
	var stage := await _calendar()
	var texts := stage.texts()
	check(texts.contains("December 2026"), "the month in the top bar")
	check(texts.contains("Today"), "today is tagged")
	check(texts.contains("4 h 33") and texts.contains("of 6 h 00 planned"), "week totals")
	var cards := stage.shell.find_children("*", "BaseButton", true, false).filter(
		func(n: Node) -> bool: return n is SessionCard)
	equal(cards.size(), 13, "cards of four weeks")
	var dates := stage.shell.find_children("*", "PanelContainer", true, false).filter(
		func(n: Node) -> bool: return n.has_meta("date")).map(func(n: Node) -> String: return n.get_meta("date"))
	var sorted := dates.duplicate()
	sorted.sort()
	equal(dates, sorted, "oldest first")


func test_the_popover_is_in_the_middle_of_the_window() -> void:
	for window in [Vector2i(1280, 720), Vector2i(1920, 1080), Vector2i(1280, 1400)]:
		var stage := await _calendar(window)
		var card: SessionCard = stage.shell.find_children("*", "BaseButton", true, false).filter(
			func(n: Node) -> bool: return n is SessionCard and (n as SessionCard).card.get("ride") != null)[0]
		card.pressed.emit()
		await stage.frames(8)
		var rect := stage.shell.popover.panel_rect()
		var room := stage.shell.popover.size
		check(absf(rect.get_center().y - room.y / 2.0) <= 1.0, "%s: down the middle %s in %s" % [window, rect, room])
		check(absf(rect.get_center().x - room.x / 2.0) <= 1.0, "%s: across" % window)
		check(rect.position.y >= 12.0 and rect.end.y <= room.y - 12.0, "%s: inside the window %s" % [window, rect])
		close()


func test_popover_opens_and_closes_by_escape_and_outside_click() -> void:
	var stage := await _calendar()
	var card: SessionCard = stage.shell.find_children("*", "BaseButton", true, false).filter(
		func(n: Node) -> bool: return n is SessionCard and (n as SessionCard).card.get("ride") != null)[0]
	card.pressed.emit()
	await stage.frames()
	check(stage.shell.popover != null, "it opens")
	check(stage.texts().contains("Normalised power"), "with the figures")
	stage.key(KEY_ESCAPE)
	await stage.frames()
	check(stage.shell.popover == null, "Escape closes it")
	equal(stage.fixture.sent[-1].keys()[0], "close_ride", "and tells the core")
	card.pressed.emit()
	await stage.frames()
	stage.click(Vector2(30, 450))
	await stage.frames()
	check(stage.shell.popover == null, "a click beside it closes it")


func test_a_planned_card_opens_its_session() -> void:
	var stage := await _calendar()
	var planned := func() -> SessionCard:
		return stage.shell.find_children("*", "BaseButton", true, false).filter(
			func(n: Node) -> bool: return n is SessionCard and (n as SessionCard).card.get("ride") == null)[-1]
	planned.call().pressed.emit()
	await stage.frames()
	check(stage.shell.popover != null and stage.find_text("Ride", stage.shell.popover) != null, "its popover")
	check(stage.press("Skip"), "Skip")
	await stage.frames()
	equal(stage.fixture.sent[-1].keys()[0], "skip_session", "skipped")
	check(stage.shell.popover == null, "and closed")
	planned.call().pressed.emit()
	await stage.frames()
	check(stage.find_text("Move", stage.shell.popover) == null, "a session is moved by dragging it")


func test_month_navigation_asks_the_core() -> void:
	var stage := await _calendar()
	var next: Button = stage.shell.find_children("*", "Button", true, false).filter(
		func(n: Node) -> bool: return (n as Control).tooltip_text == "Next month")[0]
	next.pressed.emit()
	await stage.frames()
	equal(stage.fixture.sent[-1], {"show_month": {"of": "2027-01-01"}}, "the month the core names")
	check(stage.texts().contains("January 2027"), "the title follows")


func test_the_calendar_stands_alone_and_escape_goes_home() -> void:
	var stage := await _calendar()
	var texts := stage.texts()
	check(not texts.contains("Ask your coach…") and not texts.contains("THIS WEEK"), "nothing beside it")
	stage.key(KEY_ESCAPE)
	await stage.frames()
	equal(stage.shell.screen_name, "home", "Escape goes home")


func test_the_coach_is_asked_about_a_ride_from_the_calendar() -> void:
	var stage := await _calendar()
	var card: SessionCard = stage.shell.find_children("*", "BaseButton", true, false).filter(
		func(n: Node) -> bool: return n is SessionCard and (n as SessionCard).card.get("ride") != null)[0]
	card.pressed.emit()
	await stage.frames(6)
	check(stage.press("Ask your coach about this ride") or stage.press("Ask the coach about this ride"),
		"the pop-up's way to the coach")
	await stage.frames(6)
	equal(stage.shell.screen_name, "calendar", "still on the calendar")
	check(stage.shell.popover == null, "the pop-up is out of the way")
	equal(stage.shell.coach_open, true, "with the panel open")
	var asked: Array = stage.fixture.chat().commands.filter(
		func(c: Variant) -> bool: return c is Dictionary and c.has("ask_about"))
	equal(asked.map(func(c: Dictionary) -> String: return str(c.ask_about.subject.page)), ["ride"],
		"and told which ride")
	check(asked.is_empty() or asked[0].ask_about.subject.has("id"), "by its id")


func test_narrow_windows_keep_the_calendar_usable() -> void:
	for case in [[Vector2i(1440, 900), 150], [Vector2i(1280, 720), 175], [Vector2i(1280, 720), 100]]:
		var stage := await _calendar(case[0])
		stage.fixture.set_setting("interface.zoom", case[1])
		await stage.frames(6)
		var day: Control = stage.shell.find_children("*", "PanelContainer", true, false).filter(
			func(n: Node) -> bool: return n.has_meta("date"))[0]
		check(day.size.x >= 85, "day columns at %s %d%%: %d" % [case[0], case[1], day.size.x])
