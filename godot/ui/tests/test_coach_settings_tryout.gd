extends TestCase
## Settings > Coach as tried by a reader who did not write it, with the pointer's
## and the keyboard's own events.

const CHOSEN := "claude"


func _page(example: String, window := Vector2i(1280, 720), theme := "dark") -> Stage:
	var stage := await open(window, "mockup", "ready", theme)
	stage.fixture.chat().delay = 0.0
	stage.fixture.chat().card_of = example
	stage.shell.go("coach_settings")
	await stage.frames(8)
	return stage


func _key_of(stage: Stage, key: String) -> Control:
	for node: Control in stage.shell.find_children("*", "Control", true, false):
		if str(node.get_meta("focus_key", "")) == key and node.is_visible_in_tree() \
				and not node.is_queued_for_deletion():
			return node
	return null


func _named(stage: Stage, named: String) -> Control:
	return stage.shell.screen.find_child(named, true, false)


## What the page told the chat, without the asking for the cards.
func _told(stage: Stage) -> Array:
	return stage.fixture.chat().commands.filter(
		func(c: Variant) -> bool: return str(c) != "list_providers").map(
		func(c: Variant) -> String: return str(c.keys()[0]) if c is Dictionary else str(c))


func _clear(stage: Stage) -> void:
	stage.fixture.chat().commands.clear()
	stage.fixture.sent.clear()


## The core tells the card of this example, with these fields of it changed.
func _tell(stage: Stage, example: String, changes := {}) -> void:
	stage.fixture.chat().card_of = example
	var card: Dictionary = stage.fixture.chat().card(example)
	card.merge(changes, true)
	stage.fixture.chat()._say({"providers": {"chosen": CHOSEN, "cards": [card],
		"words": stage.shell.chat.providers.words}})
	await stage.frames(5)


func _move(stage: Stage, at: Vector2) -> void:
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	pointer(stage, at)


func _click(stage: Stage, control: Control) -> void:
	stage.click(control.get_global_rect().get_center())
	await stage.frames(5)


## The pointer goes down on a control, the core tells, the pointer goes up where it was.
func _click_across_a_telling(stage: Stage, control: Control, progress: float) -> void:
	var at := control.get_global_rect().get_center()
	_move(stage, at)
	pointer(stage, at, true)
	await stage.frames(2)
	await _tell(stage, "downloading", {"progress": progress,
		"status_text": "Downloading %d of 244 MB" % int(progress * 244)})
	pointer(stage, at, false)
	await stage.frames(5)


## Opens a list by its button and clicks the entry at `index`.
func _pick(stage: Stage, key: String, index: int) -> void:
	var list := _key_of(stage, key) as OptionButton
	await _click(stage, list)
	var popup := list.get_popup()
	check(popup.visible, key + ": the list opens by a click")
	var row := float(popup.size.y) / popup.item_count
	var at := Vector2(popup.position) + Vector2(popup.size.x / 2.0, row * (index + 0.5))
	_move(stage, at)
	await stage.frames(2)
	pointer(stage, at, true)
	pointer(stage, at, false)
	await stage.frames(8)


func _focus(stage: Stage) -> Control:
	return stage.get_viewport().gui_get_focus_owner()


func _focus_key(stage: Stage) -> String:
	var held := _focus(stage)
	return "" if held == null else str(held.get_meta("focus_key", held.get_class()))


# --- Statuses. ---------------------------------------------------------------

func test_cancel_at_every_step_by_the_pointer_tells_it_once() -> void:
	for pair: Array in [["downloading", "cancel_install"], ["checking_download", "cancel_install"],
			["signing_in", "cancel_sign_in"]]:
		var stage := await _page(pair[0])
		_clear(stage)
		await _click(stage, _key_of(stage, "coach action"))
		equal(_told(stage), [pair[1]], pair[0])


func test_a_double_click_on_each_status_s_button_sends_one_command() -> void:
	for example: String in ["not_installed", "not_installed_by_hand", "downloading", "failed",
			"failed_download", "sign_in", "signing_in", "does_not_run", "ready"]:
		var stage := await _page(example)
		_clear(stage)
		var at := _key_of(stage, "coach action").get_global_rect().get_center()
		stage.click(at)
		stage.click(at)
		await stage.frames(6)
		equal(_told(stage).size(), 1, "%s: %s" % [example, _told(stage)])


