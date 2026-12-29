extends TestCase
## The Strava card of General: the link in each of its states, as high as what it
## holds, the two codes, the sign-in and the settings.

const StravaStates := preload("res://ui/tests/strava_states.gd")
const SECRET := "0f9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c4b3a2f1e"

var _opened: Array[String] = []

## The states of the drawing.
const STATES := ["not linked", "denied", "signing in", "linked", "ended", "refused"]


func _at(state := "not linked", window := Vector2i(1280, 720), theme := "dark") -> Stage:
	_opened = []
	var stage := await open(window, "mockup", "ready", theme)
	stage.shell.open_outside = func(what: String) -> void: _opened.append(what)
	StravaStates.give(stage, state)
	stage.shell.go("settings")
	await stage.frames(8)
	return stage


func _say(stage: Stage, state: String) -> void:
	StravaStates.give(stage, state)
	await stage.frames(8)


func _body(stage: Stage) -> Control:
	return stage.shell.screen.find_child("StravaBody", true, false)


func _card(stage: Stage) -> Control:
	return _body(stage).get_parent().get_parent()


## The card that a control stands in.
func _card_of(one: Node) -> PanelContainer:
	while not one is PanelContainer or (one as PanelContainer).theme_type_variation != &"Card":
		one = one.get_parent()
	return one


## The padding under what a card holds.
func _foot(card: PanelContainer) -> float:
	return card.get_theme_stylebox("panel").get_margin(SIDE_BOTTOM)


func _sent(stage: Stage, name_of: String) -> Array:
	return stage.fixture.sent.filter(func(command: Dictionary) -> bool: return command.has(name_of)) \
		.map(func(command: Dictionary) -> Variant: return command[name_of])


func _button(stage: Stage, key: String) -> Button:
	for one: Button in _card(stage).find_children("*", "Button", true, false):
		if one.get_meta("focus_key", "") == key:
			return one
	return null


func _secret(stage: Stage) -> LineEdit:
	for one: LineEdit in _card(stage).find_children("*", "LineEdit", true, false):
		if one.secret:
			return one
	return null


func _type_codes(stage: Stage) -> void:
	for one: LineEdit in _card(stage).find_children("*", "LineEdit", true, false):
		one.grab_focus()
		one.text = SECRET if one.secret else "41234"
		one.text_changed.emit(one.text)


## Every text, name, tooltip and remembered word of every node.
func _holds_secret(node: Node) -> Array:
	var found: Array = []
	var said: Array = [str(node.name)]
	for property: String in ["text", "tooltip_text", "placeholder_text"]:
		if node.get(property) != null:
			said.append(str(node.get(property)))
	for meta in node.get_meta_list():
		said.append(str(node.get_meta(meta)))
	if said.any(func(one: String) -> bool: return SECRET in one):
		found.append(node.get_path())
	for child in node.get_children(true):
		found.append_array(_holds_secret(child))
	return found


func test_the_card_ends_under_its_last_row_in_every_state() -> void:
	for window: Array in [[Vector2i(1280, 720), 80], [Vector2i(1280, 720), 100], [Vector2i(1280, 720), 150],
			[Vector2i(1100, 720), 100]]:
		for theme: String in ["dark", "light"]:
			var stage := await _at("not linked", window[0], theme)
			stage.set_zoom(window[1] / 100.0)
			await stage.frames(8)
			for state: String in STATES:
				await _say(stage, state)
				var card := _card(stage).get_global_rect()
				var last := _body(stage).get_child(-1) as Control
				var above := _card_of(stage.find_text("Sync now"))
				check(absf(card.end.y - (last.get_global_rect().end.y + _foot(_card(stage)))) < 0.5, "%s %s %s: its foot" % [window, theme, state])
				check(absf(last.size.y - last.get_combined_minimum_size().y) < 0.5, "%s %s: the last row no higher than it needs" % [window, state])
				equal(_foot(_card(stage)), _foot(above), "%s: padded as the card above" % state)
				check(absf(_card(stage).size.y - _card(stage).get_combined_minimum_size().y) < 0.5, "%s %s: nothing held open" % [window, state])
				for one: Control in _card(stage).find_children("*", "Control", true, false):
					if one is Button or one is Label or one is LineEdit:
						if not one.is_visible_in_tree():
							continue
						check(card.encloses(one.get_global_rect()), "%s %s: inside the card, %s" % [window, state, one])
						check(one.size.x + 0.5 >= one.get_combined_minimum_size().x
							and one.size.y + 0.5 >= one.get_combined_minimum_size().y, "%s %s: whole, %s" % [window, state, one])


