extends TestCase
## What the core says is shown as it says it: nothing matched, converted or
## worded again where the core can give it.


func test_the_coach_s_working_line_is_the_text_as_it_comes() -> void:
	var stage := await open()
	stage.fixture.chat().delay = 0.0
	stage.fixture.chat().script_name = "quiet"
	stage.shell.toggle_coach(true)
	await stage.frames(8)
	stage.shell.chat.ask("A question")
	stage.fixture.chat()._say({"working": {"conversation": stage.fixture.chat().ID,
		"working": {"text": "A label (waiting for you)", "waits": false}}})
	await stage.frames(5)
	check(stage.find_text("A label (waiting for you)") != null, "not edited")


func test_the_intensity_of_a_ride_is_the_core_s_text() -> void:
	var stage := await open()
	var Popover_ := load("res://ui/components/session_popover.gd") as GDScript
	var review: Dictionary = stage.core.object("review")
	var ride: Dictionary = review.open if review.get("open") else stage.fixture._data.reviews.values()[0]
	ride = ride.duplicate(true)
	ride.figures.intensity = 0.7621
	ride.figure_list = ride.figure_list.filter(func(line: Dictionary) -> bool: return line.key != "intensity")
	var shown: Control = Popover_.new(ride)
	stage.shell.add_child(shown)
	await stage.frames(3)
	check(not stage.texts().contains("% of FTP"), "nothing is computed from the fraction")
	shown.queue_free()
	ride.figure_list.append({"key": "intensity", "name": "Intensity", "value": 0.7621, "text": "76 % of FTP"})
	shown = Popover_.new(ride)
	stage.shell.add_child(shown)
	await stage.frames(3)
	check(stage.texts().contains("Intensity"), "shown once the core says it")
	var figure := shown.find_children("*", "Control", true, false).filter(
		func(n: Node) -> bool: return "value" in n and str(n.get("value")) == "76 % of FTP")
	equal(figure.size(), 1, "the core's words")


func test_the_month_shown_survives_leaving_the_calendar() -> void:
	var stage := await open()
	stage.shell.go("calendar")
	await stage.frames(3)
	var next := stage.shell.find_children("*", "Button", true, false).filter(
		func(b: Button) -> bool: return b.tooltip_text == "Next month")
	(next[0] as Button).pressed.emit()
	await stage.frames(5)
	check(stage.texts().contains("January 2027"), "the next month")
	stage.shell.go("rider")
	await stage.frames(3)
	stage.shell.go("calendar")
	await stage.frames(5)
	check(stage.texts().contains("January 2027"), "still its title")
	stage.press("Today")
	await stage.frames(5)
	check(stage.texts().contains("December 2026"), "back to this week")
	var sent := stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has("show_month"))
	equal(sent.map(func(c: Dictionary) -> String: return c.show_month.of), ["2027-01-01"], "the core's next month")


func test_a_conversation_that_is_too_long_offers_a_new_one() -> void:
	var stage := await open()
	var panel := load("res://ui/components/coach_panel.gd") as GDScript
	var made: Control = panel.new(stage.core, stage.shell.chat)
	var shown: Control = made._failure({"who": "app", "text": "Too many tool calls.", "kind": "too_much",
		"offers": [stage.fixture._chat.offer_of("begin_anew", "Start a new conversation")]}, true)
	var buttons := shown.find_children("*", "Button", true, false)
	equal(buttons.map(func(b: Button) -> String: return b.text), ["Start a new conversation"], "one button")
	stage.fixture._chat.commands.clear()
	(buttons[0] as Button).pressed.emit()
	await stage.frames(3)
	check(stage.fixture._chat.commands.has("new"), "sends new")
	shown.free()
	made.free()


