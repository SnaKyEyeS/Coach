extends TestCase
## The list of plans, what is done with a plan from its menu, the dialog of
## following, and the goals on the calendar page.


func _at(window := Vector2i(1280, 720), theme := "light") -> Stage:
	var stage := await open(window, "mockup", "ready", theme)
	stage.shell.go("plans")
	await stage.frames(6)
	return stage


func _plans(stage: Stage) -> Array:
	return stage.fixture.object_of("plan").plans


func _row(stage: Stage, plan: Dictionary) -> Control:
	return stage.shell.screen.find_child("Plan " + str(plan.id), true, false) as Control


func _more(stage: Stage, plan: Dictionary) -> Button:
	return _row(stage, plan).find_child("More", true, false) as Button


func _named(stage: Stage, name_of: String) -> Dictionary:
	for plan: Dictionary in _plans(stage):
		if plan.name == name_of:
			return plan
	return {}


## The entries of the menu that is open, in order.
func _entries(stage: Stage) -> Array:
	return stage.shell.popover.find_children("*", "Button", true, false).filter(
		func(node: Node) -> bool: return str((node as Button).theme_type_variation).begins_with("Entry")).map(
		func(node: Node) -> String: return (node as Button).text)


func _choose(stage: Stage, plan: Dictionary, entry: String) -> void:
	_more(stage, plan).pressed.emit()
	await stage.frames(3)
	check(stage.press(entry), "%s is in the menu" % entry)
	await stage.frames(5)


## The commands sent since there were `since`.
func _since(stage: Stage, since: int) -> Array:
	return stage.fixture.sent.slice(since)


func _dialog(stage: Stage) -> FollowDialog:
	var found := stage.shell.popover.find_children("*", "VBoxContainer", true, false).filter(
		func(node: Node) -> bool: return node is FollowDialog) if stage.shell.popover else []
	return found[0] if not found.is_empty() else null


func test_the_top_bar_leads_to_the_list() -> void:
	var stage := await open()
	check(stage.press("Plans"), "an entry of the top bar")
	await stage.frames(6)
	equal(stage.shell.screen_name, "plans", "the list")


func test_a_row_for_each_plan_in_the_core_s_order_and_words() -> void:
	var stage := await _at()
	var rows := stage.shell.screen.find_children("Plan *", "PanelContainer", true, false)
	equal(rows.map(func(node: Node) -> String: return str(node.name).trim_prefix("Plan ")),
		_plans(stage).map(func(plan: Dictionary) -> String: return str(plan.id)), "one each, in order")
	for plan: Dictionary in _plans(stage):
		var texts := PackedStringArray()
		for label: Label in _row(stage, plan).find_children("*", "Label", true, false):
			texts.append(label.text)
		for words: Variant in [plan.name, plan.state_text, plan.weeks_text, plan.hours_text, plan.goal_text]:
			if words != null and str(words):
				check(str(words) in texts, "%s says %s" % [plan.name, words])
		equal((_row(stage, plan) as PanelContainer).theme_type_variation,
			&"PlanBoxFollowed" if plan.is_followed else &"PlanBox", "%s is marked when followed" % plan.name)
	# The words are the core's: other ones are shown as they are.
	var state: Dictionary = stage.fixture.object_of("plan").duplicate(true)
	state.plans[0].state_text = "Stopped after week 5"
	stage.fixture.set_area("plan", state)
	await stage.frames(4)
	check(stage.texts().contains("Stopped after week 5"), "where it stands")


func test_a_row_opens_its_plan() -> void:
	var stage := await _at()
	var plan := _named(stage, "Base, 8 weeks")
	var before := stage.fixture.sent.size()
	(_row(stage, plan).find_child("Open", true, false) as BaseButton).pressed.emit()
	await stage.frames(6)
	equal(stage.shell.screen_name, "plan", "the plan")
	equal(_since(stage, before), [{"open_plan": {"id": plan.id}}], "asked with the row's offer")
	check(stage.texts().contains("Base, 8 weeks"), "that one")


