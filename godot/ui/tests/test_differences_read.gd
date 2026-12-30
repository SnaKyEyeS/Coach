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
## of it by now, and with these texts.
func _is_now(stage: Stage, id: String, mark: String, name_of: String, there: String, question := "") -> void:
	var sync: Dictionary = stage.fixture.object_of("sync").duplicate(true)
	for one: Dictionary in sync.differences:
		if str(one.id) != id:
			continue
		one.mark = mark
		one.name = name_of
		one.there.text = there
		for side: String in ["here", "there"]:
			if one[side].offer != null:
				one[side].offer.command.settle_difference.mark = mark
		if question:
			one.here.offer.confirm_text = question
	stage.fixture.set_area("sync", sync)
	await stage.frames(5)


func _without(stage: Stage, id: String) -> void:
	var rows: Array = stage.fixture.object_of("sync").differences.filter(
		func(one: Dictionary) -> bool: return str(one.id) != id)
	stage.fixture._set_differences(rows.duplicate(true))
	await stage.frames(5)


func _with(stage: Stage, row: Dictionary) -> void:
	var rows: Array = [row] + stage.fixture.object_of("sync").differences
	stage.fixture._set_differences(rows.duplicate(true))
	await stage.frames(5)


func _marks_sent(stage: Stage, from: int) -> Array:
	return stage.fixture.sent.slice(from).map(
		func(command: Dictionary) -> String: return str(command.settle_difference.mark))


func test_every_answer_of_every_row_is_the_offers_command_and_nothing_else() -> void:
	var stage := await _listed()
	var ids: Array = stage.fixture.object_of("sync").differences.map(
		func(one: Dictionary) -> String: return str(one.id))
	for id: String in ids:
		for side: String in ["here", "there"]:
			stage = await _listed()
			var offer: Dictionary = _difference(stage, id)[side].offer
			var from := stage.fixture.sent.size()
			await _press(stage, "%s %s" % [id, side])
			if offer.confirm_text != null:
				equal(stage.fixture.sent.slice(from), [], "%s %s: asked first" % [id, side])
				check(_words(_row(stage, id)).contains(str(offer.confirm_text)), "the core's question")
				await _press(stage, id + " yes")
			equal(stage.fixture.sent.slice(from), [offer.command], "%s %s" % [id, side])


## "Delete these 4 sessions?" is asked, and before he says yes a fifth joins them:
## an answer counts for what was asked, so the yes is to the four, or he is asked
## anew. It must not go out for the five.
func test_a_yes_does_not_count_for_a_group_that_grew_under_its_question() -> void:
	var stage := await _listed()
	var asked := str(_difference(stage, GROUP).mark)
	await _press(stage, GROUP + " here")
	await _is_now(stage, GROUP, "mark of five", "5 sessions", "Still there, some changed",
		"Delete these 5 sessions on intervals.icu?")
	var from := stage.fixture.sent.size()
	var yes := _button(stage, GROUP + " yes")
	if yes:
		yes.pressed.emit()
		await stage.frames(5)
	for mark: String in _marks_sent(stage, from):
		equal(mark, asked, "the mark that was asked about")


## The same of one session, where the question reads the same as before and what is
## there is not shown while it is asked: he cannot know that it is another by now.
func test_a_yes_does_not_count_for_what_changed_unseen_under_its_question() -> void:
	var stage := await _listed()
	var asked := str(_difference(stage, MOVED).mark)
	await _press(stage, MOVED + " here")
	var before := _words(_row(stage, MOVED))
	await _is_now(stage, MOVED, "mark of another", str(_difference(stage, MOVED).name), "Mon 28 Dec, My own ride")
	var yes := _button(stage, MOVED + " yes")
	if yes:
		equal(_words(_row(stage, MOVED)), before, "nothing in the row tells that it is another")
		var from := stage.fixture.sent.size()
		yes.pressed.emit()
		await stage.frames(5)
		for mark: String in _marks_sent(stage, from):
			equal(mark, asked, "the mark that was asked about")


