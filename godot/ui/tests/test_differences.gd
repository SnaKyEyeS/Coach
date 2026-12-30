extends TestCase
## The differences with intervals.icu: the bar's words, their list and its rows,
## and the marks of the calendar. The words and the commands are the core's; the
## fixtures hold one difference of each kind (`fixture_core.differ`).


func _differing(only: Array = [], held_back := false) -> Stage:
	var stage := await open(Vector2i(1280, 720))
	stage.fixture.differ(only, held_back)
	await stage.frames(4)
	return stage


func _bar(stage: Stage) -> Button:
	for button: Button in stage.shell.status.find_children("*", "Button", true, false):
		if button.text.begins_with("intervals.icu") and not button.is_queued_for_deletion():
			return button
	return null


func _list(stage: Stage) -> Stage:
	_bar(stage).pressed.emit()
	await stage.frames(5)
	return stage


func _button(stage: Stage, key: String) -> Button:
	for button: Button in stage.shell.find_children("*", "Button", true, false):
		if str(button.get_meta("focus_key", "")) == key and not button.is_queued_for_deletion():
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


func _difference(stage: Stage, id: String) -> Dictionary:
	for one: Dictionary in stage.fixture.object_of("sync").differences:
		if str(one.id) == id:
			return one
	return {}


func _says(under: Node, words: String) -> bool:
	for label: Label in under.find_children("*", "Label", true, false):
		if label.text == words and not label.is_queued_for_deletion():
			return true
	return false


func _sent(stage: Stage, from: int) -> Array:
	return stage.fixture.sent.slice(from)


func test_the_bar_says_how_many_wait_and_opens_the_list() -> void:
	var stage := await open(Vector2i(1280, 720))
	check(_bar(stage) == null, "nothing to press while nothing waits")
	var height: float = stage.shell.status.size.y
	stage.fixture.differ()
	await stage.frames(4)
	var bar := _bar(stage)
	equal(bar.text, "intervals.icu · 7 to settle", "the bar")
	equal(stage.shell.status.size.y, height, "and it is as tall as it was")
	check(not stage.texts().contains("in sync"), "in sync is not said: " + stage.texts())
	await _list(stage)
	check(stage.shell.popover is DifferencesDialog, "the list")
	check(_says(stage.shell.popover, "Differences with intervals.icu"), "its title")
	for row: Dictionary in stage.fixture.object_of("sync").differences:
		check(_row(stage, str(row.id)) != null, "a row of %s" % row.id)
	check(not stage.shell.popover.find_children("Row *", "PanelContainer", true, false).is_empty(),
		"rows")


func _line(stage: Stage) -> String:
	return (stage.shell.popover.find_child("Line", true, false) as Label).text


func _settle_button(stage: Stage) -> Button:
	return _button(stage, "differences settle")


## Whether the value of a side is shown as chosen: its tick.
func _is_ticked(stage: Stage, key: String) -> bool:
	var cell: Control = _button(stage, key).get_parent()
	return (cell.find_child("Tick", true, false) as Control).modulate.a > 0.5


func test_a_value_is_chosen_by_pressing_it_and_taken_back_by_pressing_it_again() -> void:
	var stage := await _differing()
	await _list(stage)
	equal(_line(stage), "Nothing is written until you press Settle.", "said before anything")
	check(_settle_button(stage).disabled, "nothing to settle yet")
	var offered: Dictionary = _difference(stage, "figure:ftp_w").there.offer
	var from := stage.fixture.sent.size()
	await _press(stage, "differences figure:ftp_w there")
	equal(_sent(stage, from), [offered.command], "the offer's command")
	check(_is_ticked(stage, "differences figure:ftp_w there"), "ticked")
	equal(_button(stage, "differences figure:ftp_w there").theme_type_variation, &"ChoiceChosen", "outlined")
	equal(_line(stage), "Takes 1 over here.", "what it will do")
	equal(_settle_button(stage).text, "Settle 1", "and how many")
	# The other value takes its place.
	await _press(stage, "differences figure:ftp_w here")
	check(not _is_ticked(stage, "differences figure:ftp_w there"), "the other is not")
	check(_is_ticked(stage, "differences figure:ftp_w here"), "this one is")
	from = stage.fixture.sent.size()
	var take_back: Dictionary = _difference(stage, "figure:ftp_w").here.offer
	await _press(stage, "differences figure:ftp_w here")
	equal(_sent(stage, from), [take_back.command], "taken back by the core's command")
	check(not _is_ticked(stage, "differences figure:ftp_w here"), "no tick")
	check(_settle_button(stage).disabled, "nothing to settle")


func test_each_value_says_what_it_does_where_the_two_will_not_be_the_same() -> void:
	var stage := await _differing()
	await _list(stage)
	for row: Dictionary in stage.fixture.object_of("sync").differences:
		for side: String in ["here", "there"]:
			var cell: Control = _button(stage, "differences %s %s" % [row.id, side]).get_parent()
			var caption := cell.find_child("Caption", true, false) as Label
			equal("" if caption == null else caption.text, str(row[side].caption), "%s %s" % [row.id, side])


