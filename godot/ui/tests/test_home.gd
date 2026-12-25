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
			"Sat 3 Apr 2027 · in 101 days", "Week 3 of 17", "Ask your coach…"]:
		check(texts.contains(wanted), wanted)


func test_the_popover_is_in_the_middle_of_the_window() -> void:
	for window in [Vector2i(1280, 720), Vector2i(1920, 1080), Vector2i(1280, 1400)]:
		var stage := await open(window)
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
	var stage := await open()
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
	var stage := await open()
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
	stage.press("Move")
	await stage.frames()
	var days := stage.shell.popover.find_child("Days", true, false)
	(days.get_child(2) as Button).pressed.emit()
	await stage.frames()
	equal(stage.fixture.sent[-1].move_session.to, Dates.add_days(stage.core.object("calendar").today, 2), "to that day")


func test_ride_leads_to_before_the_ride() -> void:
	var stage := await open()
	(stage.find_text("Ride", stage.shell.screen) as BaseButton).pressed.emit()
	await stage.frames()
	equal(stage.shell.screen_name, "start", "the screen")
	equal(stage.fixture.sent[0].keys()[0], "choose", "the session is chosen first")


func test_month_navigation_asks_the_core() -> void:
	var stage := await open()
	var next: Button = stage.shell.find_children("*", "Button", true, false).filter(
		func(n: Node) -> bool: return (n as Control).tooltip_text == "Next month")[0]
	next.pressed.emit()
	await stage.frames()
	equal(stage.fixture.sent[-1], {"show_month": {"of": "2027-01-01"}}, "the month the core names")
	check(stage.texts().contains("January 2027"), "the title follows")


func test_coach_panel_streams_and_offers_a_proposal() -> void:
	var stage := await open()
	stage.fixture.chat().delay = 0.0
	stage.press("How was last week?")
	await stage.frames()
	check(stage.texts().contains("3 × 10 went as planned"), "the panel opens the last conversation")
	stage.shell.chat.ask("I can't ride on Friday.")
	await stage.frames()
	var texts := stage.texts()
	check(texts.contains("Monday") and not texts.contains("**"), "the answer as rich text")
	check(texts.contains("Reading your calendar"), "the tool line")
	check(texts.contains("PROPOSED CHANGES"), "the proposal")
	check(stage.press("Apply"), "Apply")
	await stage.frames()
	equal(stage.fixture.sent[-1].keys()[0], "accept", "accepted")
	check(stage.texts().contains("Applied."), "and says so")
	stage.key(KEY_ESCAPE)
	await stage.frames()
	check(stage.texts().contains("NEXT SESSION"), "Escape gives the side column back")


## The panel open, with the coach playing `script`, and a question asked.
func _asked(script: String, readiness := "ready") -> Stage:
	var stage := await open()
	var coach := stage.fixture.chat()
	coach.delay = 0.0
	coach.script_name = script
	coach.readiness = readiness
	stage.press("How was last week?")
	await stage.frames(4)
	if readiness == "ready":
		stage.shell.chat.ask("I can't ride on Friday.")
		await stage.frames(4)
	return stage


func test_the_coach_is_checked_when_the_panel_opens() -> void:
	for kind in ["not_installed", "not_logged_in"]:
		var stage := await _asked("answer", kind)
		var coach := stage.fixture.chat()
		check("check_status" in coach.commands, "check_status is told")
		var texts := stage.texts()
		var told := "terminal" if kind == "not_installed" else "button below"
		check(texts.contains("Check again") and texts.contains(told), "%s says what to do, honestly" % kind)
		check((stage.find_text("→") as BaseButton).disabled, "nothing can be sent")
		coach.readiness = "ready"
		stage.press("Check again")
		await stage.frames(4)
		check(not stage.texts().contains("Check again") and not (stage.find_text("→") as BaseButton).disabled, "and then it can")


func test_what_a_waiting_proposal_would_do_unfolds() -> void:
	var stage := await _asked("waiting")
	await stage.frames(3)
	check(stage.press("See what it changes"), "the details are offered")
	await stage.frames()
	var texts := stage.texts()
	check(texts.contains("Sweet spot 3 × 12") and texts.contains("was Fri 25 Dec"), "the sessions")
	check(texts.contains("7 h 00 · load 325"), "the week as it would be")
	check(stage.press("Hide the details"), "and fold again")


func test_a_failure_offers_its_remedy() -> void:
	var stage := await _asked("no_model")
	var before := stage.fixture.sent.size()
	check(stage.press("Sonnet") or stage.press("sonnet"), "the models are offered")
	await stage.frames()
	check(stage.fixture.sent.size() > before and stage.fixture.sent[-1].has("set_setting"), "and chosen")
	stage = await _asked("no_plan")
	check(stage.texts().contains("billing"), "words where the app can do nothing")


func test_the_panel_shows_its_end() -> void:
	var stage := await open()
	stage.fixture.set_setting("interface.zoom", 150)
	stage.fixture.chat().delay = 0.0
	stage.press("How was last week?")
	await stage.frames()
	stage.fixture.chat().readiness = "not_logged_in"
	stage.shell.chat.ask("I can't ride on Friday.")
	await stage.frames()
	stage.shell.chat.check()
	await stage.frames(8)
	var button := stage.find_text("Check again")
	var parent := button.get_parent() if button else null
	while parent and not parent is ScrollContainer:
		parent = parent.get_parent()
	var scroll := parent as ScrollContainer
	check(scroll != null and scroll.get_global_rect().grow(1).encloses(button.get_global_rect()),
		"what was said last is in view")