func test_the_menu_has_the_core_s_offers() -> void:
	var stage := await _at()
	var plan := _named(stage, "Base, 8 weeks")
	_more(stage, plan).pressed.emit()
	await stage.frames(3)
	equal(_entries(stage), plan.offers.map(func(one: Dictionary) -> String: return str(one.label)), "as offered")
	var delete := stage.find_text("Delete", stage.shell.popover) as Button
	equal(delete.theme_type_variation, &"EntryWarning", "what takes away looks so")


func test_duplicate_is_sent_as_offered() -> void:
	var stage := await _at()
	var plan := _named(stage, "Base, 8 weeks")
	var before := stage.fixture.sent.size()
	await _choose(stage, plan, "Duplicate")
	equal(_since(stage, before), [{"duplicate_plan": {"id": plan.id, "name": null}}], "sent")
	check(stage.shell.popover == null, "the menu is gone")


func test_rename_asks_for_the_name() -> void:
	var stage := await _at()
	var plan := _named(stage, "Base, 8 weeks")
	var before := stage.fixture.sent.size()
	await _choose(stage, plan, "Rename")
	var field := stage.shell.popover.find_children("*", "LineEdit", true, false)[0] as LineEdit
	equal(field.text, "Base, 8 weeks", "what it is called")
	field.text = "  Winter  "
	field.text_submitted.emit(field.text)
	await stage.frames(5)
	equal(_since(stage, before), [{"rename_plan": {"id": plan.id, "name": "Winter"}}], "sent")
	check(stage.texts().contains("Winter") and stage.shell.popover == null, "shown, and closed")


func test_stopping_asks_once() -> void:
	var stage := await _at()
	var plan := _named(stage, "Ronde van Vlaanderen 160 km")
	var before := stage.fixture.sent.size()
	await _choose(stage, plan, "Stop following")
	check(stage.texts().contains("unridden sessions leave the calendar. Ridden ones stay."), "the core's words")
	equal(_since(stage, before), [], "nothing sent yet")
	check(stage.press("Cancel"), "not after all")
	await stage.frames(3)
	equal(_since(stage, before), [], "still nothing")
	await _choose(stage, plan, "Stop following")
	check(stage.press("Stop following"), "yes")
	await stage.frames(5)
	equal(_since(stage, before), [{"stop_plan": {"id": plan.id}}], "sent once")
	check(stage.shell.popover == null, "closed")
	check(stage.texts().contains("Stopped after week"), "and shown")


func test_deleting_asks_first() -> void:
	var stage := await _at()
	var plan := _named(stage, "Base, 8 weeks")
	var before := stage.fixture.sent.size()
	await _choose(stage, plan, "Delete")
	equal(_since(stage, before), [], "nothing sent yet")
	check(stage.press("Delete"), "yes")
	await stage.frames(5)
	equal(_since(stage, before), [{"delete_plan": {"id": plan.id}}], "sent once")
	check(_row(stage, plan) == null, "gone")


func test_an_export_is_written_under_the_core_s_name() -> void:
	var stage := await _at()
	var plan := _named(stage, "Base, 8 weeks")
	var before := stage.fixture.sent.size()
	await _choose(stage, plan, "Export")
	equal(_since(stage, before), [{"export_plan": {"id": plan.id}}], "asked for")
	var dialogs: Array = []
	for node in stage.shell.screen.get_children(true):
		if node is PlanActions:
			dialogs = node.get_children().filter(func(child: Node) -> bool: return child is FileDialog)
	equal(dialogs.size(), 1, "asked where to")
	for dialog: FileDialog in dialogs:
		equal(dialog.current_file, str(plan.file_name), "under the core's name")
		dialog.hide()