## Two quick clicks at the same place: the second must not be the yes to a question
## that he has not had the time to read.
func test_a_double_click_does_not_answer_the_question_it_opens() -> void:
	# In the middle of the button and at its left, over its first word.
	for case: Array in [[GROUP, 0.5], [MOVED, 0.5], [STEPS, 0.5], [GROUP, 0.15], [MOVED, 0.15], [STEPS, 0.15]]:
		var id: String = case[0]
		var stage := await _listed()
		var button := _button(stage, id + " here")
		stage.shell.popover._scroll.ensure_control_visible(button)
		await stage.frames(3)
		var on := button.get_global_rect()
		var at := on.position + on.size * Vector2(float(case[1]), 0.5)
		var from := stage.fixture.sent.size()
		stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
		for click in 2:
			pointer(stage, at, true)
			await stage.frames(1)
			pointer(stage, at, false)
			# About a tenth of a second.
			await stage.frames(6)
			if click == 0:
				var yes := _button(stage, id + " yes")
				check(yes != null, id + ": the first click asks")
				check(yes == null or not yes.get_global_rect().has_point(at),
					"%s: the yes is not where the click was: %s at %s" % [id, yes.get_global_rect() if yes else null, at])
		equal(stage.fixture.sent.slice(from), [], "%s: nothing is sent by a double click" % id)


## Kept, and before it was sent it changed there once more: the core asks anew, and
## the bar counts it. The row is still "Kept yours. It is sent there.", with nothing
## to press, though it was not sent.
func test_a_row_that_is_asked_anew_after_its_answer_can_be_answered() -> void:
	var stage := await _listed()
	var row: Dictionary = _difference(stage, MOVED).duplicate(true)
	await _press(stage, MOVED + " here")
	await _press(stage, MOVED + " yes")
	check(_words(_row(stage, MOVED)).contains("Kept yours. It is sent there."), "answered")
	await _with(stage, row)
	await _is_now(stage, MOVED, "mark of another", str(row.name), "Mon 28 Dec")
	equal(stage.fixture.object_of("sync").state_text, "7 to settle", "the core counts it")
	var words := _words(_row(stage, MOVED))
	check(not words.contains("Kept yours. It is sent there."), "it was not sent: " + words)
	check(_button(stage, MOVED + " there") != null, "and it can be answered")


## A figure that was left and is another one there while the list is up.
func test_a_figure_left_does_not_say_so_of_the_next_value() -> void:
	var stage := await _listed()
	var row: Dictionary = _difference(stage, "figure:ftp_w").duplicate(true)
	await _press(stage, "figure:ftp_w here")
	await _with(stage, row)
	await _is_now(stage, "figure:ftp_w", "mark of 240", "FTP", "240 W")
	var words := _words(_row(stage, "figure:ftp_w"))
	check(not (words.contains("240 W") and words.contains("Left as it is.")),
		"240 W was never left: " + words)


## Settled elsewhere, or by itself, while its question is asked: Escape closes the
## list then, as there is no question to take back.
func test_escape_closes_the_list_when_the_question_is_gone() -> void:
	var stage := await _listed()
	await _press(stage, GROUP + " here")
	await _without(stage, GROUP)
	check(_button(stage, GROUP + " yes") == null, "no yes any more")
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	check(stage.shell.popover == null, "closed at once")


## And a row that is gone without an answer given here says something of it.
func test_a_row_that_is_gone_says_that_it_is() -> void:
	var stage := await _listed()
	var before := _words(_row(stage, GROUP))
	await _without(stage, GROUP)
	var row := _row(stage, GROUP)
	check(row != null, "it keeps its place")
	check(_words(row) != before, "but it reads as before, without its buttons: " + _words(row))


## One more joins while a question is asked: it comes last, and the yes is still for
## the row that asked.
func test_a_row_that_joins_does_not_take_the_yes_of_another() -> void:
	var stage := await _listed([GROUP, MOVED])
	var offer: Dictionary = _difference(stage, GROUP).here.offer
	await _press(stage, GROUP + " here")
	var at := _button(stage, GROUP + " yes").get_global_rect()
	var all: Array = stage.fixture._data.differences.rows
	for id: String in ["ride:i55", STEPS]:
		await _with(stage, all.filter(func(one: Dictionary) -> bool: return one.id == id)[0].duplicate(true))
	equal(_button(stage, GROUP + " yes").get_global_rect().position.x, at.position.x, "it stays where it was")
	var from := stage.fixture.sent.size()
	await _press(stage, GROUP + " yes")
	equal(stage.fixture.sent.slice(from), [offer.command], "sent for its own row")


