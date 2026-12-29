extends TestCase
## The keyboard's place through what the core answers, and Escape in a field.

const Summary := preload("res://ui/tests/test_summary.gd")


func _owner(stage: Stage) -> Control:
	return stage.shell.get_viewport().gui_get_focus_owner()


func _key_of(stage: Stage) -> String:
	var focus := _owner(stage)
	return "nowhere" if focus == null else str(focus.get_meta("focus_key", "no key"))


func _identity(control: Control) -> String:
	if control == null:
		return "nowhere"
	return "%s|%s|%s|%s" % [control.get_class(), control.get("text"), control.tooltip_text,
		control.get_meta("focus_key", "")]


func _focusable(under: Node) -> Array:
	return under.find_children("*", "Control", true, false).filter(func(node: Node) -> bool:
		var control := node as Control
		return control.focus_mode == Control.FOCUS_ALL and control.is_visible_in_tree() \
			and not control is ScrollContainer)


## Each control under `root` still has the keyboard after `rebuild`.
func _each_keeps_it(stage: Stage, root: Callable, rebuild: Callable, where: String) -> void:
	var count := _focusable(root.call()).size()
	check(count > 1, "%s has controls" % where)
	var lost := PackedStringArray()
	for i in count:
		var control: Control = _focusable(root.call())[i]
		control.grab_focus()
		var was := _identity(control)
		rebuild.call()
		await stage.frames(4)
		var now := _identity(_owner(stage))
		if now != was:
			lost.append("%s -> %s" % [was, now])
	equal(lost, PackedStringArray(), "%s keeps the keyboard's place" % where)


func _renew(stage: Stage, area: String) -> Callable:
	return func() -> void: stage.fixture.set_area(area, stage.fixture.object_of(area))


func _summary() -> Stage:
	var stage := await open()
	Summary.finish(stage)
	# The scripted core keeps what is said of the ride it has open.
	stage.fixture.set_area("review", {"open": stage.fixture.object_of("ride_review").ride})
	await stage.frames(10)
	return stage


func _past_ride() -> Stage:
	var stage := await open()
	stage.shell.screen.call("open_ride", Summary.RIDE)
	await stage.frames(10)
	return stage


func _enter_on(stage: Stage, key: String) -> void:
	var under: Node = stage.shell.popover if stage.shell.popover else stage.shell.screen
	for control: Control in _focusable(under):
		if str(control.get_meta("focus_key", "")) == key:
			control.grab_focus()
			var sent := stage.fixture.sent.size()
			stage.key(KEY_ENTER)
			await stage.frames(5)
			check(stage.fixture.sent.size() > sent, "Enter on %s sends" % key)
			check(not is_instance_valid(control) or not control.is_inside_tree(), "%s was made anew" % key)
			return
	check(false, "there is a control " + key)


func _rate_by_keyboard(stage: Stage, where: String) -> void:
	for key: String in ["feel Normal", "effort 7"]:
		await _enter_on(stage, key)
		equal(_key_of(stage), key, "%s: still on it" % where)
		check(_owner(stage) != null and _owner(stage).has_focus(true), "%s: and seen to be" % where)


func test_rating_in_the_pop_up_keeps_the_keyboard() -> void:
	await _rate_by_keyboard(await _past_ride(), "pop-up")


func test_rating_on_the_summary_keeps_the_keyboard() -> void:
	await _rate_by_keyboard(await _summary(), "summary")


func test_tab_goes_from_feel_to_effort_to_note_after_an_answer() -> void:
	# One stage at a time: opening one puts the one before away.
	for make: Callable in [_past_ride, _summary]:
		var stage: Stage = await make.call()
		await _enter_on(stage, "feel Normal")
		var order := PackedStringArray()
		for i in 20:
			stage.key(KEY_TAB)
			await stage.frames(1)
			order.append(_key_of(stage))
			if _key_of(stage) == "ride note":
				break
		var expected := PackedStringArray()
		var after_normal := false
		for offer: Dictionary in stage.fixture.object_of("review").open.feel_offers \
				if stage.shell.popover else stage.fixture.object_of("ride_review").ride.feel_offers:
			if after_normal:
				expected.append("feel " + str(offer.label))
			after_normal = after_normal or offer.label == "Normal"
		for i in 10:
			expected.append("effort %d" % (i + 1))
		expected.append("ride note")
		equal(order, expected, "feel, effort, note")


