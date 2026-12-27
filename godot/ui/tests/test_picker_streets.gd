extends TestCase
## The streets in the picker of routes: the chosen one's map lies over them, the
## core's one map goes back to the page however the picker closes, and no words
## on a map lie on one another.

const KWAREMONT := "gpx-kwaremont"
const PATERBERG := "gpx-paterberg"


## The page before a free ride on `route_id`, with the picker open over it.
func _open(route_id: String, window := Vector2i(1440, 900)) -> Stage:
	var stage := await open(window)
	stage.fixture._choose("free")
	stage.shell.go("start")
	await stage.frames(4)
	stage.fixture._choose_route(null, route_id)
	await _rest(stage)
	stage.fixture.sent.clear()
	for button: Button in stage.shell.screen.find_children("*", "Button", true, false):
		if button.get_meta("focus_key", "") == "route":
			button.pressed.emit()
	await stage.frames(8)
	return stage


func _rest(stage: Stage) -> void:
	await get_tree().create_timer(StreetMap.RESTED + 0.2).timeout
	await stage.frames(6)


func _picker(stage: Stage) -> RoutePicker:
	return stage.shell.popover.find_children("*", "VBoxContainer", true, false).filter(
		func(n: Node) -> bool: return n is RoutePicker)[0]


func _streets(under: Node) -> StreetMap:
	return under.find_child("Map", true, false) as StreetMap


func _asked(stage: Stage) -> Array:
	return stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has("open_route_map")) \
		.map(func(c: Dictionary) -> String: return c.open_route_map.route_id)


## Whether the map is up with its tiles' ground, and of which route.
func _shown(map: StreetMap) -> String:
	var sheet := map.get("_sheet") as StreetMap.Sheet
	return sheet.map.route_id if sheet.visible else ""


func _page_has_its_own(stage: Stage, route_id: String, how: String) -> void:
	await _rest(stage)
	check(stage.shell.popover == null, how + ": closed")
	check(not StreetMap.is_held(stage.core), how + ": handed back")
	var page := _streets(stage.shell.screen)
	equal(_shown(page), route_id, how + ": the page shows its own")
	equal(int(stage.fixture.object_of("route_map").map.width_px), roundi(page.size.x), how + ": in its size")


func test_the_picker_shows_the_streets_of_an_imported_route() -> void:
	var stage := await _open(PATERBERG)
	await _rest(stage)
	var map := _streets(_picker(stage))
	check(map != null, "over the streets")
	equal(_shown(map), PATERBERG, "the chosen one")
	equal(_asked(stage), [PATERBERG], "asked once")
	equal(int(stage.fixture.object_of("route_map").map.width_px), roundi(map.size.x), "in its size")
	equal(str((map.get("_sheet") as StreetMap.Sheet).map.attribution_text), "© OpenStreetMap contributors",
		"with whose they are")
	check(map.size.y >= RoutePicker.STREETS, "tall enough to show them: %d" % map.size.y)
	equal(_shown(_streets(stage.shell.screen)), PATERBERG, "the page under it keeps its picture")


func test_a_map_is_asked_for_only_once_the_choice_has_rested() -> void:
	var stage := await _open("flat")
	_picker(stage).import_files(PackedStringArray(["/r/Muur.gpx"]))
	await stage.frames(8)
	_picker(stage).select("flat")
	await stage.frames(3)
	# On a slow machine the imported route has rested before it was left, and its map is there.
	var had := _asked(stage).has("gpx-Muur")
	(_picker(stage).find_children("*", "Button", true, false).filter(
		func(b: Button) -> bool: return b.get_meta("focus_key", "") == "choice flat")[0] as Button).grab_focus()
	var hurried := true
	for i in 3:
		var pressed := Time.get_ticks_msec()
		stage.key(KEY_DOWN)
		await stage.frames(3)
		# Three frames that took longer than the rest say nothing of a choice that did not rest.
		var in_time := Time.get_ticks_msec() - pressed < int(StreetMap.RESTED * 1000.0)
		hurried = hurried and in_time
		if in_time and not (had and i == 2):
			equal(_shown(_streets(_picker(stage))), "", "the bare line meanwhile")
		# The line, or on a slow machine the map of a choice that rested, which is drawn in its place.
		var line := _streets(_picker(stage)).find_child("Line", true, false) as RouteMap
		check(line.visible != (_shown(_streets(_picker(stage))) != ""), "the line or its map is there, not both")
	equal(_picker(stage).selected, "gpx-Muur", "three routes on")
	await _rest(stage)
	equal(_asked(stage).count("gpx-Muur"), 1, "the one it rested on, once")
	if hurried:
		equal(_asked(stage), ["gpx-Muur"], "and no other")
	equal(_shown(_streets(_picker(stage))), "gpx-Muur", "shown")