func test_settle_sends_what_is_chosen_at_once_and_its_rows_leave() -> void:
	var stage := await _differing()
	await _list(stage)
	for key: String in ["deleted_here here", "figure:ftp_w there", "ride:i55 there"]:
		await _press(stage, "differences " + key)
	equal(_line(stage), "Deletes 4 on intervals.icu. Takes 2 over here.", "all of it")
	equal(_settle_button(stage).text, "Settle 3", "three")
	var offer: Dictionary = stage.fixture.object_of("sync").foot.settle
	var was := _settle_button(stage).get_global_rect()
	var from := stage.fixture.sent.size()
	await _press(stage, "differences settle")
	equal(_sent(stage, from), [offer.command], "one command, as offered")
	for id: String in ["deleted_here", "figure:ftp_w", "ride:i55"]:
		check(_row(stage, id) == null, id + " has left")
	check(_row(stage, "figure:weight_kg") != null, "the rest stays")
	equal(_line(stage), "3 settled. The rest waits for later.", "said quietly")
	check(_settle_button(stage).disabled, "nothing chosen")
	equal(_settle_button(stage).get_global_rect().position, was.position, "the button stays put")
	check(stage.shell.popover.find_children("Failure", "Label", true, false).is_empty(), "no failure")


func test_once_all_is_settled_it_says_that_nothing_is_left() -> void:
	var stage := await _differing(["figure"])
	await _list(stage)
	await _press(stage, "differences figure:ftp_w there")
	await _press(stage, "differences figure:weight_kg here")
	await _press(stage, "differences settle")
	check(_says(stage.shell.popover, "Nothing left to settle."), stage.texts())
	check(_settle_button(stage) == null, "no button")


func test_a_row_that_is_refused_stays_with_why_and_is_not_chosen() -> void:
	var stage := await _differing(["figure"])
	await _list(stage)
	await _press(stage, "differences figure:ftp_w there")
	await _press(stage, "differences figure:weight_kg there")
	stage.fixture.refused_answers = {"figure:ftp_w": "Finish or discard the current ride first."}
	await _press(stage, "differences settle")
	var row := _row(stage, "figure:ftp_w")
	check(row != null and _says(row, "Finish or discard the current ride first."), "the core's sentence")
	check(not _is_ticked(stage, "differences figure:ftp_w there"), "not chosen any more")
	check(_row(stage, "figure:weight_kg") == null, "the other is done")


func test_a_row_that_is_asked_no_more_keeps_its_place_and_says_so() -> void:
	var stage := await _differing()
	await _list(stage)
	var rows: Array = stage.fixture.object_of("sync").differences.filter(
		func(one: Dictionary) -> bool: return str(one.id) != "figure:ftp_w")
	var at := _row(stage, "figure:weight_kg").position.y
	stage.fixture._set_differences(rows.duplicate(true))
	await stage.frames(5)
	check(_says(_row(stage, "figure:ftp_w"), "Not asked any more."), "said in it")
	check(_button(stage, "differences figure:ftp_w there").disabled, "nothing to choose")
	equal(_row(stage, "figure:weight_kg").position.y, at, "nothing below moved")


func test_closing_forgets_what_was_chosen() -> void:
	var stage := await _differing()
	await _list(stage)
	await _press(stage, "differences figure:ftp_w there")
	var from := stage.fixture.sent.size()
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	check(stage.shell.popover == null, "Escape closes")
	equal(_sent(stage, from), [{"forget_difference_choices": null}], "and only forgets")
	await _list(stage)
	check(not _is_ticked(stage, "differences figure:ftp_w there"), "nothing chosen")


func test_rides_held_back_are_told_and_not_counted() -> void:
	var stage := await _differing(["ride"], true)
	equal(_bar(stage).text, "intervals.icu · 1 to settle", "one")
	await _list(stage)
	check(_says(stage.shell.popover,
		"1 recent ride cannot be read from there (e.g. from Strava). Import its file."), "told")


func test_the_settings_open_the_same_list() -> void:
	var stage := await _differing()
	stage.shell.go("settings")
	await stage.frames(6)
	check(not stage.texts().contains("in sync"), "in sync is not said: " + stage.texts())
	await _press(stage, "settings differences")
	check(stage.shell.popover is DifferencesDialog, "the list")


func _cards(stage: Stage) -> Array:
	return stage.shell.screen.find_children("*", "BaseButton", true, false).filter(
		func(node: Node) -> bool: return node is SessionCard and not node.is_queued_for_deletion())


func _marked(stage: Stage) -> Array:
	return _cards(stage).filter(func(card: SessionCard) -> bool: return card.differs)


func _calendar() -> Stage:
	var stage := await open(Vector2i(1280, 900))
	stage.shell.go("calendar")
	await stage.frames(6)
	stage.fixture.differ(["session_changed"])
	await stage.frames(5)
	return stage


func _click(stage: Stage, at: Vector2) -> void:
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	pointer(stage, at, true)
	await stage.frames(1)
	pointer(stage, at, false)
	await stage.frames(6)