func test_an_expired_proposal_does_not_read_as_waiting() -> void:
	var stage := await open()
	var card := ProposalPanel.new({"id": "p", "status": "expired", "status_text": "Expired.",
		"lines": [{"text": "Easy spin"}], "changes": []}, "coach")
	stage.shell.add_child(card)
	await stage.frames(2)
	var texts := card.find_children("*", "Label", true, false).map(func(l: Label) -> String: return l.text)
	check("Expired." in texts, "the core's words")
	check(not "PROPOSED CHANGES" in texts and not "Proposed changes" in texts, "not as waiting")
	equal(card.find_children("*", "Button", true, false).size(), 0, "nothing to answer")
	card.queue_free()


func test_what_a_newer_proposal_took_is_struck_through_in_its_place() -> void:
	var stage := await open()
	for style in ["coach", "profile"]:
		var card := ProposalPanel.new({"id": "p", "status": "pending", "evidence": [], "reason": "",
			"lines": [{"text": "Easy hour is added", "date_text": "Wed 30 Dec"}],
			"fallen": [{"place": 0, "because_text": "Replaced by a newer proposal",
				"line": {"text": "Endurance moves to Tue 29 Dec", "date_text": "Thu 24 Dec"}}],
			"offers": []}, style)
		stage.shell.add_child(card)
		await stage.frames(2)
		var struck := card.find_children("*", "RichTextLabel", true, false)
		equal(struck.map(func(l: RichTextLabel) -> String: return l.get_parsed_text()),
			["Endurance moves to Tue 29 Dec"], style + ": the line that fell")
		var texts := card.find_children("*", "Label", true, false).map(func(l: Label) -> String: return l.text)
		check("Replaced by a newer proposal" in texts, style + ": and why")
		var drawn := struck[0] as RichTextLabel
		check(drawn.is_visible_in_tree() and drawn.size.y > 10.0, style + ": it has room")
		card.queue_free()


func test_mirroring_the_calendar_is_asked_first() -> void:
	var stage := await open()
	var settings: Dictionary = stage.core.object("settings").duplicate(true)
	settings.items.append({"key": "sync.calendar", "label": "Mirror the calendar", "help": "", "section": "intervals.icu",
		"form_kind": "toggle", "default": false, "value": false, "is_set": false, "unavailable_text": null,
		"confirm_text": "Send 72 planned sessions now?"})
	stage.fixture.set_area("settings", settings)
	stage.shell.go("settings")
	await stage.frames(5)
	var on: Array = stage.shell.find_children("*", "BaseButton", true, false).filter(
		func(b: BaseButton) -> bool: return str(b.get_meta("focus_key", "")) == "sync.calendar=true")
	equal(on.size(), 1, "the switch")
	if on.is_empty():
		return
	var sent := func() -> int:
		return stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has("set_setting")).size()
	(on[0] as BaseButton).pressed.emit()
	await stage.frames(3)
	check(stage.texts().contains("Send 72 planned sessions now?"), "the core's question")
	equal(sent.call(), 0, "nothing sent yet")
	stage.press("Yes, send them")
	await stage.frames(3)
	equal(sent.call(), 1, "sent once answered")


func test_a_card_shows_what_would_be_accepted() -> void:
	var stage := await open()
	var card := ProposalPanel.new({"id": "p", "status": "pending", "warnings": ["That day has passed."],
		"changes": [], "lines": [{"text": "Sweet spot changes: its notes", "workout": null,
			"fields": [{"name": "Notes", "before": "easy", "after": null, "text": "Notes: easy → nothing"}]}]}, "coach")
	stage.shell.add_child(card)
	await stage.frames(2)
	var texts := card.find_children("*", "Label", true, false).map(func(l: Label) -> String: return l.text)
	check("Notes: easy → nothing" in texts, "the field, before and after: " + str(texts))
	check("That day has passed." in texts, "the warning")
	card.queue_free()


func test_the_backup_is_said_beside_the_data_folder() -> void:
	var stage := await open()
	var system: Dictionary = stage.core.object("system").duplicate(true)
	system.backup_text = "Last copy of your data: today."
	stage.fixture.set_area("system", system)
	stage.shell.go("settings")
	await stage.frames(5)
	check(stage.texts().contains("Last copy of your data: today."), "shown")
