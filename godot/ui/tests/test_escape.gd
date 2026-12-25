extends TestCase
## Escape in a text field: a short one gives up what was typed and nothing of it
## is sent, a note keeps it; the next Escape closes the pop-up or leaves the page.

const Summary := preload("res://ui/tests/test_summary.gd")


func _owner(stage: Stage) -> Control:
	return stage.shell.get_viewport().gui_get_focus_owner()


## The field takes the keyboard as it does from the rider, and `text` is typed
## over what it had.
func _type(stage: Stage, field: LineEdit, text: String) -> void:
	field.grab_focus()
	await stage.frames(2)
	check(field.is_editing(), "typing in %s" % field.get_meta("focus_key", "?"))
	field.select_all()
	for letter in text:
		var event := InputEventKey.new()
		event.unicode = letter.unicode_at(0)
		event.pressed = true
		stage.push_input(event, true)
	await stage.frames(2)
	equal(field.text, text, "typed")


func _escape(stage: Stage) -> void:
	stage.key(KEY_ESCAPE)
	await stage.frames(5)


func _field(stage: Stage, key: String) -> LineEdit:
	for node: LineEdit in stage.shell.find_children("*", "LineEdit", true, false):
		if str(node.get_meta("focus_key", "")) == key and node.is_visible_in_tree():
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


func test_a_profile_s_number_is_given_up_and_the_next_escape_leaves() -> void:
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
	stage.key(KEY_TAB)
	await stage.frames(4)
	equal(stage.fixture.sent.slice(count), [], "nothing sent on leaving")
	await _escape(stage)
	equal(stage.shell.screen_name, "home", "the second Escape leaves")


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


func test_the_settings_fields_are_given_up() -> void:
	var stage := await open()
	stage.shell.go("settings")
	await stage.frames(8)
	var keys := []
	for field: LineEdit in stage.shell.screen.find_children("*", "LineEdit", true, false):
		if field.editable:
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
	equal(stage.shell.screen_name, "home", "the second Escape leaves")


func test_a_cog_s_teeth_are_given_up_and_never_sent() -> void:
	var stage := await open()
	stage.shell.go("settings")
	await stage.frames(8)
	var gears := stage.shell.screen.find_children("*", "Button", true, false).filter(
		func(node: Node) -> bool: return (node as Button).text.contains("speed"))
	(gears[0] as Button).pressed.emit()
	await stage.frames(10)
	var editor := stage.shell.popover
	var lists := editor.find_children("*", "OptionButton", true, false)
	var cassette := lists[-1] as OptionButton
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
	stage.key(KEY_TAB)
	await stage.frames(6)
	equal(stage.fixture.sent.slice(count), [], "nothing sent on leaving")
	await _escape(stage)
	check(stage.shell.popover == null, "the second Escape closes")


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
	stage.shell.go("home", {"coach": true})
	await stage.frames(10)
	await _type(stage, _field(stage, "coach message"), "About Friday")
	var count := stage.fixture.sent.size()
	await _escape(stage)
	check(_field(stage, "coach message") == null, "the panel is closed")
	equal(stage.shell.chat.draft, "About Friday", "the draft")
	equal(stage.fixture.sent.slice(count), [], "nothing sent")
	stage.shell.screen.call("toggle_coach", true)
	await stage.frames(8)
	equal(_field(stage, "coach message").text, "About Friday", "there again")
