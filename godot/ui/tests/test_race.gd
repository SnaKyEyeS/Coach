extends TestCase
## The Race page and its pop-up, over what a real host said before a race
## (`recorded/race.jsonl`) and the states made from it (`RaceStates`). No
## command is answered: what is sent is looked at.

var _replay: ReplayCore


func _page(window := Vector2i(1440, 900), change := Callable()) -> Stage:
	close()
	_replay = ReplayCore.new("race")
	RaceStates.local_files(_replay)
	_stage = Stage.new(window, "mockup", "ready", "dark", _replay)
	add_child(_stage)
	await _stage.frames(3)
	if change.is_valid():
		change.call()
	_stage.shell.go("start")
	await _stage.frames(10)
	return _stage


func _find(name_of: String, under: Node = null) -> Control:
	var found := (under if under else _stage.shell).find_children(name_of, "", true, false)
	return null if found.is_empty() else found[0]


func _by_key(key: String) -> Control:
	for node: Control in _stage.shell.find_children("*", "Control", true, false):
		if str(node.get_meta("focus_key", "")) == key and node.is_visible_in_tree():
			return node
	return null


func _press(key: String) -> void:
	var button := _by_key(key) as BaseButton
	check(button != null and not button.disabled, "a button " + key)
	if button:
		button.pressed.emit()
	await _stage.frames(8)


func _key(code: Key) -> void:
	_stage.key(code)
	await _stage.frames(8)


func _sent(name_of: String) -> Array:
	return _replay.sent.filter(func(c: Variant) -> bool: return c is Dictionary and c.has(name_of)) \
		.map(func(c: Variant) -> Variant: return c[name_of])


func _popup() -> Control:
	return _stage.shell.popover


## A rider, and an attack of his, as the latest state has them: ids are the
## core's, and nothing is read from them.
func _bot(name_of: String) -> Dictionary:
	for bot: Dictionary in RaceStates.setup(_replay).bots:
		if bot.name == name_of:
			return bot
	return {}


func _id(name_of: String) -> String:
	return str(_bot(name_of).id)


func _attack_id(name_of: String) -> String:
	return str(_bot(name_of).attacks[0].id)


func _offer(offers: Array, label: String) -> Dictionary:
	for offer: Dictionary in offers:
		if offer.label == label:
			return offer.command
	return {}


func _row(name_of: String) -> Control:
	for node: Control in _popup().find_children("*", "Container", true, false):
		if str(node.get_meta("bot", "")) == _id(name_of):
			return node
	return null


func _open_riders() -> void:
	# A press by hand gives the button the keyboard first.
	(_by_key("riders") as Button).grab_focus()
	await _press("riders")
	await _stage.frames(8)


func _within(node: Control, window: Vector2i) -> bool:
	return Rect2(Vector2.ZERO, Vector2(window)).grow(0.5).encloses(node.get_global_rect())


func test_the_race_is_on_the_free_ride_s_page() -> void:
	var stage := await _page()
	var race := RaceStates.setup(_replay)
	var texts := stage.texts()
	equal((_find("Kind") as Label).text, "RACE", "above the title")
	for wanted: String in [race.about_text, race.figures[0].text, race.figures[2].text, "The Holloway",
			"Riders and attacks", race.attack_count_text, "Power measured by"]:
		check(texts.contains(wanted), wanted)
	equal((_find("Laps").find_child("Value", true, false) as Label).text, "2", "the laps")
	check(not texts.contains("Intensity") and not texts.contains("Mode"), "no intensity, no mode")
	equal((_find("Map") as RouteMap).ends, RouteMap.Ends.LOOP, "one place to start and finish")
	check(_find("Profile") is RouteProfile and _find("Picture") != null, "profile and picture")
	var start := _by_key("Start") as Button
	equal(start.text, str(_replay.state("preparation").preparation.start_offer.label), "the core's words")
	# A hilly road is raced on like any other: nothing refuses it.
	equal(_replay.state("preparation").preparation.start_offer.refused_text, null, "the core refuses nothing")
	check(not start.disabled, "ready to start")


func test_laps_and_riders_are_stepped() -> void:
	var stage := await _page()
	await _press("More: laps")
	await _press("Less: riders")
	equal(_sent("set_race_laps"), [{"laps": 3}], "one more lap")
	equal(_sent("set_race_bots"), [{"count": 10}], "one rider less")
	_replay.answer_all()
	RaceStates.laps(_replay, 20)
	RaceStates.riders(_replay, 1)
	await stage.frames(8)
	check((_by_key("More: laps") as Button).disabled and (_by_key("Less: riders") as Button).disabled,
		"not past the ends")


