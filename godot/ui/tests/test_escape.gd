extends TestCase
## Escape in a text field: a short one gives up what was typed and nothing of it
## is sent, a note keeps it; the next Escape closes the pop-up, and a page stays.

const Summary := preload("res://ui/tests/test_summary.gd")


func _owner(stage: Stage) -> Control:
	return stage.shell.get_viewport().gui_get_focus_owner()


## The field takes the keyboard as it does from the rider, and `text` is typed
## over what it had.
func _type(stage: Stage, field: Control, text: String) -> void:
	field.grab_focus()
	await stage.frames(2)
	check(field.has_focus() and (not field is LineEdit or field.is_editing()), "typing in %s" % field.get_meta("focus_key", "?"))
	field.call("select_all")
	for letter in text:
		var event := InputEventKey.new()
		event.unicode = letter.unicode_at(0)
		event.pressed = true
		stage.push_input(event, true)
	await stage.frames(2)
	equal(field.get("text"), text, "typed")


func _escape(stage: Stage) -> void:
	stage.key(KEY_ESCAPE)
	await stage.frames(5)


func _field(stage: Stage, key: String) -> LineEdit:
	for node: LineEdit in stage.shell.find_children("*", "LineEdit", true, false):
		if str(node.get_meta("focus_key", "")) == key and node.is_visible_in_tree():
			return node
	return null


## The coach's field, which is of several lines.
func _message(stage: Stage) -> GrowingField:
	for node: TextEdit in stage.shell.coach_panel.find_children("*", "TextEdit", true, false):
		if str(node.get_meta("focus_key", "")) == "coach message" and node.is_visible_in_tree():
			return node
	return null


## The field has again `before`, the keyboard's place is on it, and `sent`
## commands have gone out since `count`.
func _given_up(stage: Stage, key: String, before: String, count: int) -> void:
	var field := _field(stage, key)
	check(field != null, "the field is there")
	if not field:
		return
	equal(field.text, before, "%s has what it had" % key)
	equal(_owner(stage), field, "%s keeps the keyboard's place" % key)
	check(not field.is_editing(), "%s: no longer typing" % key)
	equal(stage.fixture.sent.slice(count), [], "%s: nothing sent" % key)


func test_a_profile_s_number_is_given_up_and_the_page_stays() -> void:
	var stage := await open()
	stage.shell.go("rider")
	await stage.frames(6)
	var before := _field(stage, "weight_kg").text
	var count := stage.fixture.sent.size()
	await _type(stage, _field(stage, "weight_kg"), "99")
	await _escape(stage)
	equal(stage.shell.screen_name, "rider", "still on the page")
	_given_up(stage, "weight_kg", before, count)
	# Nor when the keyboard goes on.
	await _escape(stage)
	equal(stage.shell.screen_name, "rider", "the second Escape does not leave")
	equal(stage.fixture.sent.slice(count), [], "nothing sent")


func test_nothing_of_it_is_sent_when_the_keyboard_goes_on() -> void:
	var stage := await open()
	stage.shell.go("rider")
	await stage.frames(6)
	var count := stage.fixture.sent.size()
	await _type(stage, _field(stage, "weight_kg"), "99")
	await _escape(stage)
	stage.key(KEY_TAB)
	await stage.frames(4)
	check(_owner(stage) != _field(stage, "weight_kg"), "Tab goes on")
	equal(stage.fixture.sent.slice(count), [], "nothing sent on leaving")


## The page is made anew while the number is half typed: what Escape goes back
## to is what the field had, not what had been typed by then.
func test_a_page_made_anew_under_the_typing_does_not_change_what_is_gone_back_to() -> void:
	var stage := await open()
	stage.shell.go("rider")
	await stage.frames(6)
	var before := _field(stage, "weight_kg").text
	var count := stage.fixture.sent.size()
	await _type(stage, _field(stage, "weight_kg"), "99")
	stage.shell.screen.queue_refresh()
	await stage.frames(5)
	equal(_field(stage, "weight_kg").text, "99", "kept through the rebuild")
	await _escape(stage)
	_given_up(stage, "weight_kg", before, count)


## After Enter has given a value, that is what there is to go back to.
func test_what_enter_has_given_is_what_is_gone_back_to() -> void:
	var stage := await open()
	stage.shell.go("rider")
	await stage.frames(6)
	await _type(stage, _field(stage, "weight_kg"), "99")
	stage.key(KEY_ENTER)
	await stage.frames(5)
	var given := _field(stage, "weight_kg").text
	stage.key(KEY_ENTER)
	await stage.frames(2)
	var count := stage.fixture.sent.size()
	await _type(stage, _field(stage, "weight_kg"), "77")
	await _escape(stage)
	_given_up(stage, "weight_kg", given, count)