## Closed by the cross or beside the list while a question is asked: nothing is sent,
## and the list opens without it.
func test_closing_while_a_question_is_asked_sends_nothing() -> void:
	for way: String in ["close", "beside"]:
		var stage := await _listed()
		await _press(stage, GROUP + " here")
		var from := stage.fixture.sent.size()
		if way == "close":
			await _press(stage, "close")
		else:
			(stage.shell.popover.find_child("Scrim", true, false) as Button).pressed.emit()
			await stage.frames(5)
		check(stage.shell.popover == null, way + ": closed")
		equal(stage.fixture.sent.slice(from), [], way + ": nothing sent")
		stage.shell.open_differences()
		await stage.frames(5)
		check(_button(stage, GROUP + " yes") == null, way + ": and not asked any more")


## By the keyboard: Enter on the answer asks, with the keyboard on "Cancel"; Enter
## again takes it back. Tab goes to the yes, which keeps the keyboard when the core
## tells something in between.
func test_the_keyboard_asks_and_cancels_and_deletes() -> void:
	var stage := await _listed()
	_button(stage, GROUP + " here").grab_focus()
	var from := stage.fixture.sent.size()
	stage.key(KEY_ENTER)
	await stage.frames(5)
	equal(stage.gui_get_focus_owner(), _button(stage, GROUP + " no"), "on Cancel")
	stage.key(KEY_ENTER)
	await stage.frames(5)
	check(_button(stage, GROUP + " yes") == null, "taken back")
	equal(stage.fixture.sent.slice(from), [], "nothing sent")
	await _press(stage, GROUP + " here")
	_button(stage, GROUP + " yes").grab_focus()
	await _without(stage, "ride:i55")
	equal(stage.gui_get_focus_owner(), _button(stage, GROUP + " yes"), "it stays where he put it")


## Each marked card opens the list at its own row.
func test_each_mark_opens_its_own_row() -> void:
	for at in 2:
		var stage := await open(Vector2i(1280, 900))
		stage.shell.go("calendar")
		await stage.frames(6)
		stage.fixture.differ()
		await stage.frames(5)
		var marked: Array = stage.shell.screen.find_children("*", "BaseButton", true, false).filter(
			func(node: Node) -> bool: 
				return node is SessionCard and (node as SessionCard).differs and not node.is_queued_for_deletion())
		var card: SessionCard = marked[at]
		stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
		var point := card.get_global_rect().position + card.mark_rect().get_center()
		pointer(stage, point, true)
		await stage.frames(1)
		pointer(stage, point, false)
		await stage.frames(8)
		check(stage.shell.popover is DifferencesDialog, "the list")
		var id := "session:" + str(card.card.session)
		for row: Control in stage.shell.popover.find_children("Row *", "PanelContainer", true, false):
			equal(row.get_theme_stylebox("panel") is StyleBoxFlat, row.name == StringName("Row " + id.validate_node_name()),
				"outlined: " + row.name)
		check(stage.shell.popover._scroll.get_global_rect().encloses(_row(stage, id).get_global_rect()), "and in view")


# ---- Second read, of the cures ----

## The same double click in a smaller window, at the zooms the app offers, and of a
## session with a long name: wherever the button was pressed, the yes is not there.
func test_the_yes_is_not_under_the_pressed_button_at_any_zoom_or_name() -> void:
	for window: Vector2i in [Vector2i(960, 600), Vector2i(1280, 720), Vector2i(1920, 1080)]:
		for zoom: float in [0.8, 1.0, 1.25, 1.5, 1.75]:
			for long: bool in [false, true]:
				var stage := await open(window)
				stage.set_zoom(zoom)
				stage.fixture.differ()
				if long:
					var sync: Dictionary = stage.fixture.object_of("sync").duplicate(true)
					for one: Dictionary in sync.differences:
						if str(one.id) in [MOVED, STEPS]:
							one.here.text = "Fri 25 Dec, Sweet spot with long recoveries, then an easy ride home along the river and a few sprints"
					stage.fixture.set_area("sync", sync)
				stage.shell.open_differences()
				await stage.frames(5)
				for id: String in [GROUP, MOVED, STEPS]:
					var button := _button(stage, id + " here")
					stage.shell.popover._scroll.ensure_control_visible(button)
					await stage.frames(3)
					var was := button.get_global_rect()
					await _press(stage, id + " here")
					var yes := _button(stage, id + " yes").get_global_rect()
					check(not yes.intersects(was), "%s at %s, zoom %s%s: the yes %s over the pressed %s" % [
						id, window, zoom, ", a long name" if long else "", yes, was])
					await _press(stage, id + " no")