func test_a_level_after_changes_by_hand_is_asked_about() -> void:
	var stage := await _page()
	await _press("Harder")
	check(_replay.sent.is_empty() and stage.texts().contains("Make the riders"), "asked first")
	equal(stage.gui_get_focus_owner(), _by_key("no"), "the keyboard on Cancel")
	await _key(KEY_ESCAPE)
	check(not stage.texts().contains("Make the riders") and stage.shell.screen_name == "start", "Escape takes it back")
	await _press("Calm")
	await _press("no")
	check(_replay.sent.is_empty(), "cancelled")
	await _press("Calm")
	await _press("yes")
	equal(_sent("choose_race_temper"), [{"temper": "calm"}], "sent on yes")
	RaceStates.edit(_replay, func(race: Dictionary) -> void:
		for offer: Dictionary in race.levels:
			offer.confirm_text = null)
	await stage.frames(8)
	await _press("Harder")
	equal(_sent("choose_race_level"), [{"level": "harder"}], "nothing to ask: sent at once")


func test_start_is_pressed_when_the_core_allows() -> void:
	var stage := await _page(Vector2i(1440, 900), func() -> void: RaceStates.can_start(_replay))
	await _press("Start")
	equal(_replay.sent, [{"start_ride": null}], "the offer's command")


func test_a_road_that_is_no_loop() -> void:
	var stage := await _page(Vector2i(1440, 900), func() -> void: RaceStates.one_way(_replay))
	check(stage.texts().contains("Start to finish") and _by_key("More: laps") == null, "no laps to choose")
	var line := _find("Line") as RouteMap
	equal(line.ends, RouteMap.Ends.ONE_WAY, "a start and a finish")


func test_the_flat_road_has_figures_and_a_level_line() -> void:
	var stage := await _page(Vector2i(1440, 900), func() -> void: RaceStates.flat(_replay))
	check(_find("Map") == null and _find("Profile") is RouteProfile, "no map, a profile")
	check(stage.texts().contains(RaceStates.setup(_replay).figures[0].text), "the figures")


func test_a_device_that_is_not_ready_says_why() -> void:
	var stage := await _page(Vector2i(1280, 720), func() -> void: RaceStates.device_away(_replay))
	check(stage.texts().contains("pedal it awake"), "its sentence")


func test_start_and_the_profile_are_in_sight_in_a_low_window() -> void:
	for road: Callable in [func() -> void: pass, func() -> void: RaceStates.flat(_replay),
			func() -> void: RaceStates.one_way(_replay)]:
		var stage := await _page(Vector2i(1280, 720), road)
		check(_within(_by_key("Start"), Vector2i(1280, 720)), "Start")
		check(_within(_find("Profile"), Vector2i(1280, 720)), "the profile: %s" % _find("Profile").get_global_rect())
	var stage := await _page()
	check(_within(_by_key("Start"), Vector2i(1440, 900)), "Start at 1440")
	var start := _by_key("Start")
	equal(start.get_parent().get_index(), start.get_parent().get_parent().get_child_count() - 1,
		"where all fits it closes the column")
	var scroll := stage.shell.screen.find_children("*", "ScrollContainer", true, false)[0] as ScrollContainer
	check((scroll.get_child(0) as Control).size.y <= scroll.size.y, "nothing to scroll at 900")


func test_the_pop_up_has_a_row_for_each_rider() -> void:
	var stage := await _page()
	await _open_riders()
	var race := RaceStates.setup(_replay)
	check(_popup() != null, "open")
	for bot: Dictionary in race.bots:
		check(_row(bot.name) != null, bot.name)
	check(stage.texts().contains("11 riders and you"), "how many")
	check(stage.texts().contains(race.bots[1].attacks[0].text), "an attack on a chip")
	check(stage.texts().contains(race.bots[0].level.value_text), "level with W/kg")


func test_what_is_changed_about_a_rider() -> void:
	var stage := await _page()
	await _open_riders()
	var anna := _id("Anna")
	var list := _by_key("style " + anna) as OptionButton
	list.item_selected.emit(1)
	await _press("More: level " + anna)
	await _press("Less: mass " + anna)
	await _press("attack " + anna)
	await _press("remove " + _id("Ben"))
	equal(_sent("edit_race_bot"), [_bot("Anna").styles[1].command.edit_race_bot,
		{"bot_id": anna, "change": {"level_percent": 106}}, {"bot_id": anna, "change": {"mass_kg": 67}}], "edits")
	await _press("as you " + anna)
	equal(_sent("add_race_attack"), [_bot("Anna").offers[0].command.add_race_attack], "one more attack")
	equal(_sent("remove_race_bot"), [{"bot_id": _id("Ben")}], "one rider less")
	await _press("add")
	await _press("shuffle")
	equal(_replay.sent.slice(-2), [{"add_race_bot": null}, {"shuffle_race": null}], "at the foot")