func test_each_state_says_the_core_s_words() -> void:
	var stage := await _at()
	var said := StravaStates.account("not linked")
	for words: String in [said.intro, "Client ID", "Client secret", "Link", said.help_title,
			"Send rides to Strava", "Never", "Without a link, you upload the file yourself."]:
		check(stage.texts().contains(words), "not linked: " + words)
	check(not stage.texts().contains("Who sees"), "nothing of who sees a ride without a link")
	await _say(stage, "signing in")
	said = StravaStates.account("signing in")
	for words: String in [said.link_text, "Cancel", said.open_again]:
		check(stage.texts().contains(words), "signing in: " + words)
	check(not _secret(stage).editable, "the fields wait")
	check(_button(stage, "strava help") == null, "nothing to set up while he signs in")
	await _say(stage, "linked")
	said = StravaStates.account("linked")
	for words: String in ["Linked", "Unlink", said.visibility_note, "Always"]:
		check(stage.texts().contains(words), "linked: " + words)
	check(_secret(stage) == null, "no codes once linked")
	for state: String in ["denied", "ended", "refused"]:
		await _say(stage, state)
		var says := _card(stage).find_child("StravaSays", true, false) as Label
		equal(says.text, StravaStates.account(state).problem_text, state + ": the trouble in its sentence")
	for words: String in ["Link again", "Unlink"]:
		check(stage.texts().contains(words), "refused: " + words)


func test_the_codes_are_sent_once_and_the_secret_is_let_go() -> void:
	var stage := await _at()
	_type_codes(stage)
	# Its field had the keyboard with the secret in it.
	_secret(stage).release_focus()
	_secret(stage).grab_focus()
	_button(stage, "strava main").pressed.emit()
	await stage.frames(8)
	equal(_sent(stage, "link_strava"), [{"client_id": "41234", "client_secret": SECRET}], "sent once")
	equal(_secret(stage).text, "", "the field is emptied")
	equal(_holds_secret(stage.shell), [], "and no node has it")
	# Nothing brings it back.
	_secret(stage).grab_focus()
	stage.key(KEY_Z, true)
	await stage.frames(3)
	equal(_secret(stage).text, "", "not by undo")
	stage.key(KEY_ESCAPE)
	await stage.frames(3)
	equal(_secret(stage).text, "", "nor by Escape")
	await _say(stage, "signing in")
	equal(_holds_secret(stage.shell), [], "nor while he signs in")


func test_the_core_s_refusal_stands_in_the_card() -> void:
	var stage := await _at()
	var card := _card(stage).get_global_rect()
	stage.fixture.fail_with = "Type the Client ID."
	_button(stage, "strava main").pressed.emit()
	await stage.frames(10)
	equal(_sent(stage, "link_strava"), [{"client_id": "", "client_secret": ""}], "what is typed is sent")
	var says := _card(stage).find_child("StravaSays", true, false) as Label
	equal(says.text, "Type the Client ID.", "the core's sentence")
	equal(_card(stage).get_global_rect(), card, "nothing moved")
	equal(stage.shell.status.message.visible, false, "and not said at the foot")
	_type_codes(stage)
	stage.fixture.fail_with = "The Client ID is a number."
	_button(stage, "strava main").pressed.emit()
	await stage.frames(10)
	equal(_secret(stage).text, "", "a refused secret is gone all the same")
	await _say(stage, "not linked")
	check(not stage.texts().contains("The Client ID is a number."), "gone when the account is told anew")


func test_the_browser_is_opened_once_a_sign_in() -> void:
	var stage := await _at()
	var url := str(StravaStates.account("signing in").sign_in_url)
	equal(_opened, [], "not before")
	await _say(stage, "signing in")
	equal(_opened, [url], "when it appears")
	await _say(stage, "signing in")
	stage.shell.go("home")
	await stage.frames(4)
	stage.shell.go("settings")
	await stage.frames(6)
	equal(_opened, [url], "not again, whatever is made anew")
	_button(stage, "strava again").pressed.emit()
	equal(_opened, [url, url], "but when asked")
	_button(stage, "strava main").pressed.emit()
	await stage.frames(4)
	equal(_sent(stage, "cancel_strava_sign_in"), [null], "it can be given up")
	await _say(stage, "not linked")
	await _say(stage, "signing in")
	equal(_opened, [url, url, url], "and the next one opens")


