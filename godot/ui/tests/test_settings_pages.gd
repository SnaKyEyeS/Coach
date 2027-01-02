extends TestCase
## The top bar's "Settings" and the pages under it, which switch by their title.

const NAMES := ["General", "Rider", "Devices", "Coach"]
const IDS := ["settings", "rider", "devices", "coach_settings"]


func _bar(stage: Stage) -> Array:
	return stage.shell.find_children("*", "Button", true, false).filter(
		func(node: Node) -> bool: return node.has_meta("page"))


## The bar's entry that is marked, by its words.
func _marked(stage: Stage) -> Array:
	return _bar(stage).filter(func(b: Button) -> bool: return b.theme_type_variation == "NavCurrent") \
		.map(func(b: Button) -> String: return b.text)


func _titles(stage: Stage) -> Array:
	return stage.shell.screen.find_children("*", "TitleSwitch", true, false)[0].get_children()


func _title(stage: Stage, id: String) -> Button:
	return _titles(stage)[IDS.find(id)]


func _go(stage: Stage, to: String) -> void:
	stage.shell.go(to)
	await stage.frames(6)


## On the page `id`, its title the current one, "Settings" marked in the bar.
func _is_on(stage: Stage, id: String, way: String) -> void:
	equal(stage.shell.screen_name, id, way + ": the page")
	equal(_marked(stage), ["Settings"], way + ": the bar")
	var current := _titles(stage).filter(
		func(b: Button) -> bool: return b.theme_type_variation == "PageTitleCurrent") \
		.map(func(b: Button) -> String: return b.text)
	equal(current, [NAMES[IDS.find(id)]], way + ": the title")


func test_the_top_bar_has_four_entries() -> void:
	var stage := await open()
	equal(_bar(stage).map(func(b: Button) -> String: return b.text),
		["Calendar", "Plans", "Workouts", "Settings"], "the entries")
	equal(_marked(stage), [], "at the start: the home page, whose way is the mark")
	await _go(stage, "calendar")
	equal(_marked(stage), ["Calendar"], "the calendar")


func test_each_title_is_clicked_to_its_page() -> void:
	var stage := await open()
	stage.click(_bar(stage)[3].get_global_rect().get_center())
	await stage.frames(6)
	_is_on(stage, "settings", "the bar's entry")
	equal(_titles(stage).map(func(b: Button) -> String: return b.text), NAMES, "the names, in order")
	for id: String in ["rider", "devices", "settings", "devices", "rider"]:
		stage.click(_title(stage, id).get_global_rect().get_center())
		await stage.frames(6)
		_is_on(stage, id, "a click on " + id)
	var before := stage.shell.screen
	stage.click(_title(stage, "rider").get_global_rect().get_center())
	await stage.frames(6)
	equal(stage.shell.screen, before, "the current one does nothing")


func test_the_bar_s_entry_opens_settings_itself() -> void:
	var stage := await open()
	for from: String in ["rider", "devices", "home", "workouts"]:
		await _go(stage, from)
		check(stage.press("Settings"), "the entry")
		await stage.frames(6)
		_is_on(stage, "settings", "the entry from " + from)


func test_the_titles_are_reached_and_pressed_by_the_keyboard() -> void:
	var stage := await open()
	await _go(stage, "settings")
	var order: Array = []
	for i in 11:
		stage.key(KEY_TAB)
		await stage.frames(1)
		var focus := stage.gui_get_focus_owner()
		order.append(str(focus.get_meta("focus_key", "")))
	equal(order, ["home", "Calendar", "Plans", "Workouts", "Settings", "coach", "ride menu",
		"title settings", "title rider", "title devices", "title coach_settings"], "the bar, then the names")
	for id: String in ["devices", "rider", "settings"]:
		_title(stage, id).grab_focus()
		stage.key(KEY_ENTER)
		await stage.frames(6)
		_is_on(stage, id, "Enter on " + id)
		var focus := stage.gui_get_focus_owner()
		equal(focus, _title(stage, id), "the keyboard is on the name of " + id)
		check(focus != null and focus.has_focus(true), "and seen to be")
	# And from there on, to the next name.
	stage.key(KEY_TAB)
	await stage.frames(2)
	equal(stage.gui_get_focus_owner(), _title(stage, "rider"), "Tab goes on")


func test_every_way_to_the_rider_and_the_devices() -> void:
	var stage := await open()
	stage.fixture.show_home("first")
	for way: Array in [["Devices", "devices"], ["Rider", "rider"]]:
		await _go(stage, "home")
		check(stage.press(way[0]), way[0])
		await stage.frames(6)
		_is_on(stage, way[1], way[0])
	await _go(stage, "start")
	check(stage.press("Change"), "before a ride")
	await stage.frames(6)
	_is_on(stage, "devices", "Change, before a ride")
	for id: String in IDS:
		await _go(stage, id)
		_is_on(stage, id, "go")
		stage.key(KEY_ESCAPE)
		await stage.frames(5)
		equal(stage.shell.screen_name, id, "Escape stays on " + id)