func test_a_name_is_typed_and_a_new_state_does_not_take_it() -> void:
	var stage := await _page()
	await _open_riders()
	var anna := _id("Anna")
	await _press("rename " + anna)
	var edit := stage.gui_get_focus_owner() as LineEdit
	check(edit != null, "a field with the keyboard")
	if edit == null:
		return
	edit.text = "Ann"
	edit.caret_column = 3
	RaceStates.edit(_replay, func(race: Dictionary) -> void: race.attack_count_text = "told again")
	await stage.frames(8)
	edit = stage.gui_get_focus_owner() as LineEdit
	equal(edit.text if edit else "", "Ann", "kept")
	check(_replay.sent.is_empty(), "and not given half typed")
	edit.text_submitted.emit(edit.text)
	await stage.frames(8)
	equal(_sent("edit_race_bot"), [{"bot_id": anna, "change": {"name": "Ann"}}], "given on Enter")
	await _press("rename " + _id("Ben"))
	(stage.gui_get_focus_owner() as LineEdit).text = "Bo"
	await _key(KEY_ESCAPE)
	equal(_sent("edit_race_bot").size(), 1, "Escape gives up the name")
	check(_popup() != null, "and only that")


func test_an_attack_is_opened_changed_and_left() -> void:
	var stage := await _page()
	await _open_riders()
	var id := _attack_id("Ben")
	var attack: Dictionary = _bot("Ben").attacks[0]
	await _press("chip " + id)
	check(stage.texts().contains(attack.strength_text) and stage.texts().contains(attack.at_text), "told")
	check(stage.texts().contains("Attack by Ben"), "whose")
	await _press("duration 30 s")
	await _press("strength 120 %")
	equal(_sent("edit_race_attack"), [_offer(attack.durations, "30 s").edit_race_attack,
		_offer(attack.strengths, "120 %").edit_race_attack], "changed")
	await _key(KEY_ESCAPE)
	check(_popup() != null and _by_key("back") == null, "Escape goes back to the list")
	equal(stage.gui_get_focus_owner(), _by_key("chip " + id), "on the chip")
	await _press("chip " + id)
	await _press("remove attack")
	equal(_sent("remove_race_attack"), [{"attack_id": id}], "taken out")
	check(_by_key("back") == null, "back in the list")
	await _key(KEY_ESCAPE)
	check(_popup() == null, "Escape closes the pop-up")
	equal(stage.gui_get_focus_owner(), _by_key("riders"), "back on its row")


func _mouse(stage: Stage, at: Vector2, pressed: Variant) -> void:
	var event: InputEventMouse
	if pressed == null:
		event = InputEventMouseMotion.new()
	else:
		var button := InputEventMouseButton.new()
		button.button_index = MOUSE_BUTTON_LEFT
		button.pressed = pressed
		event = button
	event.position = at
	event.global_position = at
	stage.push_input(event, true)


func test_a_flag_is_dragged_moved_by_keys_and_pressed() -> void:
	var stage := await _page()
	await _open_riders()
	var race := RaceStates.setup(_replay)
	var profile := _find("Profile", _popup()) as RouteProfile
	var box := profile.get_global_rect()
	var id := _attack_id("Ben")
	var mark: Dictionary = race.marks.filter(func(one: Dictionary) -> bool: return one.id == id)[0]
	var from := box.position + Vector2(box.size.x * mark.at_m / race.length_m, box.size.y - 40.0)
	var to := Vector2(box.position.x + box.size.x * 0.25, from.y)
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	_mouse(stage, from, null)
	_mouse(stage, from, true)
	_mouse(stage, to, null)
	await stage.frames(3)
	check(profile.is_dragging(), "dragged")
	RaceStates.edit(_replay, func(r: Dictionary) -> void: r.attack_count_text = "told meanwhile")
	await stage.frames(5)
	check(is_instance_valid(profile) and profile.is_dragging(), "a new state waits")
	_mouse(stage, to, false)
	await stage.frames(10)
	var moves := _sent("move_race_attack")
	equal(moves.size(), 1, "moved once")
	if moves.size() == 1:
		equal(moves[0].attack_id, mark.id, "that attack")
		check(absf(moves[0].at_m - 0.25 * race.length_m) < 30.0, "to there: %s" % moves[0].at_m)
	profile = _find("Profile", _popup()) as RouteProfile
	profile.grab_focus()
	await _key(KEY_RIGHT)
	_replay.answer_placed(_sent("move_race_attack").back().at_m)
	RaceStates.edit(_replay, func(r: Dictionary) -> void:
		for one: Dictionary in r.marks:
			if one.id == id:
				one.at_m = _sent("move_race_attack").back().at_m)
	await stage.frames(8)
	(_find("Profile", _popup()) as Control).grab_focus()
	await _key(KEY_RIGHT)
	moves = _sent("move_race_attack")
	equal(moves.size(), 3, "an arrow moves")
	check(moves[2].at_m > moves[1].at_m, "and the next goes on from there")
	box = (_find("Profile", _popup()) as Control).get_global_rect()
	var now: Dictionary = RaceStates.setup(_replay).marks.filter(
		func(one: Dictionary) -> bool: return one.id == id)[0]
	from = box.position + Vector2(box.size.x * now.at_m / race.length_m, box.size.y - 40.0)
	_mouse(stage, from, true)
	_mouse(stage, from, false)
	await stage.frames(8)
	check(_by_key("back") != null, "a press opens the attack")