func test_the_bike_s_weight_is_given_up() -> void:
	var stage := await open()
	stage.shell.go("rider")
	await stage.frames(6)
	var before := _field(stage, "bike").text
	var count := stage.fixture.sent.size()
	await _type(stage, _field(stage, "bike"), "99")
	await _escape(stage)
	_given_up(stage, "bike", before, count)


func test_the_settings_fields_are_given_up() -> void:
	var stage := await open()
	stage.shell.go("settings")
	await stage.frames(8)
	var keys := []
	for field: LineEdit in stage.shell.screen.find_children("*", "LineEdit", true, false):
		# (The engine's lists carry a search field of their own, never shown.)
		if field.editable and field.is_visible_in_tree():
			keys.append(str(field.get_meta("focus_key")))
	check(keys.size() > 1, "there are fields: %s" % [keys])
	for key: String in keys:
		var before := _field(stage, key).text
		var count := stage.fixture.sent.size()
		await _type(stage, _field(stage, key), "12")
		await _escape(stage)
		equal(stage.shell.screen_name, "settings", "%s: still on the page" % key)
		_given_up(stage, key, before, count)
	await _escape(stage)
	equal(stage.shell.screen_name, "settings", "the second Escape does not leave")


func test_a_cog_s_teeth_are_given_up_and_never_sent() -> void:
	var stage := await open()
	stage.shell.go("settings")
	await stage.frames(8)
	var gears := stage.shell.screen.find_children("*", "Button", true, false).filter(
		func(node: Node) -> bool: return (node as Button).text.contains("speed"))
	(gears[0] as Button).pressed.emit()
	await stage.frames(10)
	var editor := stage.shell.popover
	var cassette: OptionButton = editor.find_children("*", "OptionButton", true, false).filter(
		func(node: Node) -> bool: return str(node.get_meta("focus_key", "")) == "cassette")[0]
	var other := cassette.item_count - 1
	cassette.select(other)
	cassette.item_selected.emit(other)
	await stage.frames(8)
	var before := _field(stage, "cassette 0").text
	var count := stage.fixture.sent.size()
	await _type(stage, _field(stage, "cassette 0"), "9")
	await _escape(stage)
	check(stage.shell.popover != null, "still open")
	_given_up(stage, "cassette 0", before, count)
	await _escape(stage)
	check(stage.shell.popover == null, "the second Escape closes")
	equal(stage.fixture.sent.slice(count), [], "nothing sent on leaving")


func test_a_note_is_kept() -> void:
	var stage := await open()
	stage.shell.screen.call("open_ride", Summary.RIDE)
	await stage.frames(10)
	var count := stage.fixture.sent.size()
	await _type(stage, _field(stage, "ride note"), "Heavy legs")
	await _escape(stage)
	check(stage.shell.popover != null, "still open")
	equal(_field(stage, "ride note").text, "Heavy legs", "kept")
	equal(stage.fixture.sent.slice(count),
		[{"annotate_ride": {"id": Summary.RIDE, "annotation": {"note": "Heavy legs"}}}], "and given, once")
	equal(_owner(stage), _field(stage, "ride note"), "the place stays")
	await _escape(stage)
	check(stage.shell.popover == null, "the second Escape closes")


## The coach's message is a note too: one Escape closes the panel, and what was
## typed is there when it is opened again.
func test_the_message_to_the_coach_is_not_lost() -> void:
	var stage := await open()
	stage.shell.ask_coach()
	await stage.frames(10)
	await _type(stage, _message(stage), "About Friday")
	var count := stage.fixture.sent.size()
	await _escape(stage)
	check(_message(stage) == null, "the panel is closed")
	equal(stage.shell.chat.draft, "About Friday", "the draft")
	equal(stage.fixture.sent.slice(count), [], "nothing sent")
	stage.shell.toggle_coach(true)
	await stage.frames(8)
	equal(_message(stage).text, "About Friday", "there again")


## The account's two are given only with Connect: what is typed in them is a
## draft, which is given up with it.
func test_the_account_s_fields_are_given_up_with_their_draft() -> void:
	var stage := await open()
	stage.shell.go("settings")
	await stage.frames(8)
	stage.fixture.set_area("sync", {"account": "not_connected", "state_text": "not connected", "differences": []})
	await stage.frames(8)
	for key: String in ["athlete id", "api key"]:
		var count := stage.fixture.sent.size()
		await _type(stage, _field(stage, key), "i99")
		await _escape(stage)
		equal(stage.shell.screen_name, "settings", "%s: still on the page" % key)
		_given_up(stage, key, "", count)
	# Nor has the draft the abandoned id: a page made anew does not bring it back.
	stage.shell.screen.queue_refresh()
	await stage.frames(5)
	equal(_field(stage, "athlete id").text, "", "the draft is given up too")


