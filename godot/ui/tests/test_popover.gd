extends TestCase
## The keyboard and the pop-ups: what an arrow or Tab does from the box, and who
## has the keyboard again when a pop-up has closed.


func _key(code: Key, shift := false) -> void:
	for pressed in [true, false]:
		var event := InputEventKey.new()
		event.keycode = code
		event.physical_keycode = code
		event.shift_pressed = shift
		event.pressed = pressed
		_stage.push_input(event, true)
	await _stage.frames(8)


func _owner() -> Control:
	return _stage.gui_get_focus_owner()


func _by_key(key: String) -> Control:
	for node: Control in _stage.shell.find_children("*", "Control", true, false):
		if str(node.get_meta("focus_key", "")) == key and node.is_visible_in_tree() and not node.is_queued_for_deletion():
			return node
	return null


func test_an_arrow_or_tab_from_the_box_goes_into_the_menu() -> void:
	var stage := await open()
	await stage.frames(5)
	for way: Array in [[KEY_DOWN, false, "first"], [KEY_TAB, false, "first"], [KEY_UP, false, "last"],
			[KEY_TAB, true, "last"]]:
		(_by_key("ride menu") as Button).pressed.emit()
		await stage.frames(8)
		var entries := stage.shell.popover.find_children("*", "Button", true, false).filter(
			func(one: Button) -> bool: return one.name != "Scrim" and not one.disabled)
		await _key(way[0], way[1])
		equal(_owner(), entries[0] if way[2] == "first" else entries[-1], "%s: the %s entry" % [way, way[2]])
		await _key(KEY_ESCAPE)


## Opens with `open_it`, closes with Escape, and says who has the keyboard.
func _there_and_back(opener: Control, what: String, how := KEY_ENTER) -> void:
	var key := str(opener.get_meta("focus_key", ""))
	opener.grab_focus()
	await _key(how)
	check(_stage.shell.popover != null, what + " opens")
	await _key(KEY_ESCAPE)
	check(_stage.shell.popover == null, what + " closes")
	equal(_owner(), _by_key(key), what + ": the keyboard is back")


func test_the_keyboard_goes_back_to_who_had_it() -> void:
	var stage := await open()
	await stage.frames(5)
	for ridden: bool in [true, false]:
		for card in stage.shell.screen.find_children("*", "BaseButton", true, false):
			var session := card as SessionCard
			if session and (session.card.get("ride") != null) == ridden:
				await _there_and_back(session, "a session %s" % ridden)
				break
	await _there_and_back(_by_key("ride menu"), "the ride menu")
	stage.shell.go("settings")
	await stage.frames(8)
	for button: Button in stage.shell.screen.find_children("*", "Button", true, false):
		if button.text.contains("speed"):
			await _there_and_back(button, "the gears")
			break
	stage.fixture._choose("free")
	stage.shell.go("start")
	await stage.frames(4)
	stage.fixture._choose_route("hairpins", "main")
	await stage.frames(20)
	for key: String in ["world", "route", "map"]:
		await _there_and_back(_by_key(key), "the %s" % key)
	# The page made anew while the pop-up is up: the same control by its key.
	(_by_key("world") as Button).grab_focus()
	await _key(KEY_ENTER)
	stage.shell.screen.queue_refresh()
	await stage.frames(8)
	await _key(KEY_ESCAPE)
	equal(_owner(), _by_key("world"), "found again by its key")


func test_one_pop_up_after_another_gives_it_back_at_the_end() -> void:
	var stage := await open()
	await stage.frames(5)
	var button := _by_key("ride menu") as Button
	button.grab_focus()
	await _key(KEY_ENTER)
	var first := UI.button("One", "")
	stage.shell.open_popover(Popover.new(first))
	await stage.frames(8)
	stage.shell.close_popover()
	stage.shell.open_popover(Popover.new(UI.button("Two", "")))
	await stage.frames(8)
	await _key(KEY_ESCAPE)
	equal(_owner(), _by_key("ride menu"), "who opened the first")