func test_twenty_riders_fit_a_low_window() -> void:
	var window := Vector2i(1280, 720)
	var stage := await _page(window, func() -> void: RaceStates.riders(_replay, 20))
	await _open_riders()
	check(_within(_stage.shell.popover.get_node("Panel"), window), "the pop-up is in the window")
	for key in ["done", "add", "race profile"]:
		check(_within(_by_key(key), window), key + " is in sight")
	var list := _find("List", _popup()) as ScrollContainer
	check((list.get_child(0) as Control).size.y > list.size.y and list.size.y > 200.0, "the list scrolls")
	var outer := _popup().find_children("*", "ScrollContainer", true, false)[0] as ScrollContainer
	check((outer.get_child(0) as Control).size.y <= outer.size.y + 0.5, "and only the list")


func test_tab_reaches_everything_in_the_pop_up() -> void:
	var stage := await _page()
	await _open_riders()
	var wanted: Array[Control] = []
	for node: Control in _popup().find_children("*", "Control", true, false):
		if node.focus_mode == Control.FOCUS_ALL and node.is_visible_in_tree() \
				and not (node is BaseButton and (node as BaseButton).disabled) and node.name != "Scrim" \
				and not node is ScrollBar:
			wanted.append(node)
			if node is BaseButton:
				check(node.size.y >= 24.0 and node.size.x >= 24.0, "large enough: %s %s" % [node.get_meta("focus_key", ""), node.size])
	var reached := {}
	for i in wanted.size() + 10:
		await _key(KEY_TAB)
		var owner := stage.gui_get_focus_owner()
		if owner:
			reached[owner] = true
	for control in wanted:
		check(reached.has(control), "Tab reaches %s" % control.get_meta("focus_key", control.name))


func test_race_in_the_ride_menu() -> void:
	var stage := await _page()
	stage.shell.go("home")
	await stage.frames(5)
	stage.shell.open_ride_menu()
	await stage.frames(8)
	var free := _by_key("ride ride_free")
	var race := _by_key("ride ride_race")
	check(free != null and race != null and free != race, "told apart from the free ride")
	await _press("ride ride_race")
	equal(_replay.sent, [{"choose": {"ride": "race"}}], "chosen")
	var preparation: Dictionary = _replay.state("preparation").preparation
	for offer: Dictionary in preparation.ride_offers:
		offer.refused_text = "Not now." if offer.label == "Race" else offer.refused_text
	_replay.set_area("preparation", preparation)
	await stage.frames(5)
	stage.shell.open_ride_menu()
	await stage.frames(8)
	var entry := _by_key("ride ride_race") as Button
	check(entry != null and entry.disabled and entry.tooltip_text == "Not now.", "drawn as its offer says")


func test_the_chosen_segment_is_filled() -> void:
	var stage := await _page()
	for button: Button in stage.shell.screen.find_children("*", "Button", true, false):
		if button.theme_type_variation == &"SegmentOn":
			var style := button.get_theme_stylebox("normal") as StyleBoxFlat
			check(style.draw_center and style.bg_color.is_equal_approx(Tokens.c("card_head")), button.text)
		elif button.theme_type_variation == &"Segment":
			check(not (button.get_theme_stylebox("normal") as StyleBoxFlat).draw_center, "not " + button.text)


func _shows_controls(name_of: String) -> bool:
	var style := _by_key("style " + _id(name_of))
	return style.modulate.a > 0.5


func _move_to(at: Vector2) -> void:
	_stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	_mouse(_stage, at, null)
	await _stage.frames(4)


func test_a_row_shows_its_controls_under_the_pointer_or_the_keyboard() -> void:
	var stage := await _page()
	await _open_riders()
	check(not _shows_controls("Anna") and not _shows_controls("Ben"), "quiet words at first")
	check(stage.texts().contains(_bot("Anna").style_text) and stage.texts().contains(_bot("Anna").mass.value_text), "told")
	var row := _row("Ben")
	equal(roundi(row.size.y), 36, "a low row")
	var before := {}
	for node: Control in row.find_children("*", "Control", true, false):
		before[node] = node.get_global_rect()
	await _move_to(row.get_global_rect().get_center())
	check(_shows_controls("Ben") and not _shows_controls("Anna"), "that under the pointer")
	for node: Control in before:
		check(node.get_global_rect() == before[node], "nothing shifts: %s" % node)
	await _move_to(Vector2(2, 2))
	check(not _shows_controls("Ben"), "left")
	_by_key("remove " + _id("Anna")).grab_focus()
	await stage.frames(4)
	check(_shows_controls("Anna"), "that with the keyboard")
	_by_key("More: level " + _id("Ben")).grab_focus()
	await stage.frames(4)
	check(_shows_controls("Ben") and not _shows_controls("Anna"), "and goes with it")