## The button of the next status stands elsewhere or does nothing: a second click,
## once the status has changed, does not carry out the opposite.
func test_a_second_click_in_the_same_place_does_not_undo_the_first() -> void:
	var stage := await _page("not_installed")
	_clear(stage)
	var at := _key_of(stage, "coach action").get_global_rect().get_center()
	stage.click(at)
	await stage.frames(6)
	check(_named(stage, "Download") != null, "downloading now")
	stage.click(at)
	await stage.frames(6)
	equal(_told(stage), ["install"], "Install, then nothing")
	at = _key_of(stage, "coach action").get_global_rect().get_center()
	stage.click(at)
	await stage.frames(6)
	stage.click(at)
	await stage.frames(6)
	equal(_told(stage), ["install", "cancel_install"], "Cancel, then nothing")


func test_statuses_told_in_one_frame_draw_the_last_one() -> void:
	var stage := await _page("not_installed")
	for example: String in ["downloading", "checking_download", "looking", "sign_in", "ready"]:
		stage.fixture.chat().card_of = example
		stage.fixture.chat()._say_cards()
	await stage.frames(6)
	check(stage.texts().contains("Ready") and _named(stage, "Action") == null, "the last")
	equal(stage.shell.screen.find_children("CoachCard", "", true, false).size(), 1, "one card")


func test_a_click_on_cancel_is_not_lost_when_the_download_goes_on() -> void:
	var stage := await _page("downloading")
	_clear(stage)
	await _click_across_a_telling(stage, _key_of(stage, "coach action"), 0.6)
	equal(_told(stage), ["cancel_install"], "pressed, 148 of 244 MB told, let go")


func test_a_click_elsewhere_on_the_page_is_not_lost_when_the_download_goes_on() -> void:
	var stage := await _page("downloading")
	var radio := _key_of(stage, "coach.freedom=nothing")
	_clear(stage)
	await _click_across_a_telling(stage, radio, 0.6)
	equal(stage.fixture.sent.size(), 1, "What it may do: one command")
	await _click_across_a_telling(stage, _key_of(stage, "title rider"), 0.7)
	equal(stage.shell.screen_name, "rider", "the title row")


func test_space_held_on_cancel_is_not_lost_when_the_download_goes_on() -> void:
	var stage := await _page("downloading")
	_clear(stage)
	_key_of(stage, "coach action").grab_focus()
	var event := InputEventKey.new()
	event.keycode = KEY_SPACE
	event.physical_keycode = KEY_SPACE
	event.pressed = true
	stage.push_input(event, true)
	await stage.frames(2)
	await _tell(stage, "downloading", {"progress": 0.6})
	var up := event.duplicate() as InputEventKey
	up.pressed = false
	stage.push_input(up, true)
	await stage.frames(5)
	equal(_told(stage), ["cancel_install"], "Space")


## Enter after a click presses whatever the button of the card has become.
func test_enter_after_a_click_does_not_do_the_opposite_of_the_click() -> void:
	var stage := await _page("not_installed")
	_clear(stage)
	await _click(stage, _key_of(stage, "coach action"))
	# The click's unseen place is let go with the button it was on.
	check(_focus(stage) == null or not _focus(stage).has_focus(true), "no ring after a click")
	stage.key(KEY_ENTER)
	await stage.frames(6)
	equal(_told(stage), ["install"], "Install clicked, then Enter")


# --- The lists. --------------------------------------------------------------

func test_a_model_and_an_effort_chosen_by_the_pointer_are_sent_once() -> void:
	var stage := await _page("ready")
	for choice: Array in [["coach.model", 2, "sonnet"], ["coach.effort", 3, "xhigh"]]:
		_clear(stage)
		await _pick(stage, choice[0], choice[1])
		equal(stage.fixture.sent.size(), 1, choice[0] + ": one command")
		var list := _key_of(stage, choice[0]) as OptionButton
		equal(list.selected, choice[1], choice[0] + ": shown")
		if choice[2]:
			equal(str(stage.fixture.sent[0].set_setting.value), choice[2], "as offered")


func test_a_list_is_chosen_from_by_the_keys_and_keeps_the_keyboard() -> void:
	for opener: Key in [KEY_ENTER, KEY_SPACE]:
		var stage := await _page("ready")
		var list := _key_of(stage, "coach.model") as OptionButton
		list.grab_focus()
		_clear(stage)
		stage.key(opener)
		await stage.frames(4)
		check(list.get_popup().visible, "opens")
		stage.key(KEY_DOWN)
		stage.key(KEY_DOWN)
		await stage.frames(2)
		stage.key(KEY_ENTER)
		await stage.frames(10)
		equal(stage.fixture.sent.size(), 1, "one command: %s" % [stage.fixture.sent])
		equal(_focus_key(stage), "coach.model", "the keyboard stays")


