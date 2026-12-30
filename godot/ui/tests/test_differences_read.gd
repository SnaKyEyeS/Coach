extends TestCase
## A second reading of the differences with intervals.icu (issue 156), by
## somebody who did not write them: what the dialog may send, and what it says
## when the core tells it something else while it is open.

const GROUP := "deleted_here"
const MOVED := "session:01a29e96-9b40-7000-8000-00000000000b"
const STEPS := "session:01a29e96-9b40-7000-8000-00000000000c"


func _listed(only: Array = []) -> Stage:
	var stage := await open(Vector2i(1280, 720))
	stage.fixture.differ(only)
	await stage.frames(4)
	stage.shell.open_differences()
	await stage.frames(5)
	return stage


func _button(stage: Stage, key: String) -> Button:
	if stage.shell.popover == null:
		return null
	for button: Button in stage.shell.popover.find_children("*", "Button", true, false):
		if str(button.get_meta("focus_key", "")) == "differences " + key and not button.is_queued_for_deletion():
			return button
	return null


func _press(stage: Stage, key: String) -> void:
	var button := _button(stage, key)
	check(button != null, "there is the button %s: %s" % [key, stage.texts()])
	if button:
		button.pressed.emit()
	await stage.frames(5)


func _row(stage: Stage, id: String) -> Control:
	return stage.shell.popover.find_child("Row " + id.validate_node_name(), true, false)


func _words(under: Node) -> String:
	var all: PackedStringArray = []
	for label: Label in under.find_children("*", "Label", true, false):
		if not label.is_queued_for_deletion():
			all.append(label.text)
	return " | ".join(all)


func _difference(stage: Stage, id: String) -> Dictionary:
	for one: Dictionary in stage.fixture.object_of("sync").differences:
		if str(one.id) == id:
			return one
	return {}


## The core tells a difference otherwise: with another mark, as whatever is asked
## of it by now, and so no longer chosen.
func _is_now(stage: Stage, id: String, mark: String, name_of: String, there: String) -> void:
	var rows: Array = stage.fixture.object_of("sync").differences.duplicate(true)
	for one: Dictionary in rows:
		if str(one.id) != id:
			continue
		one.mark = mark
		one.name = name_of
		one.there.text = there
		for side: String in ["here", "there"]:
			var action := "leave" if one[side].offer.action == "ignore" else str(one[side].offer.action)
			one[side].chosen = false
			one[side].offer.command = {"choose_difference": {"id": id, "mark": mark, "action": action}}
	stage.fixture._set_differences(rows)
	await stage.frames(5)


func _with(stage: Stage, row: Dictionary) -> void:
	var rows: Array = [row] + stage.fixture.object_of("sync").differences
	stage.fixture._set_differences(rows.duplicate(true))
	await stage.frames(5)


func _marks_settled(stage: Stage, from: int) -> Array:
	var marks: Array = []
	for command: Dictionary in stage.fixture.sent.slice(from):
		if command.has("settle_differences"):
			for answer: Dictionary in command.settle_differences.answers:
				marks.append("%s=%s" % [answer.id, answer.mark])
	return marks


func _click(stage: Stage, at: Vector2, is_second := false) -> void:
	for down: bool in [true, false]:
		var event := InputEventMouseButton.new()
		event.button_index = MOUSE_BUTTON_LEFT
		event.pressed = down
		event.double_click = is_second and down
		event.button_mask = MOUSE_BUTTON_MASK_LEFT if down else 0
		event.position = at
		event.global_position = at
		stage.push_input(event, true)
		await stage.frames(1)
	await stage.frames(5)


func test_every_value_of_every_row_sends_its_offers_command_and_nothing_else() -> void:
	var stage := await _listed()
	var ids: Array = stage.fixture.object_of("sync").differences.map(
		func(one: Dictionary) -> String: return str(one.id))
	for id: String in ids:
		for side: String in ["here", "there"]:
			stage = await _listed()
			var offer: Dictionary = _difference(stage, id)[side].offer
			var from := stage.fixture.sent.size()
			await _press(stage, "%s %s" % [id, side])
			equal(stage.fixture.sent.slice(from), [offer.command], "%s %s" % [id, side])
			var settle: Dictionary = stage.fixture.object_of("sync").foot.settle
			from = stage.fixture.sent.size()
			await _press(stage, "settle")
			equal(stage.fixture.sent.slice(from), [settle.command], "%s %s settled" % [id, side])