func test_an_attack_s_view_has_only_what_is_its_own() -> void:
	var stage := await _page()
	await _open_riders()
	await _press("chip " + _attack_id("Ben"))
	var texts := stage.texts()
	check(_by_key("add") == null and _by_key("shuffle") == null and not texts.contains("riders and you"),
		"nothing of the list's")
	check(not texts.contains("when their style tells them to"), "nor its hint")
	var back := _by_key("back")
	var title := _find("Title", _popup())
	check(back.get_global_rect().end.y <= title.get_global_rect().position.y, "the way back above the title")
	check(_by_key("done") != null, "Done stays")


func test_a_refusal_is_said_in_the_pop_up() -> void:
	var stage := await _page()
	await _open_riders()
	await _press("shuffle")
	_replay.answer(false, "That rider is gone.")
	await stage.frames(8)
	var said := _find("Refusal", _popup()) as Label
	check(said != null and said.text == "That rider is gone." and said.is_visible_in_tree(), "in the pop-up")
	await _press("shuffle")
	_replay.answer(true)
	await stage.frames(8)
	check(_find("Refusal", _popup()) == null, "gone with the next that is done")


func test_a_weight_of_his_own_goes_back_to_the_rider_s() -> void:
	var stage := await _page()
	await _open_riders()
	var anna := _id("Anna")
	check((_by_key("as you " + anna) as Button).theme_type_variation == &"NavCurrent", "the one that holds")
	await _press("as you " + anna)
	check(_replay.sent.is_empty(), "nothing to send")
	RaceStates.edit(_replay, func(race: Dictionary) -> void:
		race.bots[0].mass.value_text = "55 kg"
		race.bots[0].mass_as_you.is_chosen = false)
	await stage.frames(8)
	await _press("as you " + anna)
	equal(_sent("edit_race_bot"), [{"bot_id": anna, "change": {"mass_kg": null}}], "offered by the core")


func test_a_road_that_cannot_be_read() -> void:
	var stage := await _page(Vector2i(1440, 900), func() -> void: RaceStates.unreadable(_replay))
	var words := str(RaceStates.setup(_replay).problem_text)
	check(_find("Profile") == null and _by_key("More: laps") == null, "no profile, no laps")
	check(_find("Problem") != null and stage.texts().contains(words), "why, in their place")
	await _open_riders()
	check(_find("Profile", _popup()) == null and _popup().find_children("Problem", "", true, false).size() == 1,
		"none in the pop-up either")
	check(_row("Anna") != null, "the riders are there all the same")
	var anna := _id("Anna")
	for key: String in ["add", "shuffle", "attack " + anna, "remove " + anna, "rename " + anna, "as you " + anna,
			"style " + anna]:
		check((_by_key(key) as BaseButton).disabled, "as its offer says: " + key)
	for key: String in ["More: level " + anna, "Less: level " + anna, "More: mass " + anna, "Less: mass " + anna]:
		var step := _by_key(key) as BaseButton
		check(step.disabled and step.tooltip_text == words, "no change by hand: " + key)
	var said := _by_key("riders").find_children("*", "Label", true, false).map(func(one: Label) -> String: return one.text)
	equal(said, ["Riders and attacks", "", "›"], "no count of attacks")


func test_what_is_looked_at_and_gone_gives_way_to_the_list() -> void:
	var stage := await _page()
	await _open_riders()
	await _press("chip " + _attack_id("Ben"))
	await _press("remove attack")
	await _press("chip " + _attack_id("Carl"))
	RaceStates.edit(_replay, func(race: Dictionary) -> void:
		race.bots = race.bots.filter(func(one: Dictionary) -> bool: return one.name != "Carl"))
	await stage.frames(10)
	check(_by_key("back") == null and _popup() != null, "back in the list")
	await _press("shuffle")
	_replay.answer(false, "That rider is no longer in the race.")
	await stage.frames(8)
	check(stage.texts().contains("no longer in the race"), "a conflict's sentence")


func test_a_refused_start_says_why_once() -> void:
	var stage := await _page()
	var preparation: Dictionary = _replay.state("preparation").preparation
	preparation.missing = ["One thing.", "Another."]
	preparation.start_offer.refused_text = "One thing. Another."
	_replay.set_area("preparation", preparation)
	await stage.frames(8)
	equal(stage.texts().count("One thing."), 1, "not again in one line")


func _owner() -> Control:
	return _stage.gui_get_focus_owner()