func test_another_route_s_map_is_never_under_the_line() -> void:
	var stage := await _open(PATERBERG)
	await _rest(stage)
	_picker(stage).select(KWAREMONT)
	await stage.frames(4)
	equal(_shown(_streets(_picker(stage))), "", "the line alone")
	_picker(stage).select(PATERBERG)
	await stage.frames(4)
	equal(_shown(_streets(_picker(stage))), PATERBERG, "what the core still has is shown at once")
	await _rest(stage)
	equal(_asked(stage), [PATERBERG], "and not asked for again")


func test_the_flat_road_and_a_world_have_no_street_map() -> void:
	var stage := await _open("flat")
	await _rest(stage)
	check(_streets(_picker(stage)) == null, "the flat road")
	equal(_asked(stage), [], "nothing asked")
	stage.shell.close_popover()
	stage.fixture._choose_route("hairpins", "main")
	await stage.frames(8)
	for button: Button in stage.shell.screen.find_children("*", "Button", true, false):
		if button.get_meta("focus_key", "") == "route":
			button.pressed.emit()
	await _rest(stage)
	check(_picker(stage).find_children("*", "Control", true, false).all(
		func(n: Node) -> bool: return not n is StreetMap), "a world's route")
	equal(_asked(stage), [], "nothing asked for it")


## Closes the picker over a page on the Paterberg after another route's map has
## been looked at.
func _close_by(how: String, act: Callable) -> void:
	var stage := await _open(PATERBERG)
	_picker(stage).select(KWAREMONT)
	await _rest(stage)
	equal(_shown(_streets(_picker(stage))), KWAREMONT, how + ": looked at")
	# What was asked until here depends on the machine: a slow one lets the first choice rest too.
	stage.fixture.sent.clear()
	# The page is made anew under it, and neither takes nor closes the map.
	stage.fixture._choose_power_source("trainer")
	await _rest(stage)
	equal(_asked(stage), [], how + ": the picker holds the map, and nobody asks again")
	equal(_shown(_streets(_picker(stage))), KWAREMONT, how + ": and keeps it")
	act.call(stage)
	await _page_has_its_own(stage, PATERBERG, how)
	close()


func test_cancel_escape_and_a_click_outside_hand_the_map_back() -> void:
	await _close_by("Cancel", func(stage: Stage) -> void: stage.press("Cancel"))
	await _close_by("Escape", func(stage: Stage) -> void: stage.key(KEY_ESCAPE))
	await _close_by("a click outside", func(stage: Stage) -> void: stage.click(Vector2(20, 450)))


func test_using_a_route_shows_it_on_the_page() -> void:
	for rested: bool in [true, false]:
		var stage := await _open(PATERBERG)
		_picker(stage).select(KWAREMONT)
		if rested:
			await _rest(stage)
		check(stage.press("Use this route"), "used")
		await _page_has_its_own(stage, KWAREMONT, "rested" if rested else "at once")
		close()


func test_removing_the_route_of_the_page_keeps_the_picker_s_map() -> void:
	var stage := await _open(PATERBERG)
	await _rest(stage)
	stage.fixture._remove_route(PATERBERG)
	await stage.frames(8)
	_picker(stage).select(KWAREMONT)
	await _rest(stage)
	equal(_shown(_streets(_picker(stage))), KWAREMONT, "the page, now flat, does not close it")
	stage.press("Cancel")
	await _rest(stage)
	check(not StreetMap.is_held(stage.core), "handed back")
	equal(stage.fixture.object_of("route_map").map, null, "and put away, the page having none")


func test_leaving_the_page_hands_the_map_back() -> void:
	var stage := await _open(PATERBERG)
	await _rest(stage)
	stage.shell.go("home")
	await stage.frames(8)
	check(not StreetMap.is_held(stage.core), "handed back")
	equal(stage.fixture.object_of("route_map").map, null, "put away")


