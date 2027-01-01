extends TestCase
## What a try-out of the faults' interface half found, each cured.


func _popup() -> Stage:
	var stage := await open(Vector2i(1440, 900))
	stage.shell.go("calendar")
	await stage.frames(4)
	var cards := stage.shell.find_children("*", "BaseButton", true, false).filter(
		func(n: Node) -> bool: return n is SessionCard and (n as SessionCard).card.get("ride") != null)
	(cards[0] as SessionCard).pressed.emit()
	await stage.frames(6)
	return stage


## The open ride said otherwise, as the core does.
func _say(stage: Stage, changes: Dictionary) -> void:
	var review: Dictionary = stage.fixture._content.review.duplicate(true)
	review.open.merge(changes, true)
	stage.fixture.set_area("review", review)
	await stage.frames(5)


## The core's offers with the question of a ride that fulfilled no session and is
## nowhere else.
func _plain_ride(stage: Stage) -> void:
	var offers: Array = stage.fixture._content.review.open.offers.duplicate(true)
	for offer: Dictionary in offers:
		if offer.action == "delete":
			offer.confirm_text = "Delete \"Free ride\" for good?"
	await _say(stage, {"offers": offers})


func _in_popup(stage: Stage, name_of: String) -> Node:
	return stage.shell.popover.find_child(name_of, true, false)


func _menu_item(stage: Stage, action: String) -> Button:
	return _in_popup(stage, "RideMenu").find_child(action, true, false) as Button


## A double click on "Delete" in the ride's menu, on its word, is one answer to a
## question the rider has not read: "Delete" of the question comes up under the
## pointer.
func test_a_double_click_on_delete_deletes_unasked() -> void:
	var stage := await _popup()
	await _plain_ride(stage)
	(_in_popup(stage, "More") as Button).pressed.emit()
	await stage.frames(5)
	var word := _menu_item(stage, "delete").get_global_rect().position + Vector2(20, 16)
	stage.click(word)
	await stage.frames(5)
	stage.click(word)
	await stage.frames(5)
	equal(stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has("delete_ride")), [],
		"nothing deleted by two clicks on one spot")


## A ride whose file is missing: the core offers to make it, and the pop-up has
## only "Try again", which cannot work.
func test_the_popup_cannot_make_a_missing_file() -> void:
	var stage := await _popup()
	var offers: Array = stage.fixture._content.review.open.offers.duplicate(true)
	var make := {"action": "make_file", "label": "Make the FIT file", "command": {"make_fit_file": {"id": "r"}},
		"refused_text": null, "confirm_text": null, "about_text": null, "is_advised": false, "is_chosen": false}
	offers.append(make)
	await _say(stage, {"offers": offers, "local_row": {"service": "local", "name": "Local",
		"status": "trouble", "state_text": "No FIT file", "offer": make, "link_text": null, "link_url": null}})
	check(stage.find_text("Make the FIT file", stage.shell.popover) != null, "the file can be made here")


