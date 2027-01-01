extends TestCase
## Settings > Coach: the chosen provider's card in every status the core has, its
## one action, the lists, and that what passes moves nothing.

## Of each of the core's examples: the button the card offers and what a press
## tells the chat. "" for none.
const ACTIONS := {
	"looking": ["", null],
	"not_installed": ["Install", {"install": {"id": "claude"}}],
	"not_installed_other_installing": ["Install", null],
	"not_installed_by_hand": ["Look again", "check_status"],
	"downloading": ["Cancel", "cancel_install"],
	"checking_download": ["Cancel", "cancel_install"],
	"does_not_run": ["Look again", "check_status"],
	"failed_download": ["Try again", {"install": {"id": "claude"}}],
	"failed": ["Try again", "check_status"],
	"sign_in": ["Sign in", "sign_in"],
	"sign_in_did_not_work": ["Try again", "sign_in"],
	"signing_in": ["Cancel", "cancel_sign_in"],
}


func _page(example: String, window := Vector2i(1440, 900), theme := "dark") -> Stage:
	var stage := await open(window, "mockup", "ready", theme)
	stage.fixture.chat().card_of = example
	stage.shell.go("coach_settings")
	await stage.frames(8)
	return stage


func _card(stage: Stage) -> Control:
	return stage.shell.screen.find_child("CoachCard", true, false)


func _buttons(stage: Stage, focus_key: String) -> Array:
	return stage.shell.screen.find_children("*", "BaseButton", true, false).filter(
		func(node: Node) -> bool: return str(node.get_meta("focus_key", "")) == focus_key)


func _named(stage: Stage, named: String) -> Control:
	return stage.shell.screen.find_child(named, true, false)


## What was told, without the asking for the cards.
func _told(stage: Stage) -> Array:
	return stage.fixture.chat().commands.filter(
		func(command: Variant) -> bool: return str(command) != "list_providers")


func _command(command: Variant) -> String:
	if command is Dictionary and (command as Dictionary).size() == 1 and command.values()[0] == null:
		return str(command.keys()[0])
	return str(command)


func test_opening_the_page_asks_for_the_cards() -> void:
	var stage := await _page("ready")
	equal(stage.fixture.chat().commands.count("list_providers"), 1, "once")
	check(_card(stage) != null, "the card is drawn")


