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


func test_an_answer_that_replaces_nothing_is_sent_as_offered_and_its_row_stays() -> void:
	var stage := await _differing()
	await _list(stage)
	var offered: Dictionary = _difference(stage, "figure:ftp_w").here.offer
	var from := stage.fixture.sent.size()
	await _press(stage, "differences figure:ftp_w here")
	equal(_sent(stage, from), [offered.command], "the offer's command")
	check(_difference(stage, "figure:ftp_w").is_empty(), "the core has it no more")
	var row := _row(stage, "figure:ftp_w")
	check(row != null and _says(row, "Left as it is."), "the row stays and says what was done")
	check(row != null and row.find_children("*", "Button", true, false).is_empty(), "without buttons")
	# Gone when the list is opened again.
	stage.shell.close_popover()
	await stage.frames(3)
	await _list(stage)
	check(_row(stage, "figure:ftp_w") == null, "gone on reopening")


func test_an_answer_that_deletes_asks_once_more_in_its_row() -> void:
	var stage := await _differing()
	await _list(stage)
	var offer: Dictionary = _difference(stage, "deleted_here").here.offer
	var from := stage.fixture.sent.size()
	await _press(stage, "differences deleted_here here")
	var row := _row(stage, "deleted_here")
	check(_says(row, str(offer.confirm_text)), "the core's question")
	check(_button(stage, "differences deleted_here there") == null, "the other side waits")
	equal(_sent(stage, from), [], "nothing sent yet")
	await _press(stage, "differences deleted_here no")
	check(not _says(_row(stage, "deleted_here"), str(offer.confirm_text)), "taken back")
	equal(_sent(stage, from), [], "nor then")
	await _press(stage, "differences deleted_here here")
	# Escape takes the question back, and the next closes the list.
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	check(stage.shell.popover != null, "the list stays")
	check(not _says(_row(stage, "deleted_here"), str(offer.confirm_text)), "Escape took it back")
	await _press(stage, "differences deleted_here here")
	await _press(stage, "differences deleted_here yes")
	equal(_sent(stage, from), [offer.command], "sent at the second press")
	check(_says(_row(stage, "deleted_here"), "To be deleted there."), "done")
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	check(stage.shell.popover == null, "closed")


func test_a_refusal_is_said_in_the_row_which_shows_how_it_is_now() -> void:
	var stage := await _differing()
	await _list(stage)
	stage.fixture.fail_with = "This changed meanwhile. Look again."
	await _press(stage, "differences figure:ftp_w there")
	var row := _row(stage, "figure:ftp_w")
	check(_says(row, "This changed meanwhile. Look again."), "the core's sentence")
	check(_button(stage, "differences figure:ftp_w there") != null, "still to be answered")
	var sync: Dictionary = stage.fixture.object_of("sync").duplicate(true)
	for one: Dictionary in sync.differences:
		if one.id == "figure:ftp_w":
			one.there.text = "230 W"
	stage.fixture.set_area("sync", sync)
	await stage.frames(5)
	row = _row(stage, "figure:ftp_w")
	check(_says(row, "230 W") and _says(row, "This changed meanwhile. Look again."), "as it is now")


func test_what_is_taken_over_is_applied_or_declined_in_the_row() -> void:
	var stage := await _differing(["figure"])
	await _list(stage)
	await _press(stage, "differences figure:ftp_w there")
	var proposal := str(_difference(stage, "figure:ftp_w").proposal)
	check(_says(_row(stage, "figure:ftp_w"), "Taken over. It changes here when you apply it."), "said")
	check(_button(stage, "differences figure:ftp_w there") == null, "nothing more to take over")
	var from := stage.fixture.sent.size()
	await _press(stage, "differences figure:ftp_w decline")
	equal(_sent(stage, from), [{"decline": {"id": proposal, "note": ""}}], "Decline")
	check(_button(stage, "differences figure:ftp_w there") != null, "it can be taken over again")
	await _press(stage, "differences figure:ftp_w there")
	proposal = str(_difference(stage, "figure:ftp_w").proposal)
	from = stage.fixture.sent.size()
	await _press(stage, "differences figure:ftp_w accept")
	equal(_sent(stage, from), [{"accept": {"id": proposal}}], "Apply")
	var row := _row(stage, "figure:ftp_w")
	check(row != null and row.find_children("*", "Button", true, false).is_empty(), "answered")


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
	check(_button(stage, "differences figure:ftp_w here") == null, "nothing is answered here")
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


