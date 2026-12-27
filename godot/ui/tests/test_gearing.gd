extends TestCase
## The bicycle's gears: the row in the settings and its pop-up.


func _open() -> Stage:
	var stage := await open()
	stage.shell.go("settings")
	await stage.frames(5)
	_button(stage, stage.shell.screen, "gearing").pressed.emit()
	await stage.frames(5)
	return stage


func _button(stage: Stage, under: Node, key: String) -> BaseButton:
	for node in under.find_children("*", "BaseButton", true, false):
		if str(node.get_meta("focus_key", "")) == key and node.is_visible_in_tree():
			return node
	check(false, "there is a button " + key)
	return null


func _editor(stage: Stage) -> GearingEditor:
	for node in stage.shell.popover.find_children("*", "", true, false):
		if node is GearingEditor:
			return node
	return null


func _list(stage: Stage, key: String) -> OptionButton:
	return _button(stage, _editor(stage), key) as OptionButton


func _fields(stage: Stage, part: String) -> Array:
	return _editor(stage).find_children("*", "LineEdit", true, false).filter(
		func(n: Node) -> bool: return str(n.get_meta("focus_key", "")).begins_with(part + " "))


## The index of the list's line that begins with `words`.
func _line(list: OptionButton, words: String) -> int:
	for i in list.item_count:
		if list.get_item_text(i).begins_with(words):
			return i
	check(false, "the list has " + words)
	return -1


func _pick(stage: Stage, key: String, words: String) -> void:
	var list := _list(stage, key)
	var index := _line(list, words)
	list.select(index)
	list.item_selected.emit(index)
	await stage.frames(3)


## The commands sent about gears, with whole numbers.
func _sent(stage: Stage) -> Array:
	var made := []
	for command: Dictionary in stage.fixture.sent:
		for name_of: String in ["set_chainrings", "set_cassette"]:
			if command.has(name_of):
				made.append([name_of, command[name_of].teeth.map(func(t: Variant) -> int: return int(t))])
	return made


func test_the_row_says_what_the_bicycle_has_and_opens_the_pop_up() -> void:
	var stage := await _open()
	var said := stage.fixture.object_of("gearing")
	check((_button(stage, stage.shell.screen, "gearing") as Button).text.begins_with(said.text), "the core's words")
	check(_editor(stage) != null, "the pop-up is open")
	var bars: GearingEditor.Bars = _editor(stage).find_children("*", "", true, false).filter(
		func(n: Node) -> bool: return n is GearingEditor.Bars)[0]
	equal(bars.gears.size(), said.gears.size(), "a bar for each gear")
	check(stage.texts().contains(said.gears_text), "summed up by the core")
	for button: Button in _editor(stage).find_children("*", "Button", true, false):
		if button.text == "Done":
			button.pressed.emit()
	await stage.frames(3)
	check(stage.shell.popover == null, "Done closes")
	equal(_sent(stage), [], "and sends nothing")


func test_a_preset_is_sent_as_the_core_offers_it() -> void:
	var stage := await _open()
	await _pick(stage, "cassette", "11-28")
	equal(_sent(stage).size(), 1, "one command")
	equal(_sent(stage)[0][0], "set_cassette", "the cassette's")
	check(_fields(stage, "cassette").is_empty(), "no teeth are typed")


func test_another_number_of_chainrings_is_only_shown_until_one_is_picked() -> void:
	var stage := await _open()
	_button(stage, _editor(stage), "rings 1×").pressed.emit()
	await stage.frames(3)
	equal(_sent(stage), [], "looking sends nothing")
	equal(_list(stage, "chainrings").selected, -1, "none of them is the bicycle's")
	await _pick(stage, "chainrings", "42")
	equal(_sent(stage), [["set_chainrings", [42]]], "the picked one")


func test_other_teeth_are_typed_and_sent_whole() -> void:
	var stage := await _open()
	await _pick(stage, "chainrings", GearingEditor.OTHER)
	var fields := _fields(stage, "chainrings")
	equal(fields.size(), 2, "one for each chainring")
	equal(_sent(stage), [], "nothing yet")
	fields[1].text = "48"
	fields[1].text_changed.emit("48")
	fields[1].text_submitted.emit("48")
	await stage.frames(3)
	equal(_sent(stage), [["set_chainrings", [34, 48]]], "both of them")


func test_a_cog_is_added_and_removed() -> void:
	var stage := await _open()
	await _pick(stage, "cassette", GearingEditor.OTHER)
	var had := _fields(stage, "cassette").size()
	_button(stage, _editor(stage), "add cassette").pressed.emit()
	await stage.frames(3)
	equal(_fields(stage, "cassette").size(), had + 1, "one more field")
	equal(_sent(stage), [], "nothing while it is empty")
	var last: LineEdit = _fields(stage, "cassette")[-1]
	last.text = "40"
	last.text_changed.emit("40")
	last.text_submitted.emit("40")
	await stage.frames(3)
	equal(_sent(stage)[-1][1].size(), had + 1, "sent with it")
	_button(stage, _editor(stage), "remove cassette").pressed.emit()
	await stage.frames(3)
	equal(_sent(stage)[-1][1].size(), had, "and without it")