## "No figure differs" is the only answer to the press, and it waits behind the
## question about the calendar for as long as that is not answered.
func test_nothing_differs_is_hidden_behind_an_open_question() -> void:
	var stage := await open()
	var golden: Dictionary = JSON.parse_string(FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/states.json"))
	var sync: Dictionary = golden["sync, asked about the calendar"].state.sync.duplicate(true)
	stage.fixture.set_area("sync", sync)
	await stage.frames(5)
	stage.key(KEY_ESCAPE)
	stage.shell.go("rider")
	await stage.frames(5)
	var said := "No figure differs at intervals.icu."
	stage.fixture.set_area("notices", {"notices": [{"id": 9.0, "at_unix_ms": 0.0, "at_text": "now",
		"is_urgent": false, "text": said, "offers": []}], "counted": 1.0})
	await stage.frames(5)
	check(stage.texts().contains(said), "the answer is seen")


## By the keyboard, the question in the menu's place has the keyboard nowhere.
func test_the_delete_question_loses_the_keyboard() -> void:
	var stage := await _popup()
	(_in_popup(stage, "More") as Control).grab_focus()
	for key: Key in [KEY_ENTER, KEY_DOWN, KEY_ENTER]:
		stage.key(key)
		await stage.frames(5)
	var focus := stage.get_viewport().gui_get_focus_owner()
	equal(str(focus.name) if focus else "nothing", "No", "on Cancel")


## A name the core refuses (over 200 characters) is gone with the field.
func test_a_refused_name_is_lost() -> void:
	var stage := await _popup()
	(_in_popup(stage, "More") as Button).pressed.emit()
	await stage.frames(4)
	_menu_item(stage, "rename").pressed.emit()
	await stage.frames(4)
	var field := (_in_popup(stage, "Name") as TextField).edit
	field.text = "A name too long to be taken"
	stage.fixture.fail_with = "The name is too long: 200 characters at most."
	stage.key(KEY_ENTER)
	await stage.frames(6)
	check(field.is_visible_in_tree() and field.text == "A name too long to be taken",
		"what was typed is still there to be shortened")


## A long name in the watched folder's list is cut in the middle of a letter,
## and its tooltip is the file's name.
func test_a_found_route_s_long_name_ends_in_no_ellipsis() -> void:
	var stage := await open(Vector2i(1440, 900))
	stage.shell.go("start")
	await stage.frames(4)
	for node in stage.shell.find_children("*", "Button", true, false):
		if str(node.get_meta("focus_key", "")) == "route" and node.is_visible_in_tree():
			(node as Button).pressed.emit()
			break
	await stage.frames(8)
	var long := "A very long name of a route that goes on over every hill of the region and beyond it"
	stage.fixture.set_area("found_routes", {"folder_path": "/r", "problem_text": null, "waiting": 1,
		"waiting_text": "1 route in your folder", "there_already": [], "put_away": null,
		"arrived": [{"id": "a", "name": long, "file_name": "a.gpx", "length_text": "2.2 km",
			"ascent_text": "60 m", "offers": []}]})
	await stage.frames(5)
	var line := stage.shell.popover.find_child("Found", true, false) as FoundRoutes
	line.pressed.emit()
	await stage.frames(5)
	var list := line.find_child("FoundList", false, false) as HangList
	var title := stage.find_text(long, list.panel) as Label
	equal(title.text_overrun_behavior, TextServer.OVERRUN_TRIM_ELLIPSIS, "ends in an ellipsis")


## The field for the name is taller than the name: all below it jumps.
func test_renaming_moves_the_pop_up_s_content() -> void:
	var stage := await _popup()
	var facts := stage.find_text(str(stage.fixture._content.review.open.facts_text), stage.shell.popover)
	var before := facts.get_global_rect().position.y
	(_in_popup(stage, "More") as Button).pressed.emit()
	await stage.frames(4)
	_menu_item(stage, "rename").pressed.emit()
	await stage.frames(6)
	equal(facts.get_global_rect().position.y, before, "nothing under the name moved")


## Held and cured already: neither a held Enter nor a second one on the question
## deletes.
func test_keys_alone_do_not_delete_by_accident() -> void:
	var stage := await _popup()
	(_in_popup(stage, "More") as Control).grab_focus()
	for key: Key in [KEY_ENTER, KEY_DOWN, KEY_ENTER, KEY_ENTER]:
		stage.key(key)
		await stage.frames(4)
	for i in 5:
		stage.key(KEY_ENTER, false, true)
		await stage.frames(1)
	equal(stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has("delete_ride")), [],
		"nothing deleted")


## A long name beside "Unlink", "Ride it again", the menu and the cross.
func test_a_long_name_covers_none_of_the_head_s_buttons() -> void:
	for size: Vector2i in [Vector2i(1280, 720), Vector2i(1920, 1080)]:
		for theme: String in ["dark", "light"]:
			var stage := await open(size, "mockup", "ready", theme)
			stage.shell.go("calendar")
			await stage.frames(4)
			var cards := stage.shell.find_children("*", "BaseButton", true, false).filter(
				func(n: Node) -> bool: return n is SessionCard and (n as SessionCard).card.get("ride") != null)
			(cards[0] as SessionCard).pressed.emit()
			await stage.frames(6)
			var long := "Sweet spot three times ten minutes over the Koppenberg with a very long name, and more"
			await _say(stage, {"title": long, "unlink": {"label": "Unlink", "command": {}, "refused_text": null}})
			var head: Control = (_in_popup(stage, "Session") as Control).get_child(0)
			var parts: Array = head.find_children("*", "BaseButton", true, false).filter(
				func(b: Control) -> bool: return b.is_visible_in_tree())
			parts.append(stage.find_text(long, head))
			equal(parts.size(), 5, "unlink, again, menu, cross and name")
			var panel := stage.shell.popover.panel_rect()
			for i in parts.size():
				var one: Rect2 = (parts[i] as Control).get_global_rect()
				check(panel.encloses(one), "%s %s inside" % [size, one])
				for j in range(i + 1, parts.size()):
					check(not one.intersects((parts[j] as Control).get_global_rect()), "%s apart %d %d" % [size, i, j])