func test_every_control_of_a_rebuilt_page_keeps_the_keyboard() -> void:
	var stage := await _past_ride()
	await _each_keeps_it(stage, func() -> Node: return stage.shell.popover, _renew(stage, "review"), "the pop-up")
	stage = await _summary()
	await _each_keeps_it(stage, func() -> Node: return stage.shell.screen,
		_renew(stage, "ride_review"), "the summary")
	stage = await open()
	stage.shell.go("plans")
	await stage.frames(8)
	await _each_keeps_it(stage, func() -> Node: return stage.shell.screen, _renew(stage, "plan"), "the plans")
	stage.shell.go("plan", {"open": {"open_plan": {"id": stage.fixture.object_of("plan").plans[0].id}}})
	await stage.frames(8)
	await _each_keeps_it(stage, func() -> Node: return stage.shell.screen, _renew(stage, "open_plan"), "the plan")
	stage = await open()
	stage.shell.go("rider")
	await stage.frames(6)
	check(stage.press("FTP test"), "the way to the tests")
	await stage.frames(8)
	await _each_keeps_it(stage, func() -> Node: return stage.shell.screen,
		_renew(stage, "preparation"), "the tests")


## Closing what was opened from a page gives the keyboard back to its opener.
func test_a_closed_pop_up_gives_the_keyboard_back() -> void:
	var stage := await open()
	stage.shell.go("calendar")
	await stage.frames(4)
	var cards := _focusable(stage.shell.screen).filter(func(node: Node) -> bool: return node is SessionCard)
	check(cards.size() > 1, "there are cards")
	var tried := {}
	for i in cards.size():
		var card := _focusable(stage.shell.screen).filter(
			func(node: Node) -> bool: return node is SessionCard)[i] as SessionCard
		var kind := "past" if card.card.get("ride") else "planned"
		if tried.has(kind):
			continue
		card.grab_focus()
		var key := _key_of(stage)
		stage.key(KEY_ENTER)
		await stage.frames(6)
		if not stage.shell.popover:
			continue
		tried[kind] = true
		var close := stage.shell.popover.find_children("*", "Button", true, false).filter(
			func(node: Node) -> bool: return (node as Button).text == "×")
		(close[0] as Button).grab_focus()
		stage.key(KEY_ESCAPE)
		await stage.frames(5)
		equal(_key_of(stage), key, "back on the %s card" % kind)
	equal(tried.size(), 2, "both kinds of card")


func test_a_past_test_closed_gives_the_keyboard_back() -> void:
	var stage := await open()
	stage.shell.go("rider")
	await stage.frames(6)
	check(stage.press("FTP test"), "the way to the tests")
	await stage.frames(8)
	var link := stage.find_text("Open") as Button
	link.grab_focus()
	var key := _key_of(stage)
	stage.key(KEY_ENTER)
	await stage.frames(6)
	check(stage.shell.popover != null, "its ride")
	var inside := _focusable(stage.shell.popover)
	(inside[0] as Control).grab_focus()
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	equal(_key_of(stage), key, "back on the link")


func _notes_sent(stage: Stage) -> Array:
	return stage.fixture.sent.filter(func(command: Dictionary) -> bool:
		return command.has("annotate_ride") and command.annotate_ride.annotation.has("note")) \
		.map(func(command: Dictionary) -> String: return command.annotate_ride.annotation.note)


func _type_note(stage: Stage, under: Node) -> void:
	var note := under.find_child("Note", true, false) as TextField
	note.edit.grab_focus()
	note.edit.text = "Legs were heavy"
	stage.key(KEY_ESCAPE)
	await stage.frames(5)


## The first Escape leaves a note, which gives what was typed; the field
## keeps the keyboard's place.
func _left_the_field(stage: Stage, where: String) -> void:
	equal(_notes_sent(stage), ["Legs were heavy"], "%s: the note is given" % where)
	equal(_key_of(stage), "ride note", "%s: the place stays" % where)
	check(not (_owner(stage) as LineEdit).is_editing(), "%s: no longer typing" % where)
	stage.key(KEY_ENTER)
	await stage.frames(2)
	check((_owner(stage) as LineEdit).is_editing(), "%s: Enter types again" % where)
	(_owner(stage) as LineEdit).unedit()
	stage.key(KEY_TAB)
	await stage.frames(2)
	check(_owner(stage) != null and not _owner(stage) is LineEdit, "%s: Tab goes on" % where)


