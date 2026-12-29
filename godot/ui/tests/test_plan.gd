extends TestCase
## The page of one plan: every week a button that opens it, the open week's days,
## what the coach proposes for the plan, and what a followed and another show.


## The page of the plan of this name, opened as from the list.
func _at(name_of := "Ronde van Vlaanderen 160 km", window := Vector2i(1440, 900), theme := "dark") -> Stage:
	var stage := await open(window, "mockup", "ready", theme)
	for plan: Dictionary in stage.fixture.object_of("plan").plans:
		if plan.name == name_of:
			stage.shell.go("plan", {"open": {"open_plan": {"id": plan.id}}})
	await stage.frames(8)
	return stage


func _plan(stage: Stage) -> Dictionary:
	return stage.fixture.object_of("open_plan").plan


func _sent(stage: Stage) -> Array:
	return stage.fixture.sent.map(func(command: Dictionary) -> String: return command.keys()[0])


func _bars(stage: Stage) -> Array:
	return stage.shell.screen.find_children("Week *", "Button", true, false)


func _cards(stage: Stage) -> Array:
	return stage.shell.screen.find_children("*", "BaseButton", true, false).filter(
		func(node: Node) -> bool: return node is SessionCard)


func test_leaving_puts_the_plan_away() -> void:
	var stage := await _at()
	check(stage.press("‹ Plans"), "back")
	await stage.frames(4)
	equal(stage.shell.screen_name, "plans", "the list")
	check("close_plan" in _sent(stage), "the plan is put away")


func test_every_week_is_a_button_that_opens_it() -> void:
	var stage := await _at()
	equal(_bars(stage).size(), 17, "a bar for each week")
	for words: Variant in [_plan(stage).name, _plan(stage).facts_text, _plan(stage).week.heading_text,
			_plan(stage).week.about_text, _plan(stage).week.totals_text]:
		check(stage.texts().contains(str(words)), "it shows %s" % words)
	equal(_cards(stage).size(), _plan(stage).week.days.reduce(
		func(sum: int, day: Dictionary) -> int: return sum + day.sessions.size(), 0), "a card for each session")
	var before := stage.fixture.sent.size()
	(_bars(stage)[8] as Button).pressed.emit()
	await stage.frames(6)
	equal(stage.fixture.sent.slice(before), [{"open_plan_week": {"week": 9.0}}], "the week's offer")
	check(stage.texts().contains(str(_plan(stage).week.heading_text)) and int(_plan(stage).week.week) == 9,
		"that week is shown")


func test_a_plan_that_is_not_followed_shows_no_date() -> void:
	var stage := await _at("Base, 8 weeks")
	var months := RegEx.create_from_string("\\b\\d{1,2} (Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\\b")
	check(months.search(stage.texts()) == null, "no date: " + stage.texts())
	check(stage.texts().contains("Tuesday") and stage.texts().contains("Week 1"), "days and weeks by name")
	check(stage.press("Follow this plan…"), "to be followed")
	await stage.frames(6)
	equal(_sent(stage).back(), "preview_follow", "asked")
	check(stage.shell.popover != null, "the dialog")


func test_a_followed_plan_has_no_way_to_follow_it() -> void:
	var stage := await _at()
	check(stage.find_text("Follow this plan…") == null, "it is followed")


func test_a_session_that_is_on_no_calendar_is_read() -> void:
	var stage := await _at("Base, 8 weeks")
	var card := _cards(stage)[0] as SessionCard
	var title := str(card.card.title)
	card.grab_focus()
	stage.key(KEY_ENTER)
	await stage.frames(4)
	check(stage.shell.popover != null and stage.texts().contains(title), "what the plan says of it")
	stage.key(KEY_ESCAPE)
	await stage.frames(4)
	check(stage.shell.popover == null, "Escape closes it")


func test_what_the_coach_proposes_for_the_plan_is_answered_there() -> void:
	var stage := await _at()
	var proposals: Array = stage.fixture.object_of("proposals").pending
	var about := proposals.filter(func(one: Dictionary) -> bool: return _plan(stage).id in one.plans)
	equal(about.size(), 1, "one of the sample is about this plan")
	equal(stage.shell.screen.find_children("*", "PanelContainer", true, false).filter(
		func(node: Node) -> bool: return node is ProposalPanel).size(), about.size(), "only those about the plan")
	check(stage.press("Apply"), "answered here")
	await stage.frames(3)
	check("accept" in _sent(stage), "sent")


