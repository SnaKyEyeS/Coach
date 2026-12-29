extends TestCase
## Where a ride stands with each service: the rows at the foot of a summary and in
## the calendar's pop-up of a ride.

const StravaStates := preload("res://ui/tests/strava_states.gd")
const Summary := preload("res://ui/tests/test_summary.gd")

var _opened: Array[String] = []


## The page after a ride, its rows as given.
func _saved(services: Array, local: Variant = null, window := Vector2i(1280, 720), theme := "dark",
		said := "after_ride") -> Stage:
	_opened = []
	var stage := await open(window, "mockup", "ready", theme)
	stage.shell.open_outside = func(what: String) -> void: _opened.append(what)
	var saved: Dictionary = Stage.Fixture.read("mockup.json")[said]
	var ride: Dictionary = saved.ride_review.ride
	ride.services = services
	ride.local_row = local if local != null else StravaStates.local()
	if saved.has("proposals"):
		stage.fixture.set_area("proposals", saved.proposals)
	stage.fixture.set_area("ride_review", saved.ride_review)
	stage.fixture.set_area("ride", {"over": {"title": "Ride saved", "ride": ride.id, "problems": [], "offers": []}})
	await stage.frames(12)
	return stage


func _say(stage: Stage, services: Array, local: Variant = null) -> void:
	var said: Dictionary = stage.fixture.object_of("ride_review").duplicate(true)
	said.ride.services = services
	said.ride.local_row = local if local != null else StravaStates.local()
	stage.fixture.set_area("ride_review", said)
	await stage.frames(10)


func _ride_id() -> String:
	return str(Stage.Fixture.read("mockup.json").after_ride.ride_review.ride.id)


func _rows(stage: Stage) -> Array:
	return stage.shell.find_child("ServiceRows", true, false).get_children()


## The label, the state and the action of a row.
func _parts(row: Control) -> Array:
	return [row.get_child(0), row.get_child(1).get_child(1), row.get_child(2)]


func _rects(stage: Stage) -> Array:
	var all: Array = []
	for row: Control in _rows(stage):
		all.append(_parts(row).map(func(one: Control) -> Rect2: return one.get_global_rect()))
	return all


## Where everything of the page is but the rows' insides.
func _elsewhere(stage: Stage) -> Array:
	var block := stage.shell.find_child("ServiceRows", true, false)
	return stage.shell.screen.find_children("*", "Control", true, false).filter(
		func(one: Node) -> bool: return one != block and not block.is_ancestor_of(one)) \
		.map(func(one: Control) -> String: return "%s %s" % [one.get_class(), one.get_global_rect()])


func _action(stage: Stage, at: int) -> Control:
	return _parts(_rows(stage)[at])[2]


func test_every_case_in_one_grammar_and_nothing_moves() -> void:
	var intervals := StravaStates.intervals_cases()
	var strava := StravaStates.strava_cases()
	var stage := await _saved([intervals.asks, strava["not sent"]])
	var rects := _rects(stage)
	var elsewhere := _elsewhere(stage)
	equal(rects.size(), 3, "two services and this computer")
	for column in 3:
		equal([rects[1][column].position.x, rects[2][column].position.x],
			[rects[0][column].position.x, rects[0][column].position.x], "column %d lines up" % column)
	equal([rects[0][2].size, rects[1][2].size, rects[2][2].size], [ServiceRows.ACTION, ServiceRows.ACTION,
		ServiceRows.ACTION], "the actions' size")
	equal(rects[0][2].end.x, rects[2][2].end.x, "at the right edge")
	var cases: Array = []
	for name_of: String in intervals:
		cases.append([name_of, intervals[name_of], strava["not sent"]])
	for name_of: String in strava:
		cases.append([name_of, intervals.asks, strava[name_of]])
	for one: Array in cases:
		await _say(stage, [one[1], one[2]])
		equal(_rects(stage), rects, str(one[0]) + ": the rows stand")
		equal(_elsewhere(stage), elsewhere, str(one[0]) + ": nothing else moves")
		for at in 2:
			var row: Dictionary = one[1 + at]
			var parts := _parts(_rows(stage)[at])
			equal([parts[0].text, parts[1].text], [row.name, row.state_text], str(one[0]))
			check(parts[1].get_line_count() <= 2, str(one[0]) + ": two lines at most")
			var action: Control = parts[2]
			var words: Variant = row.offer.label if row.offer != null else row.link_text
			equal((action as Button).text if action is Button else null, words, str(one[0]) + ": what can be done")
	# A reason longer than any of the core's examples takes two lines, in a row as high.
	var long: Dictionary = strava.refused.duplicate(true)
	long.state_text = "Refused: the file is not a ride that can be read"
	await _say(stage, [intervals.asks, long])
	equal(_rects(stage), rects, "a long reason: the rows stand")
	# Without its FIT file the ride offers it above the rows, which so stand lower;
	# the row itself keeps "Done".
	var local := StravaStates.local("no file")
	await _say(stage, [intervals.asks, strava["not sent"]], local)
	var across := func(all: Array) -> Array: return all.map(func(row: Array) -> Array:
		return row.map(func(one: Rect2) -> Array: return [one.position.x, one.size]))
	equal(across.call(_rects(stage)), across.call(rects), "local: the columns stand")
	equal(_parts(_rows(stage)[2])[1].text, local.state_text, "local: said")
	equal((_action(stage, 2) as Button).text, "Done", "local: Done")