func test_every_status_says_the_core_s_words_and_offers_its_one_thing() -> void:
	var examples: Dictionary = JSON.parse_string(
		FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/providers.json"))
	var all := examples.keys()
	all.sort()
	var known := ACTIONS.keys() + ["ready", "ready_signed_in"]
	known.sort()
	equal(all, known, "every example of the core's is tried")
	for example: String in ACTIONS:
		var stage := await _page(example)
		var card: Dictionary = stage.fixture.chat().card(example)
		var texts := stage.texts()
		check(texts.contains(str(card.status_text)), "%s: %s" % [example, card.status_text])
		# Of a sign-in that the app keeps nothing is said before there is one.
		var signed := str(card.sign_in_note)
		check(texts.contains(str(card.note)) and (signed.is_empty() or texts.contains(signed)),
			example + ": the quiet lines")
		var buttons := _buttons(stage, "coach action")
		var label: String = ACTIONS[example][0]
		equal(buttons.map(func(b: Button) -> String: return b.text), [] if label.is_empty() else [label],
			example + ": one button")
		equal(_named(stage, "Download") != null, example == "downloading", example + ": the bar")
		equal(_buttons(stage, "coach link").size(), 1 if card.link != null else 0, example + ": the link")
		if ACTIONS[example][1] == null:
			check(label.is_empty() or (buttons[0] as Button).disabled
				and texts.contains(str(card.offers[0].refused_text)), example + ": refused, with why")
			continue
		stage.fixture.chat().commands.clear()
		var button: Button = buttons[0]
		stage.click(button.get_global_rect().get_center())
		# A second press before the chat has answered.
		stage.click(button.get_global_rect().get_center())
		await stage.frames(6)
		equal(_told(stage).map(_command).filter(func(c: String) -> bool: return c != "check_status" \
			or str(ACTIONS[example][1]) == "check_status"), [str(ACTIONS[example][1])], example + ": told once")


func test_a_press_answers_at_once_and_a_second_one_sends_nothing() -> void:
	var stage := await _page("not_installed")
	stage.fixture.chat().commands.clear()
	var button: Button = _buttons(stage, "coach action")[0]
	button.pressed.emit()
	check(button.disabled, "off at once")
	stage.shell.chat.press({"install": {"id": "claude"}})
	equal(_told(stage).size(), 1, "one command")
	await stage.frames(6)
	equal(_buttons(stage, "coach action")[0].text, "Cancel", "the next status")


func test_a_ready_one_says_ready_and_its_version_and_looks_again() -> void:
	var stage := await _page("ready")
	var said := _named(stage, "Said")
	var texts := stage.texts()
	check(texts.contains("Ready") and texts.contains("· Version 2.1.357"), "ready, and the version")
	check(_named(stage, "Action") == null, "nothing to do, no line for it")
	near(_gap(said, _named(stage, "Choices")), 14.0, "the model right under where it stands")
	var version := stage.find_text("· Version 2.1.357")
	check(version != null and said.is_ancestor_of(version), "after Ready, on its line")
	var again: Button = _buttons(stage, "coach action")[0]
	check(again is SignButton and (again as SignButton).sign_of == SignButton.Sign.AGAIN, "a sign")
	equal([again.text, again.tooltip_text, said.is_ancestor_of(again)], ["", "Look again", true],
		"beside what it says, named by the core")
	stage.fixture.chat().commands.clear()
	stage.click(again.get_global_rect().get_center())
	stage.click(again.get_global_rect().get_center())
	await stage.frames(6)
	equal(_told(stage), ["check_status"], "one look")
	check(not _buttons(stage, "coach action")[0].disabled, "and on again once it has answered")


func test_the_link_opens_in_the_system_s_browser() -> void:
	var stage := await _page("does_not_run")
	var opened: Array = []
	stage.shell.open_outside = func(url: String) -> void: opened.append(url)
	var link: Button = _buttons(stage, "coach link")[0]
	equal(link.text, "How to install it", "the core's words")
	link.pressed.emit()
	equal(opened, [str(stage.fixture.chat().card("does_not_run").link)], "the card's link")


func test_the_model_and_the_effort_are_on_the_card_and_nowhere_else() -> void:
	var stage := await _page("ready")
	var keys := stage.shell.screen.find_children("*", "Control", true, false).filter(
		func(node: Node) -> bool: return node.has_meta("setting")) \
		.map(func(node: Node) -> String: return str(node.get_meta("setting")))
	equal(keys, ["coach.freedom", "coach.sees_live_ride", "coach.looks_at_rides"], "the rows that stay")
	var card: Dictionary = stage.fixture.chat().card("ready")
	for choice: Array in [["coach.model", "models", "Model"], ["coach.effort", "efforts", "Effort"]]:
		var lists := _buttons(stage, choice[0])
		equal(lists.size(), 1, choice[0] + ": one list")
		var list: OptionButton = lists[0]
		check(_card(stage).is_ancestor_of(list), choice[0] + ": on the card")
		var offered: Array = card[choice[1]].map(func(o: Dictionary) -> String: return str(o.label))
		equal(range(list.item_count).map(func(i: int) -> String: return list.get_item_text(i)), offered,
			choice[0] + ": the card's")
		check(stage.texts().contains(choice[2]), choice[0] + ": named by the core")
	var model: OptionButton = _buttons(stage, "coach.model")[0]
	equal(model.get_item_text(model.selected), "Default", "the chosen one, which is the setting's default")
	stage.fixture.sent.clear()
	model.item_selected.emit(2)
	await stage.frames(8)
	equal(stage.fixture.sent, [{"set_setting": {"key": "coach.model", "value": "sonnet"}}], "as offered")
	model = _buttons(stage, "coach.model")[0]
	equal(model.get_item_text(model.selected), "Sonnet", "and the card says so")


func test_the_default_is_named_in_the_core_s_words() -> void:
	var stage := await _page("ready")
	var card: Dictionary = stage.fixture.chat().card("ready")
	card.models[0].label = "Default (Sonnet)"
	card.models[0].is_chosen = true
	stage.shell.chat.providers = {"chosen": "claude", "cards": [card], "words": stage.shell.chat.providers.words}
	stage.shell.chat.cards_changed.emit()
	await stage.frames(6)
	var model: OptionButton = _buttons(stage, "coach.model")[0]
	equal(model.get_item_text(0), "Default (Sonnet)", "the first entry is the core's")


func test_choices_that_are_all_refused_are_off_and_say_why() -> void:
	var stage := await _page("ready")
	var card: Dictionary = stage.fixture.chat().card("ready")
	for offer: Dictionary in card.models:
		offer.refused_text = "Open the coach once to see the models."
	stage.shell.chat.providers = {"chosen": "claude", "cards": [card],
		"words": stage.shell.chat.providers.words}
	stage.shell.chat.cards_changed.emit()
	await stage.frames(6)
	check((_buttons(stage, "coach.model")[0] as OptionButton).disabled, "off")
	check(not (_buttons(stage, "coach.effort")[0] as OptionButton).disabled, "the other is not")
	check(stage.texts().contains("Open the coach once to see the models."), "with why")


func test_another_coach_is_chosen_from_the_list() -> void:
	var stage := await _page("ready")
	var other: Dictionary = stage.fixture.chat().card("not_installed")
	other.merge({"id": "other", "name": "Another coach"}, true)
	stage.fixture.chat().others = [other]
	stage.shell.chat.list_providers()
	await stage.frames(6)
	var list: OptionButton = _buttons(stage, "coach.provider")[0]
	equal([list.item_count, list.get_item_text(0), list.get_item_text(1), list.selected],
		[2, "Claude Code", "Another coach", 0], "the core's names")
	stage.fixture.chat().commands.clear()
	list.item_selected.emit(0)
	equal(stage.fixture.chat().commands, [], "the chosen one again is no change")
	list.item_selected.emit(1)
	await stage.frames(6)
	equal(_told(stage), [{"select_provider": {"id": "other"}}], "chosen")
	check(stage.texts().contains("the download is 244 MB."), "its card")
	equal(stage.shell.popover, null, "nothing is asked")


func test_one_coach_is_its_name_and_two_are_a_list_in_the_same_place() -> void:
	var stage := await _page("ready")
	equal(_buttons(stage, "coach.provider"), [], "no list of one")
	var only := _named(stage, "Only") as Label
	equal(only.text, "Claude Code", "its name")
	equal(only.horizontal_alignment, HORIZONTAL_ALIGNMENT_RIGHT, "at the row's right")
	var room := only.get_global_rect()
	var below := _named(stage, "Choices").get_global_rect()
	var other: Dictionary = stage.fixture.chat().card("not_installed")
	other.merge({"id": "other", "name": "Another coach"}, true)
	stage.fixture.chat().others = [other]
	stage.shell.chat.list_providers()
	await stage.frames(8)
	check(_named(stage, "Only") == null, "two: the name alone is gone")
	var list: OptionButton = _buttons(stage, "coach.provider")[0]
	equal([list.item_count, list.get_global_rect()], [2, room], "a list in its place")
	equal(_named(stage, "Choices").get_global_rect(), below, "nothing below moves")


## From the end of one to the start of the next.
func _gap(above: Control, below: Control) -> float:
	return below.get_global_rect().position.y - above.get_global_rect().end.y


func near(got: float, wanted: float, what: String) -> void:
	check(absf(got - wanted) <= 0.5, "%s: got %s, wanted %s" % [what, got, wanted])


## The card as the core tells it next, and where the model and the notes stand.
func _told_next(stage: Stage, example: String) -> Array:
	stage.fixture.chat().card_of = example
	stage.shell.chat.list_providers()
	await stage.frames(8)
	return [_named(stage, "Choices").get_global_rect(), _named(stage, "note").get_global_rect()]


func test_a_status_has_a_line_for_its_button_only_if_it_has_one() -> void:
	for example: String in ["ready", "not_installed", "sign_in", "failed", "downloading"]:
		var stage := await _page(example)
		var row := _named(stage, "Action")
		check((row != null) == (example != "ready"), "%s: %s" % [example, row])
		near(_gap(row if row else _named(stage, "Said"), _named(stage, "Choices")), 14.0,
			example + ": the model right under it")


func test_an_installation_keeps_one_line_from_its_start_to_its_end() -> void:
	var stage := await _page("not_installed")
	var first: Array = await _told_next(stage, "not_installed")
	var line := _named(stage, "Action").get_global_rect()
	for example: String in ["downloading", "checking_download", "looking", "sign_in"]:
		equal(await _told_next(stage, example), first, example + ": nothing below moves")
		equal(_named(stage, "Action").get_global_rect(), line, example + ": the line in its place")


func test_the_look_as_the_page_opens_moves_nothing() -> void:
	var stage := await _page("looking")
	check(_named(stage, "Action") == null, "no button, no line")
	var dots := _named(stage, "Said").find_children("*", "WorkingDots", true, false)
	equal(dots.size(), 1, "it is seen to look, on the line of what it says")
	var looking := [_named(stage, "Choices").get_global_rect(), _named(stage, "note").get_global_rect()]
	# The app's own sign-in is told of once it is known, on a line below the choices.
	var ready: Array = await _told_next(stage, "ready_signed_in")
	equal(ready[0], looking[0], "the choices stay where they are")
	equal([ready[1].position.x, ready[1].size], [looking[1].position.x, looking[1].size], "so does the note")
	equal(await _told_next(stage, "looking"), looking, "and another look at a ready one")


func test_a_look_from_a_status_with_a_button_keeps_its_line() -> void:
	var stage := await _page("not_installed_by_hand")
	var first: Array = await _told_next(stage, "not_installed_by_hand")
	equal(await _told_next(stage, "looking"), first, "while it looks")
	equal(await _told_next(stage, "not_installed_by_hand"), first, "and when it has")


func test_a_sign_in_without_an_address_asks_for_no_code() -> void:
	var stage := await _page("sign_in")
	var first: Array = await _told_next(stage, "sign_in")
	stage.fixture.chat().card_of = "signing_in"
	stage.shell.chat.signing_in = {"url": "", "sent": false}
	stage.shell.chat.list_providers()
	await stage.frames(8)
	check(_named(stage, "SignIn") == null, "no field for a code")
	check(not stage.texts().contains("sign-in page") and not stage.texts().contains("code"), "nor a word of one")
	equal([_named(stage, "Choices").get_global_rect(), _named(stage, "note").get_global_rect()], first,
		"nothing moves")


func test_the_steps_of_a_sign_in_stand_where_the_model_does() -> void:
	var stage := await _page("signing_in")
	var below := _named(stage, "note").get_global_rect()
	stage.shell.chat.signing_in = {"url": "https://claude.example/oauth", "sent": false}
	stage.shell.chat.cards_changed.emit()
	await stage.frames(6)
	check(_named(stage, "SignIn") != null, "the code's field")
	equal(_named(stage, "note").get_global_rect(), below, "in the same room")


func test_the_download_s_bar_follows_the_core() -> void:
	var stage := await _page("downloading")
	var bar: ProgressBar = _named(stage, "Download")
	check(absf(bar.value - 112.0 / 244.0) < 1e-9, "the core's fraction: %s" % bar.value)
	var was := bar.get_global_rect()
	var card: Dictionary = stage.fixture.chat().card("downloading")
	card.merge({"progress": 0.9, "status_text": "Downloading 220 of 244 MB"}, true)
	stage.shell.chat.providers = {"chosen": "claude", "cards": [card], "words": stage.shell.chat.providers.words}
	stage.shell.chat.cards_changed.emit()
	await stage.frames(6)
	bar = _named(stage, "Download")
	equal(bar.get_global_rect(), was, "in its place")
	check(bar.value == 0.9 and stage.texts().contains("Downloading 220 of 244 MB"), "further")


func test_signing_in_takes_the_code_on_the_card() -> void:
	var stage := await _page("sign_in")
	var opened: Array = []
	stage.shell.open_outside = func(url: String) -> void: opened.append(url)
	stage.fixture.chat().commands.clear()
	_buttons(stage, "coach action")[0].pressed.emit()
	await stage.frames(8)
	equal(_told(stage), ["sign_in"], "asked")
	_buttons(stage, "sign-in page")[0].pressed.emit()
	equal(opened, ["https://claude.example/oauth?state=abc"], "the page")
	var code: LineEdit = _named(stage, "SignIn").find_children("*", "LineEdit", true, false)[1]
	equal(code.placeholder_text, SignInSteps.HINT, "what to do")
	code.text = "right-code"
	code.text_changed.emit(code.text)
	code.text_submitted.emit(code.text)
	await stage.frames(10)
	check(_told(stage).has({"sign_in_code": {"code": "right-code"}}), "the code is handed in")


func test_leaving_and_coming_back_shows_the_card_as_the_core_has_it() -> void:
	var stage := await _page("not_installed")
	_buttons(stage, "coach action")[0].pressed.emit()
	await stage.frames(6)
	stage.shell.go("settings")
	await stage.frames(6)
	stage.shell.go("coach_settings")
	await stage.frames(6)
	check(_named(stage, "Download") != null, "still downloading")


func test_a_chat_that_stopped_can_be_started_again() -> void:
	var stage := await _page("ready")
	stage.fixture.coach_stops()
	await stage.frames(6)
	check(stage.texts().contains("stopped unexpectedly") and _card(stage) == null, "said in the card's place")
	check(stage.press("Start it again"), "the way back")
	await stage.frames(6)
	equal(stage.fixture.restarted, ["chat"] as Array[String], "the host is asked")


func test_every_status_fits_without_a_scroll() -> void:
	for window: Vector2i in [Vector2i(1280, 720), Vector2i(1920, 1080)]:
		for example: String in ACTIONS.keys() + ["ready"]:
			var stage := await _page(example, window)
			if example == "signing_in":
				stage.shell.chat.signing_in = {"url": "https://claude.example/oauth", "sent": false}
				stage.shell.chat.cards_changed.emit()
				await stage.frames(6)
			var scroll: ScrollContainer = stage.shell.screen.find_children("*", "ScrollContainer", true, false)[0]
			var inside := (scroll.get_child(0) as Control).get_combined_minimum_size()
			check(inside.y <= scroll.size.y and inside.x <= scroll.size.x,
				"%s at %s: %s in %s" % [example, window, inside, scroll.size])


func test_tab_goes_through_the_left_card_and_then_the_right() -> void:
	var stage := await _page("ready")
	var other: Dictionary = stage.fixture.chat().card("not_installed")
	other.merge({"id": "other", "name": "Another coach"}, true)
	stage.fixture.chat().others = [other]
	stage.shell.chat.list_providers()
	await stage.frames(8)
	var start: Control = _buttons(stage, "coach.provider")[0]
	start.grab_focus()
	var order: Array = []
	for i in 5:
		stage.key(KEY_TAB)
		await stage.frames(2)
		order.append(str(stage.get_viewport().gui_get_focus_owner().get_meta("focus_key", "")))
	equal(order, ["coach action", "coach.model", "coach.effort", "coach.freedom=nothing",
		"coach.freedom=sessions"], "left, then right")


func test_the_three_dots_stand_on_the_middle_line_of_the_cross() -> void:
	var stage := await open()
	stage.shell.go("calendar")
	await stage.frames(6)
	for card in stage.shell.find_children("*", "BaseButton", true, false):
		var session := card as SessionCard
		if session and session.card.get("ride") != null and session.get_parent().get_parent().get_meta("date") == "2026-12-21":
			session.pressed.emit()
			break
	await stage.frames(10)
	var more := stage.shell.popover.find_child("More", true, false) as SignButton
	var close: SignButton = stage.crosses(stage.shell.popover)[0]
	var dots := more.get_global_rect().position + more.sign_centre()
	var cross := close.get_global_rect().position + close.sign_centre()
	check(absf(dots.y - cross.y) <= 0.5, "dots %s, cross %s" % [dots, cross])
	equal(more.get_global_rect().size, close.get_global_rect().size, "the same hit area")
	equal([more.text, close.text], ["", ""], "drawn, not written")
	var again: Button = stage.shell.popover.find_children("*", "Button", true, false).filter(
		func(b: Button) -> bool: return str(b.get_meta("focus_key", "")) == "ride again")[0]
	check(absf(dots.y - again.get_global_rect().get_center().y) <= 0.5,
		"%s beside %s" % [dots, again.get_global_rect()])


# --- Drawn in place, and what the try-out found. ------------------------------

## Every node under the screen, and how often each is drawn from now on.
func _watched(stage: Stage) -> Dictionary:
	var drawn := {"nodes": [], "draws": 0}
	for node: Node in stage.shell.screen.find_children("*", "", true, false):
		drawn.nodes.append(node.get_instance_id())
		if node is CanvasItem:
			(node as CanvasItem).draw.connect(func() -> void: drawn.draws += 1)
	return drawn


func _ids(stage: Stage) -> Array:
	return stage.shell.screen.find_children("*", "", true, false).map(
		func(node: Node) -> int: return node.get_instance_id())


func test_the_same_card_told_again_makes_frees_and_draws_nothing() -> void:
	for example: String in ["ready", "not_installed", "sign_in", "failed_download"]:
		var stage := await _page(example)
		await stage.frames(10)
		var before := _watched(stage)
		stage.shell.chat.list_providers()
		await stage.frames(10)
		equal(_ids(stage), before.nodes, example + ": the same nodes")
		equal(before.draws, 0, example + ": nothing drawn")


func test_a_download_that_goes_on_changes_its_words_and_bar_alone() -> void:
	var stage := await _page("downloading")
	var before := _ids(stage)
	var button: Button = _buttons(stage, "coach action")[0]
	var card: Dictionary = stage.fixture.chat().card("downloading")
	card.merge({"progress": 0.9, "status_text": "Downloading 220 of 244 MB"}, true)
	stage.fixture.chat()._say({"providers": {"chosen": "claude", "cards": [card],
		"words": stage.shell.chat.providers.words}})
	await stage.frames(6)
	equal(_ids(stage), before, "the same nodes")
	check(stage.texts().contains("Downloading 220 of 244 MB"), "the words")
	check(is_instance_valid(button) and (_named(stage, "Download") as ProgressBar).value > 0.89, "the bar")
	await _told_next(stage, "checking_download")
	check(_buttons(stage, "coach action")[0] == button, "Cancel is the one it was")


func test_enter_after_a_click_on_cancel_installs_nothing() -> void:
	var stage := await _page("downloading")
	stage.fixture.chat().commands.clear()
	stage.click(_buttons(stage, "coach action")[0].get_global_rect().get_center())
	await stage.frames(8)
	stage.key(KEY_ENTER)
	await stage.frames(8)
	var told := stage.fixture.chat().commands.filter(func(c: Variant) -> bool: return str(c) != "list_providers")
	equal(told.size(), 1, "Cancel, and Enter does nothing: %s" % [told])


func test_the_keyboard_s_own_place_goes_on_to_the_new_button_with_its_ring() -> void:
	var stage := await _page("not_installed")
	_buttons(stage, "coach action")[0].grab_focus()
	stage.key(KEY_ENTER)
	await stage.frames(8)
	var held := stage.get_viewport().gui_get_focus_owner()
	check(held != null and held.has_focus(true) and str(held.get_meta("focus_key", "")) == "coach action",
		"on Cancel, ring shown")
	var told := stage.fixture.chat().commands.filter(
		func(c: Variant) -> bool: return c is Dictionary and (c.has("install") or c.has("cancel_install")))
	equal(told.size(), 1, "one Enter, one command: %s" % [told])


## [the capture's view, the cross or dots' name, its least size as on `develop`].
const HIT := [
	["message", "Dismiss", Vector2(35, 32)],
	["notice", "Dismiss", Vector2(35, 32)],
	["link-question", "Not now", Vector2(35, 32)],
	["home-two-popup", "Close", Vector2(37, 38)],
	["differences-untouched", "Close", Vector2(37, 38)],
	["fitness-6-weeks", "Close", Vector2(37, 38)],
	["calendar-planned", "Close", Vector2(37, 38)],
	["plan-card", "Close", Vector2(37, 38)],
	["calendar-popover", "Close", Vector2(37, 38)],
	["calendar-popover", "More", Vector2(42, 38)],
	["notes", "More", Vector2(36, 27)],
	["workouts", "More", Vector2(36, 32)],
	["plans", "What can be done with", Vector2(36, 32)],
	["plan", "What can be done with this plan", Vector2(36, 32)],
	["plan-grid", "What can be done with", Vector2(36, 32)],
	["workout-editor", "Close", Vector2(37, 38)],
	["workout-editor", "More", Vector2(36, 28)],
	["workout-editor", "Remove cadence", Vector2(33, 36)],
	["race-riders", "Remove", Vector2(35, 34)],
	["home-coach-open", "Close the coach panel", Vector2(36, 36)],
]


## A view of the capture tool's, on a stage.
func _view(view: String) -> Stage:
	var capture: Variant = load("res://ui/dev/capture.gd").new()
	var shot: Array = capture._shots.get(view, [])
	var stage: Stage
	if shot.is_empty():
		stage = await open()
		var entry := {"key": "x", "urgent": false, "text": "Something was recorded."}
		if view == "message":
			stage.core.failed.emit("This cannot be done now.")
		elif view == "notice":
			stage.shell.notices.show_entries([entry])
		else:
			stage.key(KEY_C)
			await stage.frames(6)
			stage.shell.coach_panel.show_view("notes")
		await stage.frames(15)
		capture.free()
		return stage
	if view.begins_with("race"):
		stage = Stage.new(Vector2i(1280, 720), "mockup", "ready", "dark", ReplayCore.new("race", -1))
		add_child(stage)
		await stage.frames(4)
	else:
		stage = await open(Vector2i(1280, 720), str(shot[0]), str(shot[1]), "dark")
	await (shot[2] as Callable).call(stage)
	await stage.frames(15)
	capture.free()
	return stage


## A stage made here goes here; `open` closes its own.
func _leave(stage: Stage, view: String) -> void:
	if view.begins_with("race"):
		remove_child(stage)
		stage.queue_free()


## The crosses and dots shown under `under` whose name starts so.
func _signs(under: Node, named: String) -> Array:
	var found: Array = []
	for one: Button in under.find_children("*", "Button", true, false):
		if one is SignButton and one.is_visible_in_tree() \
				and (one.accessibility_name.begins_with(named) or one.tooltip_text.begins_with(named)):
			found.append(one)
	return found


func test_every_cross_and_dots_is_as_easy_to_hit_as_before() -> void:
	for place: Array in HIT:
		var stage := await _view(place[0])
		var found := _signs(stage.shell, place[1])
		check(not found.is_empty(), "%s: %s is there" % [place[0], place[1]])
		for button: SignButton in found:
			check(button.size.x >= place[2].x and button.size.y >= place[2].y,
				"%s %s: %s, as large as %s" % [place[0], place[1], button.size, place[2]])
		_leave(stage, place[0])


## [view, the text that the cross or dots stand beside].
const LEVEL := [
	["fitness-6-weeks", "Close", "Fitness"],
	["calendar-planned", "Close", "Sweet spot 3 × 12"],
	["calendar-strava-post", "Close", "Ready for Strava"],
	["link-question", "Not now", ""],
	["notes", "More", "MON 21 DEC"],
]


func test_a_sign_and_the_title_or_date_beside_it_share_a_middle_line() -> void:
	for place: Array in LEVEL:
		var stage := await _view(place[0])
		var under: Control = stage.shell.popover
		if place[0] == "link-question":
			under = stage.shell.link_card
		elif place[0] == "notes":
			under = stage.shell.coach_panel
		var sign := _signs(under, place[1])[0] as Control
		var title: Label = null
		for label: Label in under.find_children("*", "Label", true, false):
			if label.is_visible_in_tree() and (label.text == place[2] or place[2] == ""):
				title = label
				break
		var line := title.get_global_rect().position.y + title.get_line_height() / 2.0
		var off := sign.get_global_rect().get_center().y - line
		check(absf(off) <= 1.0, "%s: %.1f px off %s" % [place[0], off, title.text])
		_leave(stage, place[0])


func test_no_button_writes_its_cross_or_its_dots_as_text() -> void:
	var written := RegEx.create_from_string("(button\\(|\\btext\\s*=)[^\n]*\"(×|✕|x|X|…|⋯|\\.\\.\\.)\"")
	var left: Array = ["res://ui"]
	var seen := 0
	while not left.is_empty():
		var at: String = left.pop_back()
		for folder in DirAccess.get_directories_at(at):
			if folder != "tests":
				left.append(at.path_join(folder))
		for file in DirAccess.get_files_at(at):
			if file.get_extension() in ["gd", "tscn"]:
				seen += 1
				for found in written.search_all(FileAccess.get_file_as_string(at.path_join(file))):
					check(false, "%s: %s" % [file, found.get_string()])
	check(seen > 100, "the sources were read: %d" % seen)


func test_a_long_model_name_is_cut_and_told_whole_when_pointed_at() -> void:
	var stage := await _page("ready")
	var list := _buttons_by(stage, "coach.model") as OptionButton
	equal([list.text_overrun_behavior, list.tooltip_text], [TextServer.OVERRUN_TRIM_ELLIPSIS, ""], "a short one")
	var card: Dictionary = stage.fixture.chat().card("ready")
	var long := "Default (a model with a very long name, as an agent might tell it)"
	card.models[0].label = long
	stage.fixture.chat()._say({"providers": {"chosen": "claude", "cards": [card],
		"words": stage.shell.chat.providers.words}})
	await stage.frames(6)
	equal([list.text, list.tooltip_text], [long, long], "whole in the tooltip")


func _buttons_by(stage: Stage, key: String) -> Control:
	return stage.shell.screen.find_children("*", "Button", true, false).filter(
		func(b: Button) -> bool: return str(b.get_meta("focus_key", "")) == key)[0]


func test_the_drawer_s_cancel_is_not_lost_when_the_download_goes_on() -> void:
	var stage := await open()
	stage.fixture.chat().delay = 0.0
	stage.fixture.chat().card_of = "downloading"
	stage.key(KEY_C)
	await stage.frames(6)
	stage.fixture.chat()._say({"connection": {"state": "not_installed", "text": "Claude Code is not installed.",
		"version": null}})
	stage.shell.chat.list_providers()
	await stage.frames(12)
	var cancel := _buttons_of(stage.shell.coach_panel, "coach action")
	check(cancel.size() == 1 and (cancel[0] as Button).text == "Cancel", "Cancel in the drawer: %s" % [cancel])
	var button := cancel[0] as Button
	var card: Dictionary = stage.fixture.chat().card("downloading")
	card.merge({"progress": 0.9, "status_text": "Downloading 220 of 244 MB"}, true)
	stage.fixture.chat()._say({"providers": {"chosen": "claude", "cards": [card],
		"words": stage.shell.chat.providers.words}})
	await stage.frames(8)
	check(is_instance_valid(button) and button.is_inside_tree(), "the same button")
	check(stage.texts().contains("Downloading 220 of 244 MB"), "the words went on")


func _buttons_of(under: Node, key: String) -> Array:
	return under.find_children("*", "Button", true, false).filter(
		func(b: Button) -> bool: return str(b.get_meta("focus_key", "")) == key)


# --- Signing out. -------------------------------------------------------------

func _sign_out(stage: Stage) -> Button:
	var found := _buttons_of(stage.shell.screen, "coach sign_out")
	return found[0] if not found.is_empty() else null


func _told_of(stage: Stage) -> Array:
	return stage.fixture.chat().commands.filter(func(c: Variant) -> bool: return str(c) != "list_providers")


func test_a_ready_card_draws_each_offer_by_its_deed() -> void:
	var stage := await _page("ready_signed_in")
	var button := _sign_out(stage)
	var again: Button = _buttons_of(stage.shell.screen, "coach action")[0]
	equal([button.text, str(button.theme_type_variation)], ["Sign out", "Quiet"], "a quiet button of its words")
	check(again is SignButton and (again as SignButton).sign_of == SignButton.Sign.AGAIN, "and the look")
	var said := _named(stage, "Said")
	check(said.is_ancestor_of(button) and said.is_ancestor_of(again), "both on the line")
	check(button.get_global_rect().end.x <= again.get_global_rect().position.x, "the look stays at the end")
	check(stage.texts().contains("Signed in with your Claude account, kept by this app."), "the core's note")
	var plain := await _page("ready")
	check(_sign_out(plain) == null, "none where none is offered")
	var card: Dictionary = plain.fixture.chat().card("ready")
	card.merge({"offers": [], "sign_in_note": ""}, true)
	plain.fixture.chat()._say({"providers": {"chosen": "claude", "cards": [card],
		"words": plain.shell.chat.providers.words}})
	await plain.frames(6)
	equal(_named(plain, "Said").find_children("*", "Button", true, false).size(), 0, "a card with neither")
	check(_named(plain, "sign_in_note") == null and _named(plain, "note") != null, "only what is said")


func test_a_sign_out_is_sent_once_by_a_click_a_double_click_and_enter() -> void:
	for way: String in ["click", "double", "enter"]:
		var stage := await _page("ready_signed_in")
		stage.fixture.chat().commands.clear()
		var button := _sign_out(stage)
		var at := button.get_global_rect().get_center()
		if way == "enter":
			button.grab_focus()
			stage.key(KEY_ENTER)
		else:
			stage.click(at)
			if way == "double":
				stage.click(at)
		await stage.frames(8)
		equal(_told_of(stage), [{"sign_out": null}], way)
		check(stage.texts().contains("Not signed in to Claude."), way + ": then the card says so")
		var held := stage.get_viewport().gui_get_focus_owner()
		if way == "enter":
			check(held is Button and held.has_focus(true) and (held as Button).text == "Sign in",
				"the keyboard goes on to what is offered, with its ring")
		else:
			stage.key(KEY_ENTER)
			await stage.frames(6)
			equal(_told_of(stage), [{"sign_out": null}], way + ": Enter does not sign in again")


func test_while_the_core_signs_out_the_button_is_off_and_keeps_its_place() -> void:
	var stage := await _page("ready_signed_in")
	var button := _sign_out(stage)
	var before := button.get_global_rect()
	stage.shell.chat.is_pressed = true
	stage.shell.chat.cards_changed.emit()
	await stage.frames(6)
	check(_sign_out(stage) == button and button.disabled, "the same one, off")
	equal(button.get_global_rect(), before, "in its place")


func test_look_again_s_keyboard_does_not_come_to_sign_out() -> void:
	var stage := await _page("ready_signed_in")
	(_buttons_of(stage.shell.screen, "coach action")[0] as Button).grab_focus()
	await _told_next(stage, "looking")
	await _told_next(stage, "ready_signed_in")
	var held := stage.get_viewport().gui_get_focus_owner()
	check(held is SignButton, "on the look again: %s" % held)


func test_the_drawer_offers_no_sign_out() -> void:
	var stage := await open()
	stage.fixture.chat().card_of = "ready_signed_in"
	stage.key(KEY_C)
	await stage.frames(6)
	stage.fixture.chat()._say({"connection": {"state": "not_signed_in", "text": "Not signed in to Claude.",
		"version": null}})
	stage.shell.chat.list_providers()
	await stage.frames(12)
	equal(_buttons_of(stage.shell.coach_panel, "coach action").filter(
		func(b: Button) -> bool: return b.text == "Sign out").size(), 0, "not in the drawer")