func _inside_popup() -> bool:
	return _popup() != null and _owner() != null and _popup().is_ancestor_of(_owner())


func _keys_inside(what: String) -> void:
	check(_inside_popup(), what + ": the keyboard is in the pop-up")
	# Round once and back to where it began, from the first that Tab reaches.
	await _key(KEY_TAB)
	var start := _owner()
	var presses := 0
	for i in 150:
		_stage.key(KEY_TAB)
		await _stage.frames(1)
		presses += 1
		if not _inside_popup() or _owner() == start:
			break
	check(_inside_popup() and presses < 150, what + ": Tab goes round in it")
	for code: Key in [KEY_UP, KEY_UP, KEY_UP, KEY_LEFT, KEY_LEFT, KEY_DOWN, KEY_DOWN, KEY_RIGHT]:
		await _key(code)
		if not _inside_popup():
			break
	check(_inside_popup(), what + ": so do the arrows")


func test_a_pop_up_has_the_keyboard() -> void:
	var stage := await _page()
	(_by_key("riders") as Button).grab_focus()
	await _key(KEY_ENTER)
	await stage.frames(8)
	var first := _popup()
	check(_inside_popup(), "on opening")
	equal(_owner(), _by_key("done"), "on Done")
	check(_owner().has_focus(true), "shown, for it was opened by a key")
	await _keys_inside("riders")
	(_by_key("done") as Button).grab_focus()
	await _key(KEY_ENTER)
	check(_popup() == null or _popup() == first, "no second one")
	await _press("riders")
	await _key(KEY_ESCAPE)
	(_find("Open map") as Button).grab_focus()
	await _key(KEY_ENTER)
	await _keys_inside("the map")
	await _key(KEY_ESCAPE)
	for key: String in ["world", "route"]:
		(_by_key(key) as Button).pressed.emit()
		await stage.frames(10)
		await _keys_inside(key + " picker")
		await _key(KEY_ESCAPE)


func test_the_keyboard_stays_where_something_was_done() -> void:
	var stage := await _page()
	(_by_key("Harder") as Button).grab_focus()
	await _key(KEY_ENTER)
	await _key(KEY_ENTER)
	equal(_owner(), _by_key("Harder"), "Cancel goes back to the segment")
	await _key(KEY_ENTER)
	await _key(KEY_ESCAPE)
	equal(_owner(), _by_key("Harder"), "so does Escape")
	await _open_riders()
	var anna := _id("Anna")
	await _press("rename " + anna)
	await _key(KEY_ENTER)
	await stage.frames(8)
	equal(_owner(), _by_key("rename " + anna), "Enter stays on the name")
	var ben := _id("Ben")
	var next := str(RaceStates.setup(_replay).bots[2].id)
	(_by_key("remove " + ben) as Button).grab_focus()
	await _key(KEY_ENTER)
	RaceStates.edit(_replay, func(race: Dictionary) -> void:
		race.bots = race.bots.filter(func(one: Dictionary) -> bool: return one.id != ben))
	await stage.frames(10)
	equal(_owner(), _by_key("remove " + next), "the next row's remove")


func _flags_of(profile: RouteProfile) -> Array:
	return profile._flags()


func test_the_first_tab_onto_the_profile_picks_a_flag() -> void:
	var stage := await _page()
	await _open_riders()
	var profile := _find("Profile", _popup()) as RouteProfile
	profile.grab_focus()
	await stage.frames(3)
	equal(profile.chosen, str(RaceStates.setup(_replay).marks.filter(
		func(one: Dictionary) -> bool: return one.is_movable)[0].id), "the first one")


## Five attacks at one metre.
func _five(at_m: float) -> void:
	RaceStates.edit(_replay, func(race: Dictionary) -> void:
		var mark: Dictionary = race.marks.filter(func(one: Dictionary) -> bool: return one.is_movable)[0]
		var attack: Dictionary = race.bots[0].attacks[0]
		race.marks = race.marks.filter(func(one: Dictionary) -> bool: return not one.is_movable)
		race.bots[0].attacks = []
		for i in 5:
			var more: Dictionary = mark.duplicate(true)
			more.id = "five%d" % i
			more.at_m = at_m
			race.marks.append(more)
			var other: Dictionary = attack.duplicate(true)
			other.id = more.id
			race.bots[0].attacks.append(other))


## So many attacks of the first rider, each a copy of one he has.
func _attacks_of_the_first(count: int) -> void:
	RaceStates.edit(_replay, func(race: Dictionary) -> void:
		var attack: Dictionary = race.bots[0].attacks[0]
		race.bots[0].attacks = []
		for i in count:
			var other: Dictionary = attack.duplicate(true)
			other.id = "six%d" % i
			other.text = "Lap 7, climb 2 · 45 s"
			race.bots[0].attacks.append(other))