## What the card says a proposal would do is of the calendar as it is: it is
## asked again when that or the plan changes.
func test_what_a_proposal_would_do_is_shown_there_and_asked_again() -> void:
	var stage := await _at()
	var about: Array = stage.fixture.object_of("proposals").pending.filter(
		func(one: Dictionary) -> bool: return _plan(stage).id in one.plans)
	var id := str(about[0].id)
	await stage.frames(3)
	check(stage.press("See what it changes"), "the preview is offered")
	await stage.frames(3)
	equal(stage.shell.screen.find_children("*", "VBoxContainer", true, false).filter(
		func(node: Node) -> bool: return node is ProposalPreview).size(), 1, "and unfolded")
	var asked := func() -> int: return stage.fixture.chat().commands.filter(
		func(command: Variant) -> bool: return command is Dictionary and command.has("preview")).size()
	for area: String in ["calendar", "open_plan"]:
		var before: int = asked.call()
		stage.fixture.set_area(area, stage.fixture.object_of(area))
		await stage.frames(3)
		check(asked.call() > before, "asked again when %s changes" % area)
	check(stage.shell.chat.previews.has(id), "it stays up meanwhile")


func test_another_plan_does_not_show_them() -> void:
	var stage := await _at("Base, 8 weeks")
	check(stage.shell.screen.find_children("*", "PanelContainer", true, false).filter(
		func(node: Node) -> bool: return node is ProposalPanel).is_empty(), "not about it")


func test_asking_for_a_change_opens_the_coach() -> void:
	var stage := await _at()
	check(stage.press("Ask the coach to change this plan"), "asked")
	await stage.frames(6)
	equal(stage.shell.screen_name, "plan", "still on the plan")
	check(stage.shell.coach_open, "the panel")
	equal(stage.shell.chat.draft, "", "nothing written for him")
	var looking: Array = stage.fixture.chat().commands.filter(
		func(c: Variant) -> bool: return c is Dictionary and c.has("looking"))
	equal(looking[-1].looking, {"at": {"page": "plan"}}, "the page is told")


func test_the_notes_can_be_read_in_full() -> void:
	var stage := await _at("Ronde van Vlaanderen 160 km", Vector2i(1280, 720), "light")
	check(stage.press("Read all"), "offered")
	await stage.frames(3)
	check(stage.texts().contains("If the watts of the last effort cannot be held"), "all of them")


func test_a_planned_card_opens_the_calendar_s_pop_up() -> void:
	var stage := await _at()
	var cards := _cards(stage).filter(func(node: SessionCard) -> bool:
		return node.card.get("ride") == null and "skip" in node.card.get("actions", []))
	check(not cards.is_empty(), "a session still to do")
	if cards.is_empty():
		return
	var card: Dictionary = (cards[0] as SessionCard).card
	(cards[0] as SessionCard).pressed.emit()
	await stage.frames(4)
	check(stage.press("Skip"), "what the core offers")
	await stage.frames(3)
	equal(stage.fixture.sent.back(), {"skip_session": {"id": card.session}}, "sent")


func test_the_menu_at_the_name_is_that_of_the_list_without_open() -> void:
	var stage := await _at()
	(stage.shell.screen.find_child("More", true, false) as Button).pressed.emit()
	await stage.frames(3)
	check(stage.find_text("Stop following", stage.shell.popover) != null, "stop")
	check(stage.find_text("Delete", stage.shell.popover) != null, "delete")
	check(stage.find_text("Open", stage.shell.popover) == null, "it is open")


func test_stopping_from_the_page_shows_it_stopped() -> void:
	var stage := await _at()
	(stage.shell.screen.find_child("More", true, false) as Button).pressed.emit()
	await stage.frames(3)
	check(stage.press("Stop following"), "chosen")
	await stage.frames(3)
	check(stage.press("Stop following"), "asked, and yes")
	await stage.frames(8)
	check(stage.find_text("Follow this plan…") != null, "to be followed again")


func test_a_plan_that_is_deleted_leaves_the_list() -> void:
	var stage := await _at()
	stage.fixture.set_area("open_plan", {"plan": null})
	await stage.frames(8)
	equal(stage.shell.screen_name, "plans", "the list")