## A press as the computer marks the second of a double click.
func _second_click(stage: Stage, button: Control, second := true) -> void:
	var at := button.get_global_rect().get_center()
	for pressed in [true, false]:
		var event := InputEventMouseButton.new()
		event.button_index = MOUSE_BUTTON_LEFT
		event.position = at
		event.global_position = at
		event.pressed = pressed
		event.double_click = second and pressed
		stage.push_input(event, true)


func _deleting(stage: Stage) -> Array:
	return stage.fixture.sent.filter(func(c: Dictionary) -> bool:
		var said := str(c.keys()[0]) + str(c.values()[0])
		return said.contains("delete") or said.contains("remove") or said.contains("discard"))


## Wherever the answer stands, the second press of a double click is none.
func test_a_double_click_answers_no_question_about_a_workout() -> void:
	var stage := await open(Vector2i(1440, 900))
	var library: Dictionary = stage.fixture._data.open_plans.library.duplicate(true)
	for workout: Dictionary in library.workouts:
		workout.offers.append({"action": "delete", "label": "Delete", "command": {"remove_workout": {"id": workout.id}},
			"refused_text": null, "confirm_text": "Delete this workout?", "about_text": null,
			"is_advised": false, "is_chosen": false})
	stage.fixture.set_area("library", library)
	stage.shell.go("workouts")
	await stage.frames(6)
	(stage.shell.screen.find_child("More", true, false) as Button).pressed.emit()
	await stage.frames(5)
	var delete := stage.shell.popover.find_child("delete", true, false) as Button
	delete.pressed.emit()
	await stage.frames(5)
	var yes := stage.shell.popover.find_child("Yes", true, false) as Button
	var no := stage.shell.popover.find_child("No", true, false) as Button
	check(no.get_global_rect().position.x < yes.get_global_rect().position.x, "the safe answer first")
	check(no.has_focus(), "and under the keyboard")
	_second_click(stage, yes)
	await stage.frames(5)
	equal(_deleting(stage), [], "nothing deleted")
	# A press of its own is the answer.
	OS.delay_msec(SafeAnswers.RUN_MS)
	_second_click(stage, yes, false)
	await stage.frames(5)
	equal(_deleting(stage).size(), 1, "deleted")


func test_a_double_click_discards_no_ride() -> void:
	var stage := await open()
	stage.fixture.start_ride(false)
	stage.fixture.hold()
	await stage.frames(5)
	stage.key(KEY_SPACE)
	await stage.frames(3)
	stage.press("End ride")
	await stage.frames(3)
	var word := stage.find_text("Discard ride").get_global_rect().get_center()
	stage.fixture.sent.clear()
	stage.click(word)
	await stage.frames(3)
	var no := stage.find_text("Cancel") as Button
	check(no.has_focus(), "the safe answer has the keyboard")
	var yes: Button = null
	for button: Button in no.get_parent().get_children():
		if button != no:
			yes = button
	check(no.get_global_rect().position.x < yes.get_global_rect().position.x, "and stands first")
	_second_click(stage, yes)
	await stage.frames(3)
	equal(_deleting(stage), [], "nothing discarded")
	stage.key(KEY_ENTER)
	await stage.frames(3)
	equal(_deleting(stage), [], "Enter cancels")
	check(stage.find_text("Discard ride") != null, "back at the first question")


## A notice that was there before the core's question waits behind it.
func test_an_older_notice_waits_behind_the_core_s_question() -> void:
	var stage := await open()
	stage.fixture.set_area("notices", {"notices": [{"id": 3.0, "at_unix_ms": 0.0, "at_text": "now",
		"is_urgent": false, "text": "An older word.", "offers": []}], "counted": 1.0})
	var golden: Dictionary = JSON.parse_string(FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/states.json"))
	stage.fixture.set_area("sync", golden["sync, asked about the calendar"].state.sync.duplicate(true))
	await stage.frames(5)
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	check(not stage.texts().contains("An older word."), "behind the question")