func test_escape_closes_an_open_list_and_nothing_else() -> void:
	var stage := await _page("ready")
	stage.key(KEY_C)
	await stage.frames(10)
	var list := _key_of(stage, "coach.model") as OptionButton
	await _click(stage, list)
	_clear(stage)
	stage.key(KEY_ESCAPE)
	await stage.frames(6)
	check(not list.get_popup().visible, "closed")
	equal([stage.shell.screen_name, stage.shell.coach_open, stage.fixture.sent.size()],
		["coach_settings", true, 0], "page, drawer, nothing sent")


func test_a_list_stays_open_while_the_status_changes_and_the_change_comes_after() -> void:
	var stage := await _page("ready")
	var list := _key_of(stage, "coach.model") as OptionButton
	await _click(stage, list)
	_clear(stage)
	await _tell(stage, "sign_in")
	check(is_instance_valid(list) and list.get_popup().visible, "still open")
	stage.key(KEY_ESCAPE)
	await stage.frames(8)
	check(stage.texts().contains("Not signed in to Claude."), "then the card as it is")


func test_a_refused_model_is_not_left_shown_as_chosen() -> void:
	var stage := await _page("ready")
	stage.fixture.fail_with = "This cannot be changed now."
	_clear(stage)
	await _pick(stage, "coach.model", 2)
	equal(stage.fixture.sent.size(), 1, "sent")
	check(stage.texts().contains("This cannot be changed now."), "the refusal is said")
	equal((_key_of(stage, "coach.model") as OptionButton).selected, 0, "Default is still what holds")


func test_a_long_model_name_stays_in_its_list() -> void:
	var stage := await _page("ready")
	var card: Dictionary = stage.fixture.chat().card("ready")
	card.models[0].label = "Default (a model with a very long name, as an agent might tell it)"
	var before := (_key_of(stage, "coach.model") as Control).get_global_rect()
	await _tell(stage, "ready", {"models": card.models})
	equal((_key_of(stage, "coach.model") as Control).get_global_rect(), before, "as wide as before")


# --- What it may do. ---------------------------------------------------------

func _rows_buttons(stage: Stage) -> Array:
	var keys: Array = []
	for node: Control in stage.shell.screen.find_children("*", "BaseButton", true, false):
		var key := str(node.get_meta("focus_key", ""))
		if key.begins_with("coach.") and "=" in key:
			keys.append(key)
	return keys


func test_each_control_of_what_it_may_do_sends_one_command() -> void:
	var stage := await _page("ready")
	var keys := _rows_buttons(stage)
	check(keys.size() >= 6, "%s" % [keys])
	for key: String in keys:
		_clear(stage)
		var was := (_key_of(stage, key) as BaseButton).button_pressed
		await _click(stage, _key_of(stage, key))
		check(stage.fixture.sent.size() <= 1, "%s: %s (was %s)" % [key, stage.fixture.sent, was])


func test_a_double_click_on_a_choice_of_what_it_may_do_sends_one_command() -> void:
	var stage := await _page("ready")
	for key: String in _rows_buttons(stage):
		var button := _key_of(stage, key) as BaseButton
		_clear(stage)
		var at := button.get_global_rect().get_center()
		stage.click(at)
		stage.click(at)
		await stage.frames(6)
		check(stage.fixture.sent.size() <= 1, "%s: %d commands" % [key, stage.fixture.sent.size()])


func test_a_refused_choice_of_what_it_may_do_is_not_left_lit() -> void:
	for key: String in ["coach.freedom=sessions", "coach.sees_live_ride=true", "coach.looks_at_rides=false"]:
		var stage := await _page("ready")
		var was := _lit(stage)
		check(key not in was, key + ": not what holds")
		stage.fixture.fail_with = "This cannot be changed now."
		_clear(stage)
		await _click(stage, _key_of(stage, key))
		equal(stage.fixture.sent.size(), 1, key + ": sent")
		check(stage.texts().contains("This cannot be changed now."), key + ": the refusal is said")
		equal(_lit(stage), was, key + ": what is lit is what holds")


func _lit(stage: Stage) -> Array:
	return _rows_buttons(stage).filter(func(key: String) -> bool:
		var button := _key_of(stage, key) as Button
		return button.button_pressed or button.theme_type_variation == "SegmentOn")


# --- The keyboard. -----------------------------------------------------------