## A field that only shows something has nothing to give up: Escape is the
## page's, which stays.
func test_a_field_that_is_only_read_does_not_take_the_escape() -> void:
	var stage := await open()
	stage.shell.go("settings")
	await stage.frames(8)
	_field(stage, "data folder").grab_focus()
	await stage.frames(2)
	await _escape(stage)
	equal(stage.shell.screen_name, "settings", "nothing to give up, and nowhere to go")


func test_the_code_to_sign_in_is_given_up() -> void:
	var stage := await open()
	var coach := stage.fixture.chat()
	coach.delay = 0.0
	coach.readiness = "not_logged_in"
	stage.press("Ask your coach…")
	await stage.frames(6)
	stage.press("Sign in")
	await stage.frames(6)
	var sent := coach.commands.size()
	var count := stage.fixture.sent.size()
	await _type(stage, _field(stage, "sign-in code"), "half a code")
	await _escape(stage)
	check(_field(stage, "sign-in code") != null, "the panel stays")
	_given_up(stage, "sign-in code", "", count)
	equal(stage.shell.chat.code_draft, "", "the draft is given up too")
	equal(coach.commands.slice(sent), [], "the coach is told nothing")
	await _escape(stage)
	check(_field(stage, "sign-in code") == null, "the second Escape closes the panel")


func test_a_device_s_new_name_is_given_up() -> void:
	var replay := ReplayCore.new("home")
	close()
	_stage = Stage.new(Vector2i(1440, 900), "mockup", "ready", "dark", replay)
	add_child(_stage)
	await _stage.frames(4)
	_stage.shell.go("devices")
	await _stage.frames(5)
	var address: String = CoreTypes.devices(_stage.core).remembered[0].address
	for node: Button in _stage.shell.screen.find_children("*", "Button", true, false):
		if str(node.get_meta("focus_key", "")) == "rename " + address:
			node.pressed.emit()
			break
	await _stage.frames(5)
	var key := "name " + address
	check(_field(_stage, key) != null, "a field for it")
	if not _field(_stage, key):
		return
	var before := _field(_stage, key).text
	replay.sent.clear()
	await _type(_stage, _field(_stage, key), "My trainer")
	await _escape(_stage)
	equal(_stage.shell.screen_name, "devices", "still on the page")
	equal(_field(_stage, key).text, before, "what it had")
	equal(_owner(_stage), _field(_stage, key), "the keyboard's place")
	_stage.key(KEY_TAB)
	await _stage.frames(4)
	equal(replay.sent, [], "nothing sent, on leaving neither")
	await _escape(_stage)
	check(_field(_stage, key) == null, "the second Escape takes the renaming back")
	equal(_stage.shell.screen_name, "devices", "on the page")


## A rider's name in the race's pop-up is one more short field; only, it is a
## name again once typing ends, and the keyboard is on that.
func test_a_race_rider_s_name_is_given_up() -> void:
	var replay := ReplayCore.new("race")
	RaceStates.local_files(replay)
	close()
	_stage = Stage.new(Vector2i(1440, 900), "mockup", "ready", "dark", replay)
	add_child(_stage)
	await _stage.frames(3)
	_stage.shell.go("start")
	await _stage.frames(10)
	_button(_stage, "riders").grab_focus()
	_button(_stage, "riders").pressed.emit()
	await _stage.frames(16)
	var bot: Dictionary = RaceStates.setup(replay).bots[0]
	var id := str(bot.id)
	_button(_stage, "rename " + id).pressed.emit()
	await _stage.frames(8)
	replay.sent.clear()
	await _type(_stage, _field(_stage, "name " + id), "Zed")
	await _escape(_stage)
	check(_stage.shell.popover != null, "still open")
	check(_field(_stage, "name " + id) == null, "a name again")
	var name_button := _button(_stage, "rename " + id)
	equal(name_button.text if name_button else "", str(bot.name), "his name as it was")
	equal(_owner(_stage), name_button, "the keyboard is on it")
	equal(replay.sent, [], "nothing sent")
	await _escape(_stage)
	check(_stage.shell.popover == null, "the second Escape closes")


func _button(stage: Stage, key: String) -> Button:
	for node: Button in stage.shell.find_children("*", "Button", true, false):
		if str(node.get_meta("focus_key", "")) == key and node.is_visible_in_tree():
			return node
	return null