func test_the_mark_of_a_card_opens_the_list_at_its_row() -> void:
	var stage := await _calendar()
	var marked := _marked(stage)
	equal(marked.size(), 2, "the cards that differ")
	var card: SessionCard = marked[0]
	await _click(stage, card.get_global_rect().position + card.mark_rect().get_center())
	check(stage.shell.popover is DifferencesDialog, "the list")
	if stage.shell.popover is DifferencesDialog:
		var id := str(stage.shell.difference_of(str(card.card.session)).id)
		var style := _row(stage, id).get_theme_stylebox("panel")
		check(style is StyleBoxFlat, "its row is outlined")


func test_the_rest_of_a_card_opens_what_it_did_which_says_that_it_differs() -> void:
	var stage := await _calendar()
	var card: SessionCard = _marked(stage)[0]
	await _click(stage, middle_of(card))
	check(not stage.shell.popover is DifferencesDialog and stage.shell.popover != null, "the pop-up")
	check(_says(stage.shell.popover, "Differs from intervals.icu: moved there."), "one line")
	check(_button(stage, "differences figure:ftp_w here") == null, "nothing is chosen here")
	await _press(stage, "differs " + str(card.card.session))
	check(stage.shell.popover is DifferencesDialog, "the way into the list")


func test_a_card_is_dragged_by_its_mark_as_by_the_rest() -> void:
	var stage := await _calendar()
	var card: SessionCard = _marked(stage)[0]
	var at := card.get_global_rect().position + card.mark_rect().get_center()
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	pointer(stage, at, true)
	pointer(stage, at + Vector2(-20, 4))
	await stage.frames(2)
	check(stage.gui_is_dragging(), "it is carried")
	pointer(stage, at + Vector2(-20, 4), false)
	await stage.frames(5)
	check(not stage.shell.popover is DifferencesDialog, "and the list did not open")


func _heights(stage: Stage) -> Array:
	return stage.shell.popover.find_children("Row *", "PanelContainer", true, false).filter(
		func(row: Node) -> bool: return not row.is_queued_for_deletion()).map(
		func(row: Control) -> float: return row.size.y)


## Every text of every value is inside its button.
func _nothing_is_cut(stage: Stage, context: String) -> void:
	for row: Control in stage.shell.popover.find_children("Row *", "PanelContainer", true, false):
		for button: Button in row.find_children("Value", "Button", true, false):
			var cell: Control = button.get_parent()
			for label: Label in cell.find_children("*", "Label", true, false):
				check(cell.get_global_rect().grow(0.5).encloses(label.get_global_rect()),
					"%s: %s is cut" % [context, label.text])


func test_no_row_changes_its_height() -> void:
	for window: Vector2i in [Vector2i(1280, 720), Vector2i(1920, 1080)]:
		for zoom: float in [1.0, 1.5, 2.0]:
			var stage := await open(window)
			stage.set_zoom(zoom)
			stage.fixture.differ()
			await stage.frames(4)
			stage.shell.open_differences()
			await stage.frames(8)
			var context := "%s at %s" % [window, zoom]
			var was := _heights(stage)
			_nothing_is_cut(stage, context)
			for row: Dictionary in stage.fixture.object_of("sync").differences:
				for side: String in ["here", "there"]:
					await _press(stage, "differences %s %s" % [row.id, side])
					equal(_heights(stage), was, "%s: %s %s chosen" % [context, row.id, side])
			_nothing_is_cut(stage, context + ", chosen")
			var rows: Array = stage.fixture.object_of("sync").differences.duplicate(true)
			rows[1].note_text = "This changed meanwhile. Look again."
			rows[2].note_text = "Finish or discard the current ride first."
			stage.fixture._set_differences(rows)
			await stage.frames(5)
			equal(_heights(stage), was, context + ": with what is said of rows")


## The title, the cross and "Settle" are whole at every zoom, also with the list
## scrolled to its end.
func test_the_title_and_the_button_are_whole_at_every_zoom() -> void:
	for zoom: float in [1.0, 1.5, 2.0, 2.5, 3.0]:
		var stage := await open(Vector2i(1280, 720))
		stage.set_zoom(zoom)
		stage.fixture.differ([], true)
		await stage.frames(4)
		stage.shell.open_differences()
		await stage.frames(8)
		await _press(stage, "differences deleted_here here")
		await _press(stage, "differences figure:ftp_w there")
		var dialog: Popover = stage.shell.popover
		dialog._scroll.scroll_vertical = 100000
		await stage.frames(4)
		var panel := (dialog.find_child("Panel", false, false) as Control).get_global_rect()
		var seen := Rect2(Vector2.ZERO, dialog.size)
		var title: Label = dialog.find_children("*", "Label", true, false).filter(
			func(label: Label) -> bool: return label.text == "Differences with intervals.icu")[0]
		for one: Control in [title, _button(stage, "differences close"), _settle_button(stage),
				dialog.find_child("Line", true, false)]:
			check(panel.grow(0.5).encloses(one.get_global_rect()) and seen.encloses(one.get_global_rect()),
				"at %s: %s in %s of %s" % [zoom, one.get_global_rect(), panel, seen])