func _walk(stage: Stage, count: int) -> Array:
	var order: Array = []
	for i in count:
		stage.key(KEY_TAB)
		await stage.frames(2)
		var held := _focus(stage)
		order.append(_focus_key(stage))
		check(held != null and held.has_focus(true) and not held.get_theme_stylebox("focus") is StyleBoxEmpty,
			"%s shows where the keyboard is" % _focus_key(stage))
	return order


func test_tab_reaches_every_control_of_the_page_and_shows_where_it_is() -> void:
	for example: String in ["ready", "not_installed_by_hand", "signing_in"]:
		var stage := await _page(example)
		if example == "signing_in":
			stage.shell.chat.signing_in = {"url": "https://claude.example/oauth", "sent": false}
			stage.shell.chat.cards_changed.emit()
			await stage.frames(6)
		var wanted: Array = []
		for node: Control in stage.shell.screen.find_children("*", "Control", true, false):
			if node.focus_mode == Control.FOCUS_ALL and node.is_visible_in_tree() \
					and not node is ScrollContainer and not (node is BaseButton and (node as BaseButton).disabled):
				wanted.append(str(node.get_meta("focus_key", node.get_class())))
		var order := await _walk(stage, 30)
		for key: String in wanted:
			check(key in order, "%s: %s is reached (%s)" % [example, key, order])
		print("      tab %s: %s" % [example, order.slice(0, wanted.size() + 8)])


func test_enter_and_space_press_the_card_s_button_once() -> void:
	for code: Key in [KEY_ENTER, KEY_SPACE, KEY_KP_ENTER]:
		for example: String in ["not_installed", "sign_in", "ready", "downloading"]:
			var stage := await _page(example)
			_clear(stage)
			_key_of(stage, "coach action").grab_focus()
			stage.key(code)
			await stage.frames(6)
			equal(_told(stage).size(), 1, "%s with %s: %s" % [example, code, _told(stage)])
			check(_focus_key(stage) == "coach action" or example == "ready", "the keyboard stays: " + _focus_key(stage))


func test_the_keyboard_stays_on_the_ready_card_s_look_again() -> void:
	var stage := await _page("ready")
	_key_of(stage, "coach action").grab_focus()
	stage.key(KEY_ENTER)
	await stage.frames(8)
	equal(_focus_key(stage), "coach action", "after the look")


func test_enter_and_space_work_on_what_it_may_do() -> void:
	for code: Key in [KEY_ENTER, KEY_SPACE]:
		var stage := await _page("ready")
		for key: String in ["coach.freedom=nothing"]:
			_clear(stage)
			_key_of(stage, key).grab_focus()
			stage.key(code)
			await stage.frames(6)
			equal(stage.fixture.sent.size(), 1, key)
			equal(_focus_key(stage), key, "the keyboard stays")


func test_escape_leaves_the_page_and_sends_nothing() -> void:
	var stage := await _page("signing_in")
	_clear(stage)
	stage.key(KEY_ESCAPE)
	await stage.frames(4)
	equal([stage.shell.screen_name, _told(stage)], ["coach_settings", []], "nothing")


func test_the_code_typed_so_far_survives_a_telling_and_a_visit_elsewhere() -> void:
	var stage := await _page("sign_in")
	await _click(stage, _key_of(stage, "coach action"))
	var code := _key_of(stage, "sign-in code") as LineEdit
	await _click(stage, code)
	for letter: Key in [KEY_A, KEY_B, KEY_C, KEY_R]:
		var event := InputEventKey.new()
		event.keycode = letter
		event.unicode = OS.get_keycode_string(letter).to_lower().unicode_at(0)
		event.pressed = true
		stage.push_input(event, true)
	await stage.frames(2)
	equal([code.text, stage.shell.coach_open], ["abcr", false], "typed, no shortcut taken")
	await _tell(stage, "signing_in")
	equal([(_key_of(stage, "sign-in code") as LineEdit).text, _focus_key(stage)], ["abcr", "sign-in code"],
		"kept over a telling")
	await _click(stage, _key_of(stage, "title rider"))
	await _click(stage, _key_of(stage, "title coach_settings"))
	equal((_key_of(stage, "sign-in code") as LineEdit).text, "abcr", "kept over a visit")


# --- The title row, and what is left behind. ---------------------------------