func test_flags_at_one_place_are_all_seen_and_taken() -> void:
	for window: Vector2i in [Vector2i(1440, 900), Vector2i(960, 720)]:
		var stage := await _page(window)
		var length := float(RaceStates.setup(_replay).length_m)
		for at: float in [length * 0.5, length]:
			_five(at)
			await stage.frames(8)
			await _open_riders()
			var profile := _find("Profile", _popup()) as RouteProfile
			var flags := _flags_of(profile)
			var rows := {}
			for flag: Dictionary in flags:
				rows[flag.row] = true
				check(not str(flag.name).is_empty(), "named")
				var point := Vector2(flag.from + (flag.to - flag.from) / 2.0, flag.row * 14.0 + 8.0)
				equal(profile._flag_at(point, true).get("mark").id, flag.mark.id, "the pointer takes that one")
			equal(rows.size(), 5, "each in a row of its own at %s" % window)
			profile.grab_focus()
			var seen := {}
			for i in 5:
				await _key(KEY_DOWN)
				seen[(_find("Profile", _popup()) as RouteProfile).chosen] = true
			equal(seen.size(), 5, "the arrows choose each")
			stage.shell.close_popover()
			await stage.frames(3)


func test_five_attacks_stand_side_by_side() -> void:
	var stage := await _page()
	_five(5000.0)
	await stage.frames(8)
	await _open_riders()
	var chips: Array[Control] = []
	for i in 5:
		chips.append(_by_key("chip five%d" % i))
	check(chips[0].position.y == chips[1].position.y, "two to a line at least: %s %s" % [chips[0].position, chips[1].position])


func test_quick_presses_all_count_and_stop_at_the_end() -> void:
	var stage := await _page()
	var more := _by_key("More: laps") as Button
	for i in 4:
		more.pressed.emit()
	equal(_sent("set_race_laps"), [{"laps": 3}, {"laps": 4}, {"laps": 5}, {"laps": 6}], "four count four")
	RaceStates.laps(_replay, 3)
	await stage.frames(5)
	(_by_key("More: laps") as Button).pressed.emit()
	equal(_sent("set_race_laps").back(), {"laps": 7}, "on from what was asked, though an answer has come")
	for i in 30:
		(_by_key("More: laps") as Button).pressed.emit()
	equal(_sent("set_race_laps").back(), {"laps": 20}, "never past the limit")
	equal(_sent("set_race_laps").size(), 18, "and nothing more is sent there")
	check((_by_key("More: laps") as Button).disabled, "no further")


func test_an_arrow_moves_a_flag_or_does_nothing() -> void:
	var stage := await _page()
	await _open_riders()
	var race := RaceStates.setup(_replay)
	var id := _attack_id("Ben")
	var at: float = race.marks.filter(func(one: Dictionary) -> bool: return one.id == id)[0].at_m
	var profile := _find("Profile", _popup()) as RouteProfile
	profile.chosen = id
	profile.grab_focus()
	await _key(KEY_RIGHT)
	_replay.answer_placed(at)
	await stage.frames(4)
	var moves := _sent("move_race_attack")
	equal(moves.size(), 2, "put back where it was: asked a step further")
	check(moves[1].at_m > moves[0].at_m, "further")
	_replay.answer_placed(at + 800.0)
	await stage.frames(4)
	equal(_sent("move_race_attack").size(), 2, "it got elsewhere")
	await _key(KEY_LEFT)
	check(_sent("move_race_attack").back().at_m < at, "and back again from where it is")
	_replay.answer_placed(at - 800.0)
	await stage.frames(4)
	# At the end of the road a press on does nothing, every time.
	RaceStates.edit(_replay, func(r: Dictionary) -> void:
		for mark: Dictionary in r.marks:
			if mark.id == id:
				mark.at_m = r.length_m)
	await stage.frames(8)
	var before := _sent("move_race_attack").size()
	(_find("Profile", _popup()) as Control).grab_focus()
	await _key(KEY_RIGHT)
	await _key(KEY_RIGHT)
	equal(_sent("move_race_attack").size(), before, "nothing to send")


func test_new_states_leave_no_nodes_behind() -> void:
	var stage := await _page()
	await _open_riders()
	var orphans := func() -> int: return int(Performance.get_monitor(Performance.OBJECT_ORPHAN_NODE_COUNT))
	var before: int = orphans.call()
	for i in 10:
		RaceStates.edit(_replay, func(race: Dictionary) -> void: race.attack_count_text = str(i))
		await stage.frames(5)
	equal(orphans.call(), before, "none more")