## The four that are chosen become five before he presses "Settle": what was chosen
## was of the four, and nothing of it goes out for the five.
func test_a_choice_does_not_count_for_a_group_that_grew_under_it() -> void:
	var stage := await _listed()
	await _press(stage, GROUP + " here")
	await _is_now(stage, GROUP, "mark of five", "5 sessions", "Still there, some changed")
	var from := stage.fixture.sent.size()
	check(_button(stage, "settle").disabled, "nothing is chosen any more")
	_button(stage, "settle").grab_focus()
	stage.key(KEY_ENTER)
	await stage.frames(5)
	equal(_marks_settled(stage, from), [], "nothing is settled")


## Of two that are chosen one changes unseen: only the other goes out, and the changed
## one only once it is chosen anew, with its new mark.
func test_what_changed_goes_out_only_once_chosen_anew() -> void:
	for id: String in [GROUP, MOVED, STEPS]:
		var stage := await _listed()
		await _press(stage, id + " here")
		await _press(stage, "figure:ftp_w there")
		var row := _difference(stage, id)
		await _is_now(stage, id, "second", str(row.name), str(row.there.text))
		var from := stage.fixture.sent.size()
		await _press(stage, "settle")
		equal(_marks_settled(stage, from), ["figure:ftp_w=mark of figure:ftp_w"], id)
		from = stage.fixture.sent.size()
		await _press(stage, id + " here")
		await _press(stage, "settle")
		equal(_marks_settled(stage, from), [id + "=second"], id + ", chosen anew")


## And with real clicks: the second of a double click takes nothing back.
func test_a_double_click_on_a_value_leaves_it_chosen() -> void:
	var stage := await _listed()
	var button := _button(stage, STEPS + " here")
	stage.shell.popover._scroll.ensure_control_visible(button)
	await stage.frames(3)
	var at := button.get_global_rect().get_center()
	var from := stage.fixture.sent.size()
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	await _click(stage, at)
	await _click(stage, at, true)
	equal(stage.fixture.sent.size() - from, 1, "one command: %s" % [stage.fixture.sent.slice(from)])
	check(_difference(stage, STEPS).here.chosen, "it stays chosen")
	# A single click then takes it back.
	await _click(stage, at)
	check(not _difference(stage, STEPS).here.chosen, "taken back")


func test_a_double_click_on_settle_settles_once() -> void:
	var stage := await _listed()
	await _press(stage, "figure:ftp_w there")
	var at := _button(stage, "settle").get_global_rect().get_center()
	var from := stage.fixture.sent.size()
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	await _click(stage, at)
	await _click(stage, at, true)
	equal(stage.fixture.sent.size() - from, 1, "one command: %s" % [stage.fixture.sent.slice(from)])
	check(stage.shell.popover != null, "the list stays")


## A choice by the keyboard: the keyboard stays on the value, and nothing is settled
## by it.
func test_the_keyboard_chooses_and_stays_where_it_is() -> void:
	var stage := await _listed()
	_button(stage, STEPS + " here").grab_focus()
	var from := stage.fixture.sent.size()
	stage.key(KEY_ENTER)
	await stage.frames(5)
	check(_difference(stage, STEPS).here.chosen, "chosen")
	equal(stage.gui_get_focus_owner(), _button(stage, STEPS + " here"), "the keyboard stays")
	equal(_marks_settled(stage, from), [], "nothing settled")


## An answer that came to nothing: the core has taken the row away and asks the very
## same once more, with the same mark. It can be chosen again.
func test_a_row_that_comes_back_the_same_after_settling_can_be_chosen() -> void:
	var stage := await _listed()
	var row: Dictionary = _difference(stage, GROUP).duplicate(true)
	await _press(stage, GROUP + " here")
	await _press(stage, "settle")
	check(_row(stage, GROUP) == null, "settled")
	await _with(stage, row)
	check(_row(stage, GROUP) != null, "asked again")
	check(not _button(stage, GROUP + " here").disabled, "and can be chosen")
