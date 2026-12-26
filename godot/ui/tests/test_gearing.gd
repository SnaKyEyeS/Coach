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


## The commands sent about the gear on the trainer.
func _said_of_the_trainer(stage: Stage) -> Array:
	var made := []
	for command: Dictionary in stage.fixture.sent:
		if command.has("learn_trainer_gear"):
			made.append("learn")
		elif command.has("set_trainer_gear"):
			made.append([int(command.set_trainer_gear.chainring), int(command.set_trainer_gear.sprocket)])
	return made


func _has(stage: Stage, key: String) -> bool:
	return _editor(stage).find_children("*", "BaseButton", true, false).any(
		func(n: Node) -> bool: return str(n.get_meta("focus_key", "")) == key and n.is_visible_in_tree())


func test_the_gear_on_the_trainer_is_not_on_the_screen() -> void:
	check(not GearingEditor.shows_trainer_gear, "off unless a test switches it on")
	var stage := await _open()
	check(_editor(stage) != null, "the pop-up is open")
	var controls := _editor(stage).find_children("*", "Control", true, false).filter(
		func(n: Node) -> bool: return str(n.get_meta("focus_key", "")).begins_with("on_trainer"))
	equal(controls.size(), 0, "no list and no field")
	var said: Dictionary = stage.fixture.object_of("gearing").on_trainer
	var texts := stage.texts()
	check(not texts.contains("On the trainer"), "no line for it")
	check(not texts.contains(said.about_text), "nothing about it")
	for button: Button in _editor(stage).find_children("*", "Button", true, false):
		if button.text == "Done":
			button.pressed.emit()
	await stage.frames(3)
	equal(_said_of_the_trainer(stage), [], "and nothing is sent about it")


func test_the_gear_on_the_trainer_is_found_out_until_it_is_said() -> void:
	GearingEditor.shows_trainer_gear = true
	var stage := await _open()
	var list := _list(stage, "on_trainer chainring")
	equal(list.get_item_text(list.selected), "Found out while riding", "as it is")
	check(not _has(stage, "on_trainer sprocket"), "one list only")
	check(_fields(stage, "on_trainer").is_empty(), "and nothing to type")
	check(stage.texts().contains(stage.fixture.object_of("gearing").on_trainer.about_text), "what it is for")
	GearingEditor.shows_trainer_gear = false


func test_a_chainring_is_said_and_taken_back() -> void:
	GearingEditor.shows_trainer_gear = true
	var stage := await _open()
	var first: String = stage.fixture.object_of("gearing").on_trainer.chainrings[0].label
	await _pick(stage, "on_trainer chainring", first)
	equal(_said_of_the_trainer(stage), [[int(first), 14]], "with the Cog's sprocket")
	var sprockets := _list(stage, "on_trainer sprocket")
	equal(sprockets.get_item_text(sprockets.selected), "14 · Zwift Cog", "which is shown")
	await _pick(stage, "on_trainer sprocket", "17")
	equal(_said_of_the_trainer(stage)[-1], [int(first), 17], "another sprocket")
	await _pick(stage, "on_trainer chainring", "Found out while riding")
	equal(_said_of_the_trainer(stage)[-1], "learn", "taken back")
	check(not _has(stage, "on_trainer sprocket"), "one list again")
	GearingEditor.shows_trainer_gear = false


func test_how_far_a_stated_gear_goes_is_the_core_s_to_say() -> void:
	GearingEditor.shows_trainer_gear = true
	var stage := await _open()
	var gearing: Dictionary = stage.fixture.object_of("gearing").duplicate(true)
	gearing.on_trainer.is_learned = false
	gearing.on_trainer.development_text = "7.5 m"
	stage.fixture.set_area("gearing", gearing)
	await stage.frames(3)
	check(stage.texts().contains("7.5 m a turn"), "beside the lists")
	GearingEditor.shows_trainer_gear = false


func test_other_teeth_on_the_trainer_are_typed_and_a_refusal_keeps_them() -> void:
	GearingEditor.shows_trainer_gear = true
	var stage := await _open()
	await _pick(stage, "on_trainer chainring", GearingEditor.OTHER)
	equal(_fields(stage, "on_trainer").size(), 2, "a chainring and a sprocket")
	stage.fixture.fail_with = "A chainring has 20 to 70 teeth, not 5."
	for i in 2:
		var field: LineEdit = _fields(stage, "on_trainer")[i]
		field.text = ["5", "14"][i]
		field.text_changed.emit(field.text)
	(_fields(stage, "on_trainer")[1] as LineEdit).text_submitted.emit("14")
	await stage.frames(3)
	equal(_said_of_the_trainer(stage), [[5, 14]], "both of them")
	check(stage.texts().contains("A chainring has 20 to 70 teeth, not 5."), "the core's sentence")
	equal((_fields(stage, "on_trainer")[0] as LineEdit).text, "5", "as typed")
	GearingEditor.shows_trainer_gear = false