func test_an_offer_is_sent_and_a_page_is_opened() -> void:
	var intervals := StravaStates.intervals_cases()
	var strava := StravaStates.strava_cases()
	var stage := await _saved([intervals.asks, strava["not sent"]])
	stage.fixture.sent.clear()
	(_action(stage, 0) as Button).pressed.emit()
	(_action(stage, 1) as Button).pressed.emit()
	await stage.frames(3)
	equal(stage.fixture.sent, [intervals.asks.offer.command, strava["not sent"].offer.command],
		"the offers' commands")
	await _say(stage, [intervals.there, strava.sent])
	(_action(stage, 0) as Button).pressed.emit()
	(_action(stage, 1) as Button).pressed.emit()
	equal(_opened, [intervals.there.link_url, strava.sent.link_url], "the pages")
	await _say(stage, [intervals.there, strava["no link"]])
	stage.fixture.sent.clear()
	check(stage.press("Prepare…"), "without a link")
	await stage.frames(8)
	equal(stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has("prepare_strava_post")),
		[strava["no link"].offer.command], "the offer")
	check(stage.shell.popover != null and stage.texts().contains("Ready for Strava"), "the pop-up as it was")


func test_a_service_without_a_row_is_absent() -> void:
	var id := _ride_id()
	var stage := await _saved([StravaStates.strava_cases()["not sent"]])
	equal(_rows(stage).size(), 2, "one service")
	var low := _rects(stage)
	await _say(stage, [])
	equal(_rows(stage).size(), 1, "none")
	equal((_action(stage, 0) as Button).text, "Done", "Done is there")
	equal(_rects(stage)[0][2].position.x, low[1][2].position.x, "in its column")


func test_no_question_and_nothing_of_the_old_line() -> void:
	var stage := await _saved([StravaStates.strava_cases()["not sent"]])
	for words: String in ["Publish to Strava?", "Do not publish", "Open in intervals.icu", "Saved on this computer",
			"Keep it here", "Send this ride to intervals.icu?"]:
		check(not stage.texts().contains(words), "no " + words)


func test_a_missing_fit_file_is_offered_above_the_rows() -> void:
	var local := StravaStates.local("no file")
	var stage := await _saved([], local)
	var button := stage.find_text(local.offer.label)
	check(button != null and button.get_global_rect().end.y <= _rows(stage)[0].get_global_rect().position.y,
		"above the rows")
	stage.fixture.sent.clear()
	(button as Button).pressed.emit()
	await stage.frames(4)
	equal(stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has("make_fit_file")),
		[{"make_fit_file": {"id": _ride_id()}}], "made")


func test_done_leaves_and_the_keyboard_walks_the_rows() -> void:
	var id := _ride_id()
	var stage := await _saved([StravaStates.intervals_cases().asks, StravaStates.strava_cases()["not sent"]])
	var done := _action(stage, 2)
	equal(stage.gui_get_focus_owner(), done, "Done has the keyboard")
	for at: int in [1, 0]:
		var event := InputEventKey.new()
		event.keycode = KEY_TAB
		event.physical_keycode = KEY_TAB
		event.shift_pressed = true
		event.pressed = true
		stage.push_input(event, true)
		await stage.frames(3)
		equal(stage.gui_get_focus_owner(), _action(stage, at), "back to row %d" % at)
		check(_action(stage, at).has_focus(true), "with its ring")
	# A row whose offer is gone keeps the keyboard with it.
	await _say(stage, [StravaStates.intervals_cases().there, StravaStates.strava_cases()["not sent"]])
	equal(stage.gui_get_focus_owner(), _action(stage, 0), "on the row's page")
	(_action(stage, 2) as Button).pressed.emit()
	await stage.frames(8)
	equal(stage.shell.screen_name, "home", "Done leaves")