func _enclose(stage: Stage, id: String, context: String) -> void:
	var button := _button(stage, "differences %s here" % id)
	stage.shell.popover._scroll.ensure_control_visible(button)
	await stage.frames(3)
	var on := button.get_global_rect()
	button.pressed.emit()
	await stage.frames(6)
	var no := _button(stage, "differences %s no" % id)
	check(no.get_global_rect().grow(0.5).encloses(on), "%s: %s does not cover %s" % [context, no.get_global_rect(), on])
	check(not _button(stage, "differences %s yes" % id).get_global_rect().intersects(on), context + ": the yes")


## Nothing slides under the pointer, also not when another question above is
## closed by the next one.
func test_cancel_covers_the_button_that_was_pressed() -> void:
	const MOVED := "session:01a29e96-9b40-7000-8000-00000000000b"
	const STEPS := "session:01a29e96-9b40-7000-8000-00000000000c"
	for window: Vector2i in [Vector2i(1280, 720), Vector2i(1920, 1080)]:
		for zoom: float in [1.0, 1.5, 2.0]:
			var stage := await open(window)
			stage.set_zoom(zoom)
			stage.fixture.differ()
			await stage.frames(4)
			stage.shell.open_differences()
			await stage.frames(6)
			var at := "%s at %s" % [window, zoom]
			await _enclose(stage, MOVED, at + ", first")
			await _enclose(stage, STEPS, at + ", with one open above")
			await _enclose(stage, "deleted_here", at + ", third")


## Where the three columns of a row, or of the heading, begin.
func _columns_of(row: Control) -> Array:
	return (row.find_child("Columns", true, false) as Control).get_children().map(
		func(cell: Control) -> float: return cell.global_position.x)


func _name_of(row: Control) -> Rect2:
	var named := (row.find_child("Columns", true, false) as Control).get_child(0).get_child(0) as Control
	return Rect2(named.global_position - row.global_position, named.size)


## A row that asks stands in the columns of every other: nothing moves sideways,
## and "Cancel" has the rectangle of the button that was pressed.
func test_a_question_moves_nothing_sideways() -> void:
	for window: Vector2i in [Vector2i(1280, 720), Vector2i(1920, 1080)]:
		for zoom: float in [1.0, 1.5, 2.0]:
			var stage := await open(window)
			stage.set_zoom(zoom)
			stage.fixture.differ()
			await stage.frames(4)
			stage.shell.open_differences()
			await stage.frames(8)
			var list: Control = (stage.shell.popover as DifferencesDialog)._list
			var grid := _columns_of(list.get_child(0))
			for id: String in ["session:01a29e96-9b40-7000-8000-00000000000b",
					"session:01a29e96-9b40-7000-8000-00000000000c",
					"session:01a29e96-9b40-7000-8000-00000000000d", "deleted_here"]:
				var at := "%s at %s, %s" % [window, zoom, id]
				equal(_columns_of(_row(stage, id)), grid, at + ": before")
				var named := _name_of(_row(stage, id))
				var button := _button(stage, "differences %s here" % id)
				var was := Rect2(button.global_position - _row(stage, id).global_position, button.size)
				button.pressed.emit()
				await stage.frames(8)
				equal(_columns_of(list.get_child(0)), grid, at + ": the heading")
				equal(_columns_of(_row(stage, id)), grid, at + ": asking")
				equal(_name_of(_row(stage, id)), named, at + ": the name")
				var no := _button(stage, "differences %s no" % id)
				equal(Rect2(no.global_position - _row(stage, id).global_position, no.size), was, at + ": Cancel")
				no.pressed.emit()
				await stage.frames(8)
				equal(_columns_of(_row(stage, id)), grid, at + ": after")


## The title and the cross are whole at every zoom, also with the list scrolled
## to its end.
func test_the_title_is_whole_at_every_zoom() -> void:
	for zoom: float in [1.0, 1.5, 2.0, 2.5, 3.0]:
		var stage := await open(Vector2i(1280, 720))
		stage.set_zoom(zoom)
		stage.fixture.differ([], true)
		await stage.frames(4)
		stage.shell.open_differences()
		await stage.frames(8)
		var dialog: Popover = stage.shell.popover
		dialog._scroll.scroll_vertical = 100000
		await stage.frames(4)
		var panel := (dialog.find_child("Panel", false, false) as Control).get_global_rect()
		var seen := Rect2(Vector2.ZERO, dialog.size)
		var title: Label = dialog.find_children("*", "Label", true, false).filter(
			func(label: Label) -> bool: return label.text == "Differences with intervals.icu")[0]
		for one: Control in [title, _button(stage, "differences close")]:
			check(panel.encloses(one.get_global_rect()) and seen.encloses(one.get_global_rect()),
				"at %s: %s in %s of %s" % [zoom, one.get_global_rect(), panel, seen])