func test_the_follow_dialog_shows_the_core_s_answer_and_sends_the_choice() -> void:
	var stage := await _at()
	var plan := _named(stage, "Base, 8 weeks")
	var before := stage.fixture.sent.size()
	await _choose(stage, plan, "Follow…")
	equal(_since(stage, before), [{"preview_follow": {"id": plan.id, "starts": null, "ends_on_goal": false,
		"from_week": null}}], "asked with the offer's command")
	var said: Dictionary = _dialog(stage).answer()
	for words: Variant in [said.title_text, said.places_text, said.offer.label]:
		check(stage.texts().contains(str(words)), "it says %s" % words)
	check(stage.shell.popover.find_child("EndOnGoal", true, false) == null, "no goal to end on")
	var lists := stage.shell.popover.find_children("*", "OptionButton", true, false)
	equal((lists[0] as OptionButton).item_count, said.mondays.size(), "the core's Mondays")
	equal((lists[1] as OptionButton).item_count, said.weeks.size(), "the core's weeks")
	var asked := stage.fixture.sent.size()
	(lists[0] as OptionButton).item_selected.emit(3)
	await stage.frames(4)
	equal(_since(stage, asked), [{"preview_follow": {"id": plan.id, "starts": said.mondays[3].starts_date,
		"ends_on_goal": false, "from_week": said.from_week}}], "the Monday chosen is asked about")
	lists = stage.shell.popover.find_children("*", "OptionButton", true, false)
	(lists[1] as OptionButton).item_selected.emit(2)
	await stage.frames(4)
	var sending := stage.fixture.sent.size()
	check(stage.press(str(_dialog(stage).answer().offer.label)), "followed")
	await stage.frames(4)
	equal(_since(stage, sending), [{"follow_plan": {"id": plan.id, "starts": said.mondays[3].starts_date,
		"from_week": float(said.weeks[2].week)}}], "with what was chosen")
	check(stage.shell.popover == null, "closed")


func test_ending_on_the_goal_greys_the_lists() -> void:
	var stage := await _at()
	var plan := _named(stage, "Base, 8 weeks")
	await _choose(stage, plan, "Follow…")
	var dialog := _dialog(stage)
	# The recorded answer for a plan with a goal.
	dialog.call("_show", stage.fixture.get("_data").open_plans.follow["with goal"].duplicate(true))
	await stage.frames(3)
	var box := stage.shell.popover.find_child("EndOnGoal", true, false) as CheckBox
	check(box != null and not box.disabled, "offered")
	var asked := stage.fixture.sent.size()
	box.button_pressed = true
	await stage.frames(4)
	var recorded: Dictionary = stage.fixture.get("_data").open_plans.follow["with goal"]
	equal(_since(stage, asked), [recorded.goal_offer.command], "asked with the core's command")
	var wish: Dictionary = _since(stage, asked)[0].preview_follow
	equal([wish.ends_on_goal, wish.starts, wish.from_week], [true, null, null], "the goal decides")
	for list: OptionButton in stage.shell.popover.find_children("*", "OptionButton", true, false):
		check(list.disabled, "the lists give way")


func test_a_following_past_the_goal_is_said_as_the_core_words_it() -> void:
	var stage := await _at()
	await _choose(stage, _named(stage, "Base, 8 weeks"), "Follow…")
	check(stage.shell.popover.find_child("PastGoal", true, false) == null, "nothing to warn of")
	var said: Dictionary = _dialog(stage).answer().duplicate(true)
	said.past_goal_text = "Runs past the goal, Sat 3 Apr 2027."
	_dialog(stage).call("_show", said)
	await stage.frames(3)
	var line := stage.shell.popover.find_child("PastGoal", true, false) as Label
	check(line != null and line.text == said.past_goal_text, "said before the button")
	check(stage.press(str(said.offer.label)), "and nothing is refused")


func test_a_goal_that_has_passed_is_said_and_not_offered_to_end_on() -> void:
	var stage := await _at()
	await _choose(stage, _named(stage, "Base, 8 weeks"), "Follow…")
	var said: Dictionary = stage.fixture.get("_data").open_plans.follow["goal passed"]
	_dialog(stage).call("_show", said.duplicate(true))
	await stage.frames(3)
	check(said.goal_passed_text != null and stage.texts().contains(str(said.goal_passed_text)), "the core's line")
	check(stage.shell.popover.find_child("EndOnGoal", true, false) == null, "no goal to end on")
	check(stage.press(str(said.offer.label)), "to be followed all the same")