func test_escape_in_the_summary_s_note_leaves_the_field_then_the_page() -> void:
	var stage := await _summary()
	await _type_note(stage, stage.shell.screen)
	check(stage.shell.find_child("Summary", true, false) != null, "still on the page")
	await _left_the_field(stage, "summary")
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	check(stage.fixture.sent.any(func(command: Dictionary) -> bool: return command.has("leave_ride")),
		"the second Escape leaves")


func test_escape_in_the_pop_up_s_note_leaves_the_field_then_closes() -> void:
	var stage := await _past_ride()
	await _type_note(stage, stage.shell.popover)
	check(stage.shell.popover != null, "still open")
	await _left_the_field(stage, "pop-up")
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	check(stage.shell.popover == null, "the second Escape closes")


func test_escape_in_a_short_field_gives_up_what_was_typed() -> void:
	var stage := await open()
	stage.shell.go("rider")
	await stage.frames(6)
	var fields := stage.shell.screen.find_children("*", "LineEdit", true, false)
	var field := fields[0] as LineEdit
	field.grab_focus()
	var key := _key_of(stage)
	var before := stage.fixture.sent.size()
	field.text = "201"
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	equal(stage.shell.screen_name, "rider", "still on the page")
	equal(stage.fixture.sent.size(), before, "what was typed is not given")
	equal(_key_of(stage), key, "the place stays")
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	equal(stage.shell.screen_name, "rider", "the second Escape does not leave")


func test_the_race_page_its_riders_and_the_ride_menu_keep_it_too() -> void:
	close()
	var replay := ReplayCore.new("race")
	RaceStates.local_files(replay)
	_stage = Stage.new(Vector2i(1440, 900), "mockup", "ready", "dark", replay)
	add_child(_stage)
	var stage := _stage
	await stage.frames(3)
	stage.shell.go("start")
	await stage.frames(10)
	await _each_keeps_it(stage, func() -> Node: return stage.shell.screen,
		func() -> void: stage.shell.screen.queue_refresh(), "the race page")
	stage.shell.open_ride_menu(true)
	await stage.frames(8)
	await _each_keeps_it(stage, func() -> Node: return stage.shell.popover,
		func() -> void: stage.shell.popover.set_content(stage.shell.call("_ride_menu")), "the ride menu")
	stage.shell.close_popover()
	await stage.frames(4)
	stage.shell.screen.call("open_riders")
	await stage.frames(10)
	await _each_keeps_it(stage, func() -> Node: return stage.shell.popover,
		func() -> void: stage.shell.popover.find_children("*", "VBoxContainer", true, false) \
			.filter(func(node: Node) -> bool: return node.has_method("rebuild"))[0].rebuild(), "the riders")


## Content that no longer has what had the keyboard leaves it on the box.
func test_a_pop_up_keeps_the_keyboard_when_its_control_is_gone() -> void:
	var stage := await open()
	var button := UI.button("Here", "")
	button.set_meta("focus_key", "here")
	stage.shell.open_popover(Popover.new(button))
	await stage.frames(6)
	button.grab_focus()
	stage.shell.popover.set_content(UI.label("Gone"))
	await stage.frames(4)
	check(_owner(stage) != null and stage.shell.popover.is_ancestor_of(_owner(stage)), "still in the pop-up")


func test_another_screen_under_a_pop_up_is_not_given_its_opener_s_keyboard() -> void:
	var stage := await open()
	var menu_button := _focusable(stage.shell).filter(
		func(node: Node) -> bool: return str(node.get_meta("focus_key", "")) == "ride menu")[0] as Control
	menu_button.grab_focus()
	stage.key(KEY_ENTER)
	await stage.frames(6)
	check(stage.shell.popover != null, "the menu")
	stage.shell.go("rider")
	await stage.frames(8)
	check(_key_of(stage) != "ride menu", "not taken back to the menu's button")