## No two of the words share a place, and all are inside the control.
func _apart(labels: Array, size: Vector2, what: String) -> void:
	for i in labels.size():
		var box: Rect2 = labels[i].box
		check(Rect2(Vector2.ZERO, size).encloses(box), "%s: %s inside" % [what, labels[i].words])
		for j in i:
			check(not box.intersects(labels[j].box), "%s: %s on %s" % [what, labels[i].words, labels[j].words])


func _words(labels: Array) -> Array:
	return labels.map(func(label: Dictionary) -> String: return label.words)


func test_a_text_takes_another_place_or_is_left_out() -> void:
	var here := {"words": "a", "box": Rect2(10, 10, 20, 10)}
	var beside := {"words": "b", "box": Rect2(40, 10, 20, 10)}
	var within := Rect2(0, 0, 100, 100)
	var none: Array[Rect2] = []
	equal(RouteMap.clear_of([[here], [here, beside], [here, beside]], none, within), [here, beside] as Array[Dictionary],
		"the second moves, the third has nowhere")
	var taken: Array[Rect2] = [here.box]
	equal(RouteMap.clear_of([[here]], taken, within), [] as Array[Dictionary], "not on what is taken")
	equal(RouteMap.clear_of([[beside]], none, Rect2(0, 0, 50, 100)), [] as Array[Dictionary], "not outside")


func test_a_place_at_the_start_gives_way_on_a_bare_map() -> void:
	var stage := await open()
	for ends: RouteMap.Ends in [RouteMap.Ends.LOOP, RouteMap.Ends.ONE_WAY]:
		# A road that ends where it starts, with a place named there: at the top of
		# the map, where an end's word goes under its point, and at the foot.
		for high: float in [1.0, 0.0]:
			var map := RouteMap.new([[0.0, high], [1.0, high], [1.0, 1.0 - high], [0.0, high]])
			map.ends = ends
			var places: Array[CoreTypes.Landmark] = [CoreTypes.Landmark.new(
				{"name": "Moskesstraat Climb", "at_m": 0.0, "x": 0.0, "y": high})]
			map.landmarks = places
			stage.add_child(map)
			map.size = Vector2(420, 260)
			var labels := map.labels()
			var at_ends: Array = ["Start and finish"] if ends == RouteMap.Ends.LOOP else ["Start", "Finish"]
			var what := "bare %d %d" % [ends, int(high)]
			equal(_words(labels).slice(0, at_ends.size()), at_ends, what + ": the ends are said")
			_apart(labels, map.size, what)
			var start: Vector2 = map.placed()[0]
			equal(labels[0].foot.y, start.y + map.line + 17.0 if high > 0.0 else start.y - map.line - 9.0,
				what + ": the first end keeps its place")
			map.queue_free()


func test_a_place_at_the_start_gives_way_over_the_streets() -> void:
	var stage := await open()
	for ends: RouteMap.Ends in [RouteMap.Ends.LOOP, RouteMap.Ends.ONE_WAY]:
		for width: float in [420.0, 130.0]:
			var sheet := StreetMap.Sheet.new()
			sheet.ends = ends
			sheet.map = CoreTypes.MappedRoute.new({"route_id": "r", "name": "r", "width_px": int(width), "height_px": 260,
				"line": [[0.5, 0.5], [0.8, 0.3], [0.5, 0.5]],
				"landmarks": [{"name": "Moskesstraat Climb", "left": 0.5, "top": 0.5},
					{"name": "Moskesstraat", "left": 0.5, "top": 0.5}],
				"tiles": [], "scale_share": 0.2, "scale_text": "2 km", "is_loading": false,
				"attribution_text": "© OpenStreetMap contributors", "report_url": null, "problem_text": null})
			stage.add_child(sheet)
			sheet.size = Vector2(width, 260)
			var labels := sheet.labels()
			var what := "streets %d at %d" % [ends, width]
			equal(labels[0].words, "Start and finish" if ends == RouteMap.Ends.LOOP else "Start", what)
			if ends == RouteMap.Ends.ONE_WAY:
				equal(labels[1].words, "Finish", what + ": both ends are said")
			if width > 200.0:
				equal(labels[0].foot, Vector2(width / 2.0 + 8.0, 146.0), what + ": the first end keeps its place")
			_apart(labels, sheet.size, what)
			sheet.queue_free()