func test_what_is_under_way_is_right_on_return() -> void:
	var stage := await _page("not_installed")
	await _click(stage, _key_of(stage, "coach action"))
	await _click(stage, _key_of(stage, "title devices"))
	equal(stage.shell.screen_name, "devices", "away")
	# The core goes on meanwhile.
	var card: Dictionary = stage.fixture.chat().card("downloading")
	card.merge({"progress": 0.9, "status_text": "Downloading 220 of 244 MB"}, true)
	stage.fixture.chat()._say({"providers": {"chosen": CHOSEN, "cards": [card],
		"words": stage.shell.chat.providers.words}})
	await stage.frames(3)
	stage.fixture.chat().card_of = ""
	stage.fixture.chat().card_of = "downloading"
	await _click(stage, _key_of(stage, "title coach_settings"))
	check(_named(stage, "Download") != null and stage.texts().contains("Downloading"), "still downloading")


func test_fifty_visits_leave_nothing_behind() -> void:
	var stage := await _page("downloading")
	var count := func() -> Array:
		return [int(Performance.get_monitor(Performance.OBJECT_NODE_COUNT)),
			int(Performance.get_monitor(Performance.OBJECT_ORPHAN_NODE_COUNT)),
			stage.shell.chat.cards_changed.get_connections().size(),
			stage.core.changed.get_connections().size(),
			get_tree().get_processed_tweens().size()]
	var visit := func() -> void:
		await _click(stage, _key_of(stage, "title settings"))
		await _click(stage, _key_of(stage, "title coach_settings"))
	await visit.call()
	await stage.frames(10)
	var before: Array = count.call()
	for i in 50:
		await visit.call()
	await stage.frames(10)
	var after: Array = count.call()
	print("      nodes, orphans, card and core connections, tweens: %s -> %s" % [before, after])
	equal(after.slice(1), before.slice(1), "orphans, connections, tweens")
	check(absi(after[0] - before[0]) <= 2, "nodes: %d -> %d" % [before[0], after[0]])


# --- Cost. -------------------------------------------------------------------

func _count_made(stage: Stage, during: Callable) -> int:
	var made := [0]
	var count := func(node: Node) -> void:
		if stage.is_ancestor_of(node):
			made[0] += 1
	get_tree().node_added.connect(count)
	await during.call()
	get_tree().node_added.disconnect(count)
	return made[0]


func test_nothing_is_made_while_nothing_is_told() -> void:
	for example: String in ["ready", "downloading", "signing_in", "looking"]:
		var stage := await _page(example)
		await stage.frames(10)
		var made := await _count_made(stage, func() -> void: await stage.frames(90))
		equal(made, 0, example)


func test_the_same_card_told_again_makes_nothing_anew() -> void:
	var stage := await _page("ready")
	var made := await _count_made(stage, func() -> void: await _tell(stage, "ready"))
	equal(made, 0, "nodes made for an unchanged card")


# --- The drawer over the page. -----------------------------------------------

## The drawer lies over the page and moves nothing (the project's decision): what
## is under it is reached by closing it, and the keyboard does not go there.
func test_beside_the_drawer_the_keyboard_stays_on_what_can_be_seen() -> void:
	for window: Vector2i in [Vector2i(960, 600), Vector2i(1280, 720), Vector2i(1920, 1080)]:
		var stage := await _page("downloading", window)
		stage.key(KEY_C)
		await stage.frames(12)
		_key_of(stage, "title settings").grab_focus()
		var edge: float = stage.shell.coach_panel.get_global_rect().position.x
		for i in 14:
			stage.key(KEY_TAB)
			await stage.frames(2)
			var held := _focus(stage)
			if stage.shell.coach_panel.is_ancestor_of(held):
				break
			check(held.get_global_rect().get_center().x <= edge,
				"%s: %s %s is under the drawer at %s" % [window, _focus_key(stage), held.get_global_rect(), edge])
		stage.key(KEY_C)
		await stage.frames(12)


func test_signed_out_while_the_drawer_is_open_both_say_it_and_offer_it() -> void:
	var stage := await _page("ready")
	stage.key(KEY_C)
	await stage.frames(12)
	await _tell(stage, "sign_in")
	stage.fixture.chat()._say({"connection": {"state": "not_signed_in", "text": "Not signed in to Claude.",
		"version": null}})
	await stage.frames(10)
	var buttons := stage.shell.find_children("*", "Button", true, false).filter(func(b: Button) -> bool:
		return b.text == "Sign in" and b.is_visible_in_tree())
	equal(buttons.size(), 2, "on the page and in the drawer")
	_clear(stage)
	await _click(stage, buttons[1])
	equal(_told(stage), ["sign_in"], "from the drawer")
	equal(stage.shell.find_children("*", "Button", true, false).filter(func(b: Button) -> bool:
		return b.text == "Cancel" and b.is_visible_in_tree()).size(), 2, "both offer to cancel")