func test_a_coach_that_stops_is_said_once() -> void:
	var stage := await _asked("waiting")
	stage.fixture.coach_stops()
	await stage.frames(6)
	equal(stage.texts().count("chat stopped unexpectedly"), 1, "once in the panel")
	check(not stage.shell.chat.is_busy, "no answer is waited for")
	check(stage.find_text("Send again") == null, "sending again would not help")
	check((stage.find_text("→") as BaseButton).disabled, "nothing can be sent")
	stage.press("Start it again")
	await stage.frames(5)
	equal(stage.fixture.restarted, ["chat"] as Array[String], "the host is asked")
	check(not stage.texts().contains("stopped unexpectedly"), "and it is over when the core says so")
	stage.fixture.coach_stops()
	await stage.frames(5)
	stage.press("×")
	await stage.frames()
	check(stage.texts().contains("chat stopped unexpectedly"), "and on the home card, the panel closed")


func _signed_out() -> Stage:
	var stage := await _asked("answer", "not_logged_in")
	await stage.frames(4)
	return stage


func test_signing_in_from_the_panel() -> void:
	var stage := await _signed_out()
	var system := stage.fixture.object_of("system").duplicate(true)
	system.coach_text = "The core's words: run \"claude auth login\" in a terminal."
	stage.fixture.set_area("system", system)
	await stage.frames(4)
	check(stage.texts().contains("The core's words"), "what the core says is shown")
	check(stage.texts().contains("claude auth login"), "the terminal stays said")
	stage.press("Sign in")
	await stage.frames(5)
	check(stage.texts().contains("https://claude.example/oauth?state=abc"), "the address can be read")
	stage.press("Cancel")
	await stage.frames(5)
	check(stage.texts().contains("You cancelled the sign-in."), "cancelling is said")
	stage.press("Sign in")
	await stage.frames(5)
	stage.shell.chat.code_draft = "wrong"
	stage.press("Send code")
	await stage.frames(8)
	check(stage.texts().contains("still not signed in"), "a wrong code is said")
	stage.press("Sign in")
	await stage.frames(5)
	stage.shell.chat.code_draft = "right-code"
	stage.press("Send code")
	await stage.frames(8)
	check(stage.texts().contains("You are signed in."), "and so is success")
	check(stage.find_text("Sign in") == null, "nothing keeps the coach away")


func test_an_answer_can_be_stopped() -> void:
	var stage := await _asked("quiet")
	check(stage.texts().contains("Connecting to your coach…") or stage.texts().contains("Thinking…"), "it waits")
	check(stage.press("Stop"), "Stop")
	await stage.frames()
	equal(stage.fixture.chat().commands[-1], "cancel", "cancel is told")
	check(stage.texts().contains("You stopped the answer."), "and said")
	check(stage.find_text("Stop") == null, "Send is back")


func test_a_proposal_waits_while_the_coach_waits() -> void:
	var stage := await _asked("waiting")
	var texts := stage.texts()
	check(texts.contains("Waiting for your answer"), "the tool line says who is waited for")
	check(texts.contains("PROPOSED CHANGES") and texts.contains("Decline"), "with its answers")


func test_a_change_made_freely_can_be_undone() -> void:
	var stage := await _asked("free")
	check(stage.texts().contains("Done by your coach."), "shown as done")
	check(stage.press("Undo"), "Undo")
	await stage.frames(4)
	equal(stage.fixture.sent[-1].keys()[0], "undo", "undo is sent")
	check(stage.texts().contains("Undone"), "and shown")


func test_a_failure_is_said_once_and_can_be_retried() -> void:
	var stage := await _asked("usage_limit")
	equal(stage.texts().count("reached the limit"), 1, "once")
	stage.fixture.chat().script_name = "answer"
	check(stage.press("Send again"), "Send again")
	await stage.frames(4)
	check(stage.texts().contains("Reading your calendar"), "it answers")


func test_missed_events_are_made_good_by_reading_again() -> void:
	var stage := await _asked("answer")
	var coach := stage.fixture.chat()
	coach.commands.clear()
	stage.fixture.events_missed.emit()
	await stage.frames(4)
	equal(coach.commands[0].keys()[0], "open", "the conversation is read again")
	check(not stage.shell.chat.is_busy, "nothing is left waiting")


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


func test_a_tool_that_waits_says_so_and_then_how_it_ended() -> void:
	var stage := await _asked("waiting")
	check(stage.texts().contains("Proposing a change · Waiting for your answer"), "as it waits")
	stage = await _asked("answer")
	check(stage.texts().contains("Proposed a change") and not stage.texts().contains("Waiting for your"),
		"once it has returned")


func test_a_limit_says_when_and_a_fault_of_the_service_can_be_tried_again() -> void:
	var stage := await _asked("usage_limit")
	check(stage.texts().contains("You can ask again after Wed 23 Dec, 07:53."), "the core's moment")
	check(stage.find_text("Send again") != null, "and the question can go again")
	stage = await _asked("service")
	var before := stage.fixture.chat().commands.size()
	check(stage.press("Try again"), "the core's offer")
	await stage.frames(4)
	check(stage.fixture.chat().commands.size() > before, "asked again")