func test_a_refusal_is_said_and_cannot_be_confirmed() -> void:
	var stage := await _at()
	await _choose(stage, _named(stage, "Base, 8 weeks"), "Follow…")
	var said: Dictionary = _dialog(stage).answer().duplicate(true)
	said.offer.refused_text = "The goal's day is not after the start: change the goal first."
	_dialog(stage).call("_show", said)
	await stage.frames(3)
	check(stage.texts().contains(said.offer.refused_text), "why")
	check(not stage.press(str(said.offer.label)), "not to be confirmed")


func test_escape_closes_the_menu_the_dialog_then_stays_on_the_list() -> void:
	var stage := await _at()
	var plan := _named(stage, "Base, 8 weeks")
	_more(stage, plan).grab_focus()
	stage.key(KEY_ENTER)
	await stage.frames(4)
	check(stage.shell.popover != null, "Enter opens the menu")
	stage.key(KEY_ESCAPE)
	await stage.frames(4)
	check(stage.shell.popover == null, "Escape closes it")
	equal(stage.gui_get_focus_owner(), _more(stage, plan), "the keyboard is where it was")
	await _choose(stage, plan, "Follow…")
	check(_dialog(stage) != null, "the dialog")
	stage.key(KEY_ESCAPE)
	await stage.frames(4)
	check(stage.shell.popover == null, "Escape closes it too")
	stage.key(KEY_ESCAPE)
	await stage.frames(6)
	equal(stage.shell.screen_name, "plans", "and then nothing")


func test_the_keyboard_walks_the_rows() -> void:
	var stage := await _at()
	var first: Dictionary = _plans(stage)[0]
	equal(stage.gui_get_focus_owner(), _row(stage, first).find_child("Open", true, false), "on the first row")
	stage.key(KEY_ENTER)
	await stage.frames(6)
	equal(stage.shell.screen_name, "plan", "Enter opens it")
	stage.key(KEY_ESCAPE)
	await stage.frames(6)
	equal(stage.shell.screen_name, "plans", "Escape goes back to the list")


func test_an_empty_list_says_what_a_plan_is_and_offers_the_coach() -> void:
	var stage := await _at()
	stage.fixture.set_area("plan", {"plans": [], "goals": [], "goals_title_text": "Goals"})
	await stage.frames(4)
	check(stage.shell.screen.find_child("NoPlan", true, false) != null, "what a plan is")
	check(stage.press("Ask the coach for a plan"), "the coach")
	await stage.frames(6)
	equal(stage.shell.screen_name, "plans", "still on the plans")
	check(stage.shell.coach_open, "the panel")


func test_the_calendar_page_lists_every_followed_plan_s_goal() -> void:
	var stage := await open(Vector2i(1440, 900))
	var goals: Array = stage.fixture.object_of("plan").goals
	equal(goals.size(), 2, "two followed plans in the sample")
	var rows := stage.shell.screen.find_children("Goal *", "BaseButton", true, false)
	equal(rows.map(func(node: Node) -> String: return str(node.name).trim_prefix("Goal ")),
		goals.map(func(goal: Dictionary) -> String: return str(goal.plan)), "each, in the core's order")
	for goal: Dictionary in goals:
		check(stage.texts().contains(str(goal.name)) and stage.texts().contains(str(goal.days_to_goal_text)),
			"%s with its days" % goal.name)
	check(stage.texts().contains(str(stage.fixture.object_of("plan").goals_title_text).to_upper())
		or stage.texts().contains(str(stage.fixture.object_of("plan").goals_title_text)), "the core's heading")
	var before := stage.fixture.sent.size()
	(rows[1] as BaseButton).pressed.emit()
	await stage.frames(6)
	equal(stage.shell.screen_name, "plan", "a goal opens its plan")
	equal(_since(stage, before), [goals[1].open.command], "with the core's command")
	check(stage.press("‹ Plans"), "and the way on")
	await stage.frames(6)
	equal(stage.shell.screen_name, "plans", "to the list")


func test_without_a_followed_plan_there_is_no_goal() -> void:
	var stage := await open(Vector2i(1440, 900))
	var home: Dictionary = stage.core.object("home").duplicate(true)
	home.goals = []
	stage.fixture.set_area("home", home)
	await stage.frames(4)
	check(stage.find_text("All plans") == null, "no card")