func test_unlink_asks_and_link_again_signs_in() -> void:
	var stage := await _at("linked")
	_button(stage, "strava unlink").pressed.emit()
	await stage.frames(6)
	check(stage.texts().contains(StravaStates.account("linked").offers[0].confirm_text), "the core's question")
	check(stage.press("Cancel"), "not after all")
	await stage.frames(6)
	equal(_sent(stage, "unlink_strava"), [], "nothing")
	_button(stage, "strava unlink").pressed.emit()
	await stage.frames(6)
	var yes := stage.shell.popover.find_children("*", "Button", true, false).filter(
		func(one: Button) -> bool: return one.text == "Unlink")
	(yes[0] as Button).pressed.emit()
	await stage.frames(6)
	equal(_sent(stage, "unlink_strava"), [null], "unlinked")
	check(stage.shell.popover == null, "the question is gone")
	await _say(stage, "refused")
	_button(stage, "strava main").pressed.emit()
	await stage.frames(6)
	equal(_sent(stage, "sign_in_strava"), [null], "signed in again")


func test_how_to_set_it_up() -> void:
	var stage := await _at()
	var account := StravaStates.account("not linked")
	_button(stage, "strava help").pressed.emit()
	await stage.frames(6)
	var shown := stage.shell.popover.find_children("*", "Label", true, false).map(
		func(one: Label) -> String: return one.text)
	equal(shown, [account.help_title, "1", account.help_steps[0], "2", account.help_steps[1], "3",
		account.help_steps[2], account.help_note], "the core's steps and note, numbered")
	check(stage.press(account.application_text), "the way there")
	equal(_opened, [account.application_url], "opened")
	stage.key(KEY_ESCAPE)
	await stage.frames(6)
	check(stage.shell.popover == null, "Escape closes it")
	equal(stage.shell.screen_name, "settings", "and only it")


func test_the_settings_stand_in_the_card_alone() -> void:
	var stage := await _at("linked")
	var rows := stage.shell.screen.find_children("*", "HFlowContainer", true, false).filter(
		func(one: Node) -> bool: return one.get_meta("setting", "") == "strava.publish")
	equal(rows.size(), 1, "one row of strava.publish")
	check(_card(stage).is_ancestor_of(rows[0]), "in the card")
	var account: Dictionary = stage.fixture.object_of("strava")
	check(stage.texts().contains(account.visibility_note), "and where it is decided who sees a ride")
	var always := (rows[0] as Node).find_children("*", "Button", true, false).filter(
		func(one: Button) -> bool: return one.text == "Always")
	equal(always.size(), 1, "one Always in the row")
	(always[0] as Button).pressed.emit()
	await stage.frames(3)
	equal(_sent(stage, "set_setting"), [{"key": "strava.publish", "value": "always"}], "the offer's command")


func test_under_intervals_and_without_an_account_no_card() -> void:
	var stage := await _at()
	var intervals := stage.find_text("INTERVALS.ICU")
	check(_card(stage).get_global_rect().position.y > intervals.get_global_rect().position.y, "under it")
	equal(_card(stage).get_global_rect().position.x, intervals.get_parent().get_parent().get_global_rect().position.x,
		"in its column")
	stage.fixture.set_area("strava", {})
	await stage.frames(6)
	check(_body(stage) == null, "none while the core says nothing")


func test_the_keyboard_goes_through_the_card() -> void:
	var stage := await _at()
	var first: LineEdit = _card(stage).find_children("*", "LineEdit", true, false)[0]
	first.grab_focus()
	var order: Array = []
	for i in 6:
		stage.key(KEY_TAB)
		await stage.frames(2)
		var focus := stage.gui_get_focus_owner()
		order.append(str(focus.get_meta("focus_key", "")))
		check(focus.has_focus(true), "its ring shows: %s" % order[-1])
	equal(order.slice(0, 4), ["strava client secret", "strava main", "strava help", "strava.publish=ask"], "in order")
	_secret(stage).grab_focus()
	_secret(stage).text = "abc"
	stage.key(KEY_ESCAPE)
	await stage.frames(3)
	equal(_secret(stage).text, "", "Escape takes back what was typed")
	equal(stage.shell.screen_name, "settings", "and leaves the page where it is")