func test_what_the_core_refuses_is_said_and_what_was_typed_stays() -> void:
	var stage := await _open()
	await _pick(stage, "chainrings", GearingEditor.OTHER)
	stage.fixture.fail_with = "A chainring has 20 to 70 teeth, not 500."
	var field: LineEdit = _fields(stage, "chainrings")[1]
	field.text = "500"
	field.text_changed.emit("500")
	field.text_submitted.emit("500")
	await stage.frames(3)
	check(stage.texts().contains("A chainring has 20 to 70 teeth, not 500."), "the core's sentence")
	equal((_fields(stage, "chainrings")[1] as LineEdit).text, "500", "as typed")
	field = _fields(stage, "chainrings")[1]
	field.text = "fifty"
	field.text_changed.emit("fifty")
	field.text_submitted.emit("fifty")
	await stage.frames(3)
	check(stage.texts().contains("“fifty” is not a number of teeth."), "what is no number")


## Until the core has answered everything that was sent.
func _answered(stage: Stage) -> void:
	while not stage.fixture._replies.is_empty():
		await get_tree().process_frame


func _focused(stage: Stage) -> Control:
	return stage.shell.get_viewport().gui_get_focus_owner()


## As the rider does it: the field has the keyboard, and `text` is typed over its.
func _type(stage: Stage, field: LineEdit, text: String) -> void:
	field.grab_focus()
	if not field.is_editing():
		stage.key(KEY_ENTER)
	check(field.is_editing(), "typing")
	field.select_all()
	var heard := []
	field.text_changed.connect(func(now: String) -> void: heard.append(now))
	for letter in text:
		var event := InputEventKey.new()
		event.unicode = letter.unicode_at(0)
		event.pressed = true
		stage.push_input(event, true)
	equal(field.text, text, "typed")
	# The engine tells of typing a moment later.
	while not heard.has(text):
		await get_tree().process_frame


## The keyboard goes from a field to the pop-up's Done.
func _leave(stage: Stage) -> void:
	check(_focused(stage) is LineEdit, "a field has the keyboard")
	for button: Button in _editor(stage).find_children("*", "Button", true, false):
		if button.text == "Done":
			button.grab_focus()
	check(_focused(stage) is Button, "it is left")


## The chainrings are typed, and the second field's row is refused.
func _refused_row(stage: Stage) -> void:
	await _pick(stage, "chainrings", GearingEditor.OTHER)
	stage.fixture.fail_with = "A chainring has 20 to 70 teeth, not 500."
	await _type(stage, _fields(stage, "chainrings")[1], "500")
	stage.key(KEY_ENTER)
	await _answered(stage)
	equal(_sent(stage), [["set_chainrings", [34, 500]]], "given once")


func test_a_refused_row_is_not_sent_again_on_leaving_nor_by_enter() -> void:
	var stage := await _open()
	await _refused_row(stage)
	var field: LineEdit = _fields(stage, "chainrings")[1]
	equal(_focused(stage), field, "the keyboard's place is kept")
	_leave(stage)
	await _answered(stage)
	# Back to it, Enter without a change, and on to the other field of the row.
	field = _fields(stage, "chainrings")[1]
	field.grab_focus()
	if not field.is_editing():
		stage.key(KEY_ENTER)
	check(field.is_editing(), "typing again")
	stage.key(KEY_ENTER)
	_fields(stage, "chainrings")[0].grab_focus()
	_leave(stage)
	# The same teeth written with a blank are the same row.
	await _type(stage, _fields(stage, "chainrings")[1], "500 ")
	_leave(stage)
	await _answered(stage)
	equal(_sent(stage).size(), 1, "nothing more")
	equal((_fields(stage, "chainrings")[1] as LineEdit).text.strip_edges(), "500", "as typed")
	check(stage.texts().contains("A chainring has 20 to 70 teeth, not 500."), "still said why")


func test_a_row_left_before_the_answer_is_sent_once() -> void:
	var stage := await _open()
	await _pick(stage, "chainrings", GearingEditor.OTHER)
	stage.fixture.fail_with = "No."
	await _type(stage, _fields(stage, "chainrings")[1], "500")
	stage.key(KEY_ENTER)
	_leave(stage)
	await _answered(stage)
	equal(_sent(stage), [["set_chainrings", [34, 500]]], "once")


func test_a_refused_row_that_is_changed_is_sent() -> void:
	var stage := await _open()
	await _refused_row(stage)
	await _type(stage, _fields(stage, "chainrings")[1], "48")
	_leave(stage)
	await _answered(stage)
	equal(_sent(stage).slice(1), [["set_chainrings", [34, 48]]], "the changed one, once")
	check(not stage.texts().contains("A chainring has 20 to 70 teeth, not 500."), "nothing is refused any more")


func test_escape_goes_back_to_the_refused_row_and_it_is_not_sent() -> void:
	var stage := await _open()
	await _refused_row(stage)
	await _type(stage, _fields(stage, "chainrings")[1], "48")
	stage.key(KEY_ESCAPE)
	equal((_fields(stage, "chainrings")[1] as LineEdit).text, "500", "what the field had")
	_leave(stage)
	await _answered(stage)
	equal(_sent(stage).size(), 1, "nothing more")


func test_a_row_that_no_core_heard_can_be_given_again() -> void:
	var stage := await _open()
	await _pick(stage, "chainrings", GearingEditor.OTHER)
	stage.fixture.status = "failed"
	await _type(stage, _fields(stage, "chainrings")[1], "48")
	stage.key(KEY_ENTER)
	await _answered(stage)
	stage.fixture.status = "ready"
	_leave(stage)
	await _answered(stage)
	equal(_sent(stage), [["set_chainrings", [34, 48]], ["set_chainrings", [34, 48]]], "again")