func test_the_names_and_the_column_stay_in_place() -> void:
	for window: Vector2i in [Vector2i(1280, 720), Vector2i(1920, 1080), Vector2i(1000, 700)]:
		var stage := await open(window)
		var names: Array = []
		var columns: Array = []
		for id: String in IDS:
			await _go(stage, id)
			names.append(_titles(stage).map(func(b: Button) -> Rect2: return b.get_global_rect()))
			var switch_line := _titles(stage)[0].get_parent().get_parent() as Control
			var column := switch_line.get_parent().get_child(1) as Control
			columns.append([column.global_position, column.size.x])
		for i in [1, 2, 3]:
			equal(names[i], names[0], "%s: the names on %s" % [window, IDS[i]])
			equal(columns[i], columns[0], "%s: the column of %s" % [window, IDS[i]])
		var left := (names[0][0] as Rect2).position.x
		equal((columns[0][0] as Vector2).x, left, "%s: the names at the column's left edge" % window)
		# Past the page's widest the column is centred; below it fills the window.
		if window.x <= Tokens.page_column("wide"):
			equal(left, 24.0, "%s: which is the page's margin" % window)
		else:
			check(left > 24.0, "%s: away from the window's edge" % window)


func test_the_names_stand_before_the_core_has_spoken() -> void:
	var stage := await open(Vector2i(1440, 900), "mockup", "connecting")
	for id: String in IDS:
		await _go(stage, id)
		_is_on(stage, id, "connecting")


## The component by itself, in a room of `width`.
func _switch(names: Array, width: float) -> TitleSwitch:
	var room := Control.new()
	room.theme = ThemeBuilder.build()
	add_child(room)
	var entries := names.map(func(n: String) -> Array: return [n.to_lower(), n])
	var titles := TitleSwitch.new(entries, str(entries[0][0]))
	room.add_child(titles)
	titles.size = Vector2(width, 0)
	for i in 3:
		await get_tree().process_frame
	return titles


func _lines(titles: TitleSwitch) -> int:
	var tops := {}
	for button: Control in titles.get_children():
		tops[button.position.y] = true
		check(button.position.x >= 0 and button.get_rect().end.x <= titles.size.x,
			"%s stays within %d" % [(button as Button).text, titles.size.x])
	return tops.size()


func test_one_two_and_five_names() -> void:
	var five := ["General", "Rider", "Devices", "Integrations", "Appearance"]
	for names: Array in [["Plans"], ["Plans", "Workouts"], five]:
		var titles := await _switch(names, 1232)
		equal(titles.get_child_count(), names.size(), "a button each")
		equal(_lines(titles), 1, "%d on one line at 1280" % names.size())
		var said: Array = []
		titles.chosen.connect(func(id: String) -> void: said.append(id))
		for button: Button in titles.get_children():
			button.pressed.emit()
		equal(said, names.slice(1).map(func(n: String) -> String: return n.to_lower()),
			"all but the current one are told")
		titles.get_parent().queue_free()
	var narrow := await _switch(five, 400)
	check(_lines(narrow) > 1, "in less room they go on to the next line")
	narrow.get_parent().queue_free()


## What is on a page: the settings by their keys, and the words.
func _keys_on(stage: Stage) -> Array:
	return stage.shell.screen.find_children("*", "Control", true, false).filter(
		func(node: Node) -> bool: return node.has_meta("setting")) \
		.map(func(node: Node) -> String: return str(node.get_meta("setting")))


func test_the_coach_s_page_has_every_row_of_the_coach_and_general_none() -> void:
	var stage := await open()
	var coach: Array = stage.fixture.object_of("settings").items.filter(
		func(item: Dictionary) -> bool: return str(item.section) == "Coach") \
		.map(func(item: Dictionary) -> String: return str(item.key))
	equal(coach, ["coach.freedom", "coach.sees_live_ride", "coach.looks_at_rides", "coach.model", "coach.effort"],
		"what the core has, in its order")
	await _go(stage, "coach_settings")
	# The model and the effort are on the provider's card (test_coach_card).
	equal(_keys_on(stage), coach.slice(0, 3), "each, in order")
	for words: String in ["Model", "Effort", "WHAT IT MAY DO",
			"Signed in with your Claude account, kept by this app."]:
		check(stage.texts().contains(words), "with " + words)
	await _go(stage, "settings")
	equal(_keys_on(stage).filter(func(key: String) -> bool: return key.begins_with("coach.")), [], "none")
	for words: String in ["Model", "Effort", "WHAT IT MAY DO", "Claude"]:
		check(not stage.texts().contains(words), "nothing of " + words)
	for kept: String in ["interface.theme", "interface.zoom", "sync.rides", "ride.power_source"]:
		check(_keys_on(stage).has(kept), "General keeps " + kept)


func test_the_four_names_fit_the_narrowest_window() -> void:
	for zoom: int in [100, 150]:
		var stage := await open(Vector2i(960, 600))
		stage.fixture.set_setting("interface.zoom", zoom)
		await stage.frames(6)
		await _go(stage, "coach_settings")
		var room := stage.shell.screen.get_global_rect()
		for name_of: Button in _titles(stage):
			check(room.encloses(name_of.get_global_rect()), "%s at %d %%: %s in %s"
				% [name_of.text, zoom, name_of.get_global_rect(), room])