func test_escape_leaves_as_before() -> void:
	var stage := await _saved([])
	stage.key(KEY_ESCAPE)
	await stage.frames(8)
	equal(stage.shell.screen_name, "home", "left")


func test_the_rows_are_held_at_the_foot_where_the_page_goes_on() -> void:
	var id := _ride_id()
	var stage := await _saved([StravaStates.intervals_cases().asks, StravaStates.strava_cases()["not sent"]],
		null, Vector2i(1280, 720), "dark", "after_test")
	var page := stage.shell.find_child("Summary", true, false) as ScrollContainer
	check(page.get_v_scroll_bar().visible, "the page goes on")
	var room := page.get_global_rect()
	for row: Control in _rows(stage):
		check(room.encloses(row.get_global_rect()), "in sight: %s" % row.name)
	equal(_rows(stage)[2].get_global_rect().end.y, room.end.y - StickyFoot.CLEAR, "at the foot")


func test_nothing_is_cut_in_either_theme_at_any_size() -> void:
	var id := _ride_id()
	for theme: String in ["dark", "light"]:
		for zoom: int in [80, 100, 150]:
			var stage := await _saved([StravaStates.intervals_cases()["key refused"],
				StravaStates.strava_cases().subscription], null, Vector2i(1280, 720), theme)
			stage.set_zoom(zoom / 100.0)
			await stage.frames(10)
			var page := (stage.shell.find_child("Summary", true, false) as Control).get_global_rect()
			for row: Control in _rows(stage):
				for one: Control in _parts(row):
					check(one.size.x + 0.5 >= one.get_combined_minimum_size().x, "%s %d: width" % [theme, zoom])
					check(one.get_global_rect().end.x <= page.end.x, "%s %d: in the page" % [theme, zoom])
					if one is Label:
						var words := one as Label
						check(words.get_line_count() <= 2 and words.get_visible_line_count() == words.get_line_count(),
							"%s %d: whole, %s" % [theme, zoom, words.text])


func _past_ride(stage: Stage) -> void:
	stage.shell.go("calendar")
	await stage.frames(4)
	for card in stage.shell.find_children("*", "BaseButton", true, false):
		var session := card as SessionCard
		if session and session.card.get("ride") != null:
			session.pressed.emit()
			break
	await stage.frames(6)


func test_the_pop_up_of_a_ride_has_the_two_rows() -> void:
	_opened = []
	var stage := await open(Vector2i(1280, 720))
	stage.shell.open_outside = func(what: String) -> void: _opened.append(what)
	await _past_ride(stage)
	var review: Dictionary = stage.fixture.object_of("review").duplicate(true)
	review.open.services = [StravaStates.intervals_cases().asks, StravaStates.strava_cases()["not sent"]]
	review.open.annotation_text = "Kept here"
	stage.fixture.set_area("review", review)
	await stage.frames(10)
	var rows := _rows(stage)
	equal(rows.size(), 2, "no third row")
	var coach := stage.find_text("Ask the coach about this ride")
	check(coach != null and coach.get_global_rect().position.y > rows[1].get_global_rect().end.y, "the coach under them")
	equal(coach.get_global_rect().position.x, rows[0].get_global_rect().position.x, "aligned")
	equal(_parts(rows[0])[2].get_global_rect().size, ServiceRows.ACTION, "as large as in a summary")
	check(stage.texts().contains("Kept here"), "what was said of it")
	check(stage.find_text("Open in intervals.icu") == null and not stage.texts().contains("Published to Strava"),
		"nothing of the old")
	stage.fixture.sent.clear()
	(_parts(rows[1])[2] as Button).pressed.emit()
	await stage.frames(3)
	equal(stage.fixture.sent, [StravaStates.strava_cases()["not sent"].offer.command], "sent from here")
	review.open.services = [StravaStates.intervals_cases().there]
	stage.fixture.set_area("review", review)
	await stage.frames(10)
	(_parts(_rows(stage)[0])[2] as Button).pressed.emit()
	equal(_opened, ["https://intervals.icu/activities/i99"], "the page")