func test_a_rider_s_attacks_wrap_inside_the_attacks_column() -> void:
	for window: Vector2i in [Vector2i(1440, 900), Vector2i(1920, 1080), Vector2i(1280, 720)]:
		var stage := await _page(window)
		_attacks_of_the_first(6)
		await stage.frames(8)
		await _open_riders()
		var head: Label = null
		for label: Label in _popup().find_children("*", "Label", true, false):
			if label.text == "Attacks":
				head = label
		var rider: Dictionary = RaceStates.setup(_replay).bots[0]
		var row := _row(str(rider.name))
		var column := (_find("Attacks", row) as Control).get_global_rect()
		equal(column.position.x, head.get_global_rect().position.x, "the column is under its head at %s" % window)
		var tops := {}
		for i in 6:
			var chip := _by_key("chip six%d" % i).get_global_rect()
			tops[chip.position.y] = true
			check(chip.position.x >= column.position.x and chip.end.x <= column.end.x,
				"attack %d in the column at %s: %s in %s" % [i, window, chip, column])
			check(row.get_global_rect().encloses(chip), "attack %d in the row at %s" % [i, window])
		check(tops.size() > 1, "on several lines")
		var first := _by_key("chip six0").get_global_rect()
		equal(_by_key("rename " + str(rider.id)).get_global_rect().get_center().y, first.get_center().y,
			"the name is level with the first line at %s" % window)


func test_the_neutral_start_is_chosen_from_the_core_s_offers() -> void:
	await _page(Vector2i(1440, 900), func() -> void: RaceStates.can_start(_replay))
	var roll_out: Dictionary = RaceStates.setup(_replay).roll_out
	var list := _by_key("roll_out") as OptionButton
	check(list != null and not list.disabled, "a list")
	if list == null:
		return
	var labels := range(list.item_count).map(func(i: int) -> String: return list.get_item_text(i))
	equal(labels, roll_out.lengths.map(func(o: Dictionary) -> String: return o.label), "the core's choices")
	equal(list.get_item_text(list.selected), roll_out.length_text, "the chosen one")
	equal(list.tooltip_text, roll_out.about_text, "what the core says of it")
	var told := _find("Neutral start about") as Label
	check(told != null and told.text == roll_out.about_text, "and written out")
	for i in list.item_count:
		list.item_selected.emit(i)
	await _stage.frames(5)
	equal(_sent("set_race_roll_out").map(func(c: Dictionary) -> int: return int(c.metres)), [0, 250, 1000, 2000],
		"its metres sent, none for the chosen one")


func test_the_neutral_start_s_line_is_written_when_the_core_says_so() -> void:
	# The core's words for a level road, one that runs down, one that climbs.
	for words: String in [
			"About 1 min behind the lead car. The race counts from the flag.",
			"About 1 min behind the lead car. The race counts from the flag. " \
				+ "Downhill, up to 10 %: the trainer's gear is not learned there.",
			"About 4 min behind the lead car. The race counts from the flag. Uphill, up to 13 %.",
			"This road is too short for one: the race begins from a standstill."]:
		await _page(Vector2i(1440, 900), func() -> void:
			RaceStates.edit(_replay, func(race: Dictionary) -> void:
				race.roll_out.merge({"about_text": words, "is_told": true}, true)))
		var line := _find("Neutral start about") as Label
		check(line != null and line.text == words, "the core's line")
	# None chosen: no line.
	await _page(Vector2i(1440, 900), func() -> void:
		RaceStates.edit(_replay, func(race: Dictionary) -> void:
			race.roll_out.merge({"length_m": 0.0, "length_text": "None", "is_told": false,
				"about_text": "The race begins from a standstill."}, true)))
	check(_find("Neutral start about") == null, "nothing to say of none")



## A plan allows a name of 100 characters: a flag's name is cut, and the pop-up
## stays as wide as the window lets it be.
func test_very_long_names_push_nothing_out() -> void:
	for spaced: bool in [true, false]:
		await _page(Vector2i(1440, 900), func() -> void: RaceStates.long_names(_replay, 100, spaced))
		var profile := _find("Profile") as RouteProfile
		var named := profile._flags().filter(func(flag: Dictionary) -> bool: return flag.name != "")
		check(not named.is_empty(), "a flag has its name")
		for flag: Dictionary in named:
			check(str(flag.name).ends_with("…") and flag.to - flag.from <= RouteProfile.NAME_WIDE + 16.0,
				"a flag's name is cut: %s" % flag)
		await _open_riders()
		_stage.shell.popover.find_children("*", "Button", true, false).filter(
			func(button: Button) -> bool: return str(button.get_meta("focus_key", "")).begins_with("chip "))[0] \
			.pressed.emit()
		await _stage.frames(10)
		var layer := _stage.shell.popover
		check(Rect2(Vector2.ZERO, layer.size).encloses(layer.panel_rect()), "within the window: %s" % layer.panel_rect())
		var editor := _find("Editor", layer)
		check(editor != null and editor.get_global_rect().end.x <= layer.panel_rect().end.x + 1.0,
			"the editor within the pop-up: %s" % [editor.get_global_rect() if editor else null])