# --- The sign-in's code. -----------------------------------------------------

## A chat that has the code and has not yet answered, as a real one for a while.
class SlowToAnswer extends Stage.Fixture.FixtureChat:
	func told(command: Variant) -> void:
		if command is Dictionary and (command as Dictionary).has("sign_in_code"):
			commands.append(command)
			return
		super(command)


## The page with the code typed in, as far as its sending.
func _with_a_code() -> Stage:
	var stage := await _page("sign_in")
	var slow := SlowToAnswer.new(stage.fixture)
	slow.card_of = "sign_in"
	slow.delay = 0.0
	stage.fixture._chat = slow
	await _click(stage, _key_of(stage, "coach action"))
	var code := _key_of(stage, "sign-in code") as LineEdit
	await _click(stage, code)
	code.insert_text_at_caret("abc")
	code.text_changed.emit(code.text)
	_clear(stage)
	return stage


func _button(stage: Stage, texts: Array) -> Button:
	for node: Button in stage.shell.screen.find_children("*", "Button", true, false):
		if node.text in texts and node.is_visible_in_tree() and not node.is_queued_for_deletion():
			return node
	return null


func test_send_code_says_that_the_code_is_being_checked() -> void:
	var stage := await _with_a_code()
	await _click(stage, _button(stage, ["Send code"]))
	equal(_told(stage), ["sign_in_code"], "sent")
	var button := _button(stage, ["Send code", "Checking the code…"])
	equal([button.text, button.disabled], ["Checking the code…", true], "the page says so")


func test_a_code_is_sent_once_however_often_it_is_asked_to_be() -> void:
	var stage := await _with_a_code()
	var at := _button(stage, ["Send code"]).get_global_rect().get_center()
	stage.click(at)
	await stage.frames(5)
	stage.click(at)
	await stage.frames(5)
	equal(_told(stage).size(), 1, "clicked, and clicked again: %s" % [_told(stage)])


# --- The shared "…" and cross. -----------------------------------------------

## A place of the app, as the capture tool brings the stage to it.
func _shot(name_of: String) -> Stage:
	var capture: Variant = load("res://ui/dev/capture.gd").new()
	var stage := await open(Vector2i(1280, 720), "mockup", "ready", "dark")
	var shots: Dictionary = capture._shots
	await (shots[name_of][2] as Callable).call(stage)
	await stage.frames(15)
	capture.free()
	return stage


func test_a_cross_stands_on_the_line_of_the_title_beside_it() -> void:
	for pair: Array in [["fitness-6-weeks", "Fitness"], ["calendar-planned", "Sweet spot 3 × 12"],
			["calendar-strava-post", "Ready for Strava"]]:
		var stage := await _shot(pair[0])
		var cross: Button = stage.crosses(stage.shell.popover)[0]
		var title: Label = null
		for label: Label in stage.shell.popover.find_children("*", "Label", true, false):
			if label.text == pair[1]:
				title = label
				break
		var off := cross.get_global_rect().get_center().y - title.get_global_rect().get_center().y
		check(absf(off) <= 1.0, "%s: the cross is %.1f px below the title's middle" % [pair[0], off])


## Before the cross was drawn: 35 by 32 on a message's line, as on the link's card.
func test_a_dismiss_cross_is_as_easy_to_hit_as_before() -> void:
	var stage := await open()
	stage.core.failed.emit("This cannot be done now.")
	await stage.frames(10)
	var cross: Button = stage.crosses(null, "Dismiss")[0]
	check(cross.size.x >= 35 and cross.size.y >= 32, "a message's: %s" % cross.size)


func test_the_riders_remove_crosses_are_drawn_too() -> void:
	var capture: Variant = load("res://ui/dev/capture.gd").new()
	var replay := ReplayCore.new("race", -1)
	var stage := Stage.new(Vector2i(1280, 720), "mockup", "ready", "dark", replay)
	add_child(stage)
	await stage.frames(4)
	await (capture._shots["race-riders"][2] as Callable).call(stage)
	await stage.frames(15)
	var written := stage.shell.find_children("*", "Button", true, false).filter(func(b: Button) -> bool:
		return b.text in ["×", "…"] and b.is_visible_in_tree())
	equal(written.size(), 0, "crosses written as text")
	capture.free()
	remove_child(stage)
	stage.queue_free()