## And with real clicks: at the usual size and zoom, low on the left of "Keep mine and
## replace the steps there", where "Cancel" fills the line and the yes goes under it.
func test_a_double_click_low_on_the_button_answers_nothing() -> void:
	var stage := await _listed()
	var button := _button(stage, STEPS + " here")
	stage.shell.popover._scroll.ensure_control_visible(button)
	await stage.frames(3)
	var on := button.get_global_rect()
	var at := on.position + on.size * Vector2(0.15, 0.8)
	var from := stage.fixture.sent.size()
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	for click in 2:
		pointer(stage, at, true)
		await stage.frames(1)
		pointer(stage, at, false)
		await stage.frames(6)
	equal(stage.fixture.sent.slice(from), [], "nothing is sent by a double click")


## An answer that came to nothing (the service refuses to delete it, again): the core has
## taken the row away and asks the very same once more, with the same mark. The row is
## not to go on saying that it is to be deleted.
func test_a_row_that_comes_back_the_same_after_its_answer_can_be_answered() -> void:
	var stage := await _listed()
	var row: Dictionary = _difference(stage, GROUP).duplicate(true)
	await _press(stage, GROUP + " here")
	await _press(stage, GROUP + " yes")
	check(_words(_row(stage, GROUP)).contains("To be deleted there."), "answered")
	check(_difference(stage, GROUP).is_empty(), "and the core has it no more")
	await _with(stage, row)
	var words := _words(_row(stage, GROUP))
	check(not words.contains("To be deleted there."), "it is asked again: " + words)
	check(_button(stage, GROUP + " here") != null, "and it can be answered")


## Of four that were deleted here one is settled elsewhere: the core tells the other three
## one by one, and the row of the four goes. They still differ.
func test_a_group_that_is_told_one_by_one_is_not_said_to_differ_no_longer() -> void:
	var stage := await _listed()
	var group: Dictionary = _difference(stage, GROUP).duplicate(true)
	var rows: Array = stage.fixture.object_of("sync").differences.filter(
		func(one: Dictionary) -> bool: return str(one.id) != GROUP).duplicate(true)
	for at in 3:
		var one: Dictionary = group.duplicate(true)
		one.id = "session:of the group %d" % at
		one.name = "Endurance %d" % at
		rows.append(one)
	stage.fixture._set_differences(rows)
	await stage.frames(5)
	var words := _words(_row(stage, GROUP))
	check(not words.contains("No longer differs."), "three of them still do: " + words)


## Every kind of question, on every row that asks one: told otherwise by its mark alone,
## it is taken back, and the next yes gives back the new mark only after it was asked anew.
## By the pointer or the keyboard, and in a list that was opened again.
func test_no_question_outlives_its_mark_in_any_row() -> void:
	for id: String in [GROUP, MOVED, STEPS, "session:01a29e96-9b40-7000-8000-00000000000d"]:
		var stage := await _listed()
		await _press(stage, id + " here")
		_button(stage, id + " yes").grab_focus()
		var row := _difference(stage, id)
		await _is_now(stage, id, "second", str(row.name), str(row.there.text))
		var from := stage.fixture.sent.size()
		check(_button(stage, id + " yes") == null, id + ": taken back")
		check(_words(_row(stage, id)).contains("This changed meanwhile. Look again."), id + ": and says so")
		stage.key(KEY_ENTER)
		await stage.frames(5)
		equal(stage.fixture.sent.slice(from), [], id + ": Enter answers nothing")
		await _press(stage, id + " here")
		# Settings or the Calendar's mark: another list in place of this one.
		stage.shell.open_differences(id)
		await stage.frames(5)
		check(_button(stage, id + " yes") == null, id + ": not asked in the new list")
		await _is_now(stage, id, "third", str(row.name), str(row.there.text))
		await _press(stage, id + " here")
		await _press(stage, id + " yes")
		equal(_marks_sent(stage, from), ["third"], id + ": the mark that was asked about")
