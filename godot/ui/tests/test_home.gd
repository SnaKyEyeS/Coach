extends TestCase


func test_calendar_shows_the_weeks_in_order_with_today() -> void:
	var stage := await open()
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


func test_the_side_column() -> void:
	var stage := await open()
	var texts := stage.texts()
	for wanted in ["NEXT SESSION · FRI 25 DEC", "Today's session is done", "Sweet spot 3 × 12 min",
			"Sat 3 Apr 2027 · in 101 days", "Week 3 of 17 of the active plan", "Ask your coach…"]:
		check(texts.contains(wanted), wanted)


func test_popover_opens_and_closes_by_escape_and_outside_click() -> void:
	var stage := await open()
	var card: SessionCard = stage.shell.find_children("*", "BaseButton", true, false).filter(
		func(n: Node) -> bool: return n is SessionCard and n.opens())[0]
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


func test_a_planned_card_opens_nothing() -> void:
	var stage := await open()
	var card: SessionCard = stage.shell.find_children("*", "BaseButton", true, false).filter(
		func(n: Node) -> bool: return n is SessionCard and not n.opens())[0]
	card.pressed.emit()
	await stage.frames()
	check(stage.shell.popover == null, "no popover")


func test_ride_leads_to_before_the_ride() -> void:
	var stage := await open()
	check(stage.press("Ride"), "the Ride button")
	await stage.frames()
	equal(stage.shell.screen_name, "start", "the screen")
	equal(stage.fixture.sent[0].keys()[0], "choose", "the session is chosen first")


func test_month_navigation_asks_the_core() -> void:
	var stage := await open()
	var next: Button = stage.shell.find_children("*", "Button", true, false).filter(
		func(n: Node) -> bool: return n.tooltip_text == "Next month")[0]
	next.pressed.emit()
	await stage.frames()
	equal(stage.fixture.sent[-1], {"show_weeks": {"from": "2026-12-28", "weeks": 6}}, "weeks of January")
	check(stage.texts().contains("January 2027"), "the title follows")


func test_coach_panel_streams_and_offers_a_proposal() -> void:
	var stage := await open()
	stage.fixture.chat_source().delay = 0.0
	stage.press("How was last week?")
	await stage.frames()
	check(stage.texts().contains("Ask about your week"), "the panel is open and empty")
	stage.shell.chat.ask("I can't ride on Friday.")
	await stage.frames()
	var texts := stage.texts()
	check(texts.contains("Monday") and not texts.contains("**"), "the answer as rich text")
	check(texts.contains("Read your calendar"), "the tool line")
	check(texts.contains("PROPOSED CHANGES"), "the proposal")
	check(stage.press("Apply"), "Apply")
	await stage.frames()
	equal(stage.fixture.sent[-1].keys()[0], "accept", "accepted")
	check(stage.texts().contains("Applied."), "and says so")
	stage.key(KEY_ESCAPE)
	await stage.frames()
	check(stage.texts().contains("NEXT SESSION"), "Escape gives the side column back")


func test_narrow_windows_keep_the_calendar_usable() -> void:
	for case in [[Vector2i(1440, 900), 150], [Vector2i(1280, 720), 175], [Vector2i(1280, 720), 100]]:
		var stage := await open(case[0])
		stage.fixture.set_setting("interface.zoom", case[1])
		await stage.frames(6)
		var day: Control = stage.shell.find_children("*", "PanelContainer", true, false).filter(
			func(n: Node) -> bool: return n.has_meta("date"))[0]
		check(day.size.x >= 85, "day columns at %s %d%%: %d" % [case[0], case[1], day.size.x])
		stage.press("How was last week?")
		await stage.frames(4)
		var panel: Array = stage.shell.find_children("*", "LineEdit", true, false)
		check(panel.size() == 1 and panel[0].size.x > 250, "the coach input has room")
		var days := stage.shell.find_children("*", "PanelContainer", true, false).filter(
			func(n: Node) -> bool: return n.has_meta("date"))
		check(days.is_empty() or days[0].size.x >= 85, "no squeeze with the coach open")
