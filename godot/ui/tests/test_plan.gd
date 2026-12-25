extends TestCase
## The plan page: every week a button that opens it, the open week's days, what
## the coach proposes for the plan, and the way to the coach.


func _at(window := Vector2i(1440, 900), theme := "dark") -> Stage:
	var stage := await open(window, "mockup", "ready", theme)
	Season.set_up(stage)
	stage.shell.go("plan")
	await stage.frames(6)
	return stage


func _sent(stage: Stage) -> Array:
	return stage.fixture.sent.map(func(command: Dictionary) -> String: return command.keys()[0])


func _buttons(stage: Stage) -> Array:
	return stage.shell.screen.find_children("Week *", "Button", true, false)


func test_the_calendar_s_goal_leads_to_the_plan_and_back() -> void:
	var stage := await open()
	check(stage.press("Open the plan"), "the way in is on the goal")
	await stage.frames(6)
	equal(stage.shell.screen_name, "plan", "the plan")
	check("open_plan_week" in _sent(stage), "this week is asked for")
	check(stage.press("‹ Calendar"), "back")
	await stage.frames(4)
	equal(stage.shell.screen_name, "home", "the calendar")
	check("close_plan_week" in _sent(stage), "the week is put away")


func test_every_week_is_a_button_that_opens_it() -> void:
	var stage := await _at()
	equal(_buttons(stage).size(), 17, "a bar for each week")
	for words: String in ["We Ride Flanders 160 km", "Week 3 of 17", "This week · Restart", "Sweet spot 3 × 12"]:
		check(stage.texts().contains(words) or _cards(stage).has(words), "it shows %s" % words)
	var before := stage.fixture.sent.size()
	(_buttons(stage)[8] as Button).pressed.emit()
	await stage.frames(3)
	equal(stage.fixture.sent.slice(before), [{"open_plan_week": {"date": "2027-02-01"}}], "the week's offer")
	Season.set_up(stage, "2027-02-01")
	await stage.frames(4)
	check(stage.texts().contains("Week 9 of 17") and stage.texts().contains("Build"), "that week is shown")


func _cards(stage: Stage) -> Array:
	return stage.shell.screen.find_children("*", "BaseButton", true, false).filter(
		func(node: Node) -> bool: return node is SessionCard).map(
		func(node: Node) -> String: return str((node as SessionCard).card.title))


func test_what_the_coach_proposes_for_the_plan_is_answered_there() -> void:
	var stage := await _at()
	var proposals: Array = stage.fixture.object_of("proposals").pending
	var about := proposals.filter(func(one: Dictionary) -> bool: return one.is_about_plan)
	equal(stage.shell.screen.find_children("*", "PanelContainer", true, false).filter(
		func(node: Node) -> bool: return node is ProposalPanel).size(), about.size(), "only those about the plan")
	check(stage.press("Apply") or stage.press("Accept"), "answered here")
	await stage.frames(3)
	check("accept" in _sent(stage), "sent")


func test_asking_for_a_change_opens_the_coach() -> void:
	var stage := await _at()
	check(stage.press("Ask the coach to change this plan"), "asked")
	await stage.frames(6)
	equal(stage.shell.screen_name, "home", "at the coach")
	check(stage.shell.screen.get("coach_open") == true, "the panel")
	check(stage.shell.chat.draft.contains("Ronde van Vlaanderen"), "what it is about")


func test_the_rules_can_be_read_in_full() -> void:
	var stage := await _at(Vector2i(1280, 720), "light")
	check(stage.press("Read all"), "offered")
	await stage.frames(3)
	check(stage.texts().contains("If the watts of the last effort cannot be held"), "all of them")


func test_a_planned_card_opens_the_calendar_s_pop_up() -> void:
	var stage := await _at()
	Season.set_up(stage, "2027-02-01")
	await stage.frames(4)
	var cards := stage.shell.screen.find_children("*", "BaseButton", true, false).filter(
		func(node: Node) -> bool: return (node is SessionCard and (node as SessionCard).card.get("ride") == null
			and "move" in (node as SessionCard).card.get("actions", [])))
	check(not cards.is_empty(), "a session still to do")
	if cards.is_empty():
		return
	var card: Dictionary = (cards[0] as SessionCard).card
	(cards[0] as SessionCard).pressed.emit()
	await stage.frames(4)
	check(stage.texts().contains("Workout profile") or stage.texts().contains(str(card.facts_text)), "its workout")
	check(stage.press("Skip"), "what the core offers")
	await stage.frames(3)
	equal(stage.fixture.sent.back(), {"skip_session": {"id": card.session}}, "sent")


func test_the_plan_s_rare_actions_are_slim_and_delete_asks_first() -> void:
	var stage := await _at()
	var delete: Button
	for button: Button in stage.shell.screen.find_children("*", "Button", true, false):
		if button.text in ["Export", "Put aside", "Delete"]:
			equal(button.theme_type_variation, &"Link", "%s is quiet" % button.text)
			if button.text == "Delete":
				delete = button
	check(delete != null, "offered")
	var before := stage.fixture.sent.size()
	check(stage.press("Delete"), "pressed")
	await stage.frames(3)
	check(stage.texts().contains("Its workouts and the sessions still to do go with it."), "asked in the core's words")
	equal(stage.fixture.sent.size(), before, "nothing sent yet")
	check(stage.press("Cancel"), "not after all")
	await stage.frames(3)
	check(stage.press("Delete"), "again")
	await stage.frames(3)
	check(stage.press("Delete"), "yes")
	await stage.frames(3)
	equal(stage.fixture.sent.slice(before).map(func(command: Dictionary) -> String: return command.keys()[0]),
		["delete_plan"], "sent once")


func test_an_export_is_offered_under_the_core_s_name() -> void:
	var stage := await _at()
	stage.shell.screen.call("_heard", "export", {"ok": true, "answer": {"text": "{}"}})
	await stage.frames(3)
	var dialogs := stage.shell.screen.find_children("*", "FileDialog", true, false)
	dialogs.append_array(stage.shell.screen.get_children(true).filter(
		func(node: Node) -> bool: return node is FileDialog))
	check(not dialogs.is_empty(), "asked where to")
	if not dialogs.is_empty():
		equal((dialogs[0] as FileDialog).current_file, "We Ride Flanders 160 km.json", "the name")
		(dialogs[0] as FileDialog).hide()


func test_without_a_plan_it_says_so() -> void:
	var stage := await _at()
	stage.fixture.set_area("plan", {"active": null, "plans": []})
	await stage.frames(4)
	check(stage.texts().contains("No plan is followed"), "said")
