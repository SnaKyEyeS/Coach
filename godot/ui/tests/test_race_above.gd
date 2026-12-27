extends TestCase
## A race without a world, seen from above, on the recorded ride of a race on the
## flat road (`recorded/race_ride.jsonl`); the box before the start.

const RideScreen := preload("res://ui/screens/ride/ride_screen.gd")
const Layout := preload("res://ui/screens/ride/b2/layout.gd")
const RideLayout := preload("res://ui/screens/ride/ride_layout.gd")
const RaceAbove := preload("res://ui/screens/ride/race_above.gd")
const RaceTags := preload("res://ui/screens/ride/b2/race_tags.gd")
const Jersey := preload("res://ui/components/jersey.gd")

var _replay: ReplayCore


func _race(at_ms := 3500, change := Callable()) -> void:
	close()
	_replay = ReplayCore.new("race_ride", at_ms)
	if change.is_valid():
		change.call(_replay)
	_stage = Stage.new(Vector2i(1920, 1080), "mockup", "ready", "dark", _replay)
	add_child(_stage)
	await _stage.frames(8)


func _layout() -> Layout:
	return (_stage.shell.screen as RideScreen).layout as Layout


func _road() -> RaceAbove:
	return _layout().world as RaceAbove


## A field of the rider and these, each {id, along (metres ahead of him), aside},
## standing still.
func _field(others: Array) -> void:
	var list := [{"id": "me", "along_m": 500.0, "aside_m": 0.5, "speed_mps": 0.0, "power_w": 0, "rank": 1}]
	for other: Array in others:
		var one := {"id": other[0], "along_m": 500.0 + other[1], "aside_m": other[2], "speed_mps": 0.0,
			"power_w": 0, "rank": 2}
		if other.size() > 3:
			one.gap_text = other[3]
		list.append(one)
	# He is new to it, so that he stands where told at once.
	_road().set_riders([])
	_road().set_riders(list)


func test_a_race_without_a_world_is_the_same_screen_with_the_road_from_above() -> void:
	await _race()
	var layout := _layout()
	check(layout != null and _road() != null, "the arrangement over a world, with the road behind it")
	check(layout.race_box.visible and not layout.rail.visible, "the race's box")
	check(layout.road_graph.visible, "the road's graph")
	equal(_road().get_index(), 0, "the road behind everything")
	equal(_road().size, layout.size, "the whole screen")
	check(_stage.shell.world == null, "no world is built")
	equal(_road()._field.riders.size(), 12, "everybody")


func test_a_rider_stands_where_the_core_says_along_and_across() -> void:
	await _race()
	_field([["b1", 6.0, -1.0], ["b2", -3.0, 1.5]])
	var road := _road()
	var mine: Vector2 = road.nose("me")
	equal(mine, Vector2(960.0 + 0.5 * RaceAbove.ACROSS, RaceAbove.MINE_Y), "himself")
	equal(road.nose("b1"), Vector2(960.0 - RaceAbove.ACROSS, RaceAbove.MINE_Y - 6.0 * RaceAbove.ALONG),
		"six metres ahead, left")
	equal(road.nose("b2"), Vector2(960.0 + 1.5 * RaceAbove.ACROSS, RaceAbove.MINE_Y + 3.0 * RaceAbove.ALONG),
		"three behind, right")


func test_his_mark_stays_while_the_others_and_the_road_move() -> void:
	await _race()
	var road := _road()
	var list := [{"id": "me", "along_m": 100.0, "aside_m": 0.0, "speed_mps": 10.0},
		{"id": "b1", "along_m": 105.0, "aside_m": 0.0, "speed_mps": 12.0}]
	road.set_riders([])
	road.set_riders(list)
	var mine: Vector2 = road.nose("me")
	var before: Vector2 = road.nose("b1")
	var along: float = road._me().along
	await _stage.frames(20)
	check(road._me().along > along, "he has moved on between two tellings")
	equal(road.nose("me"), mine, "and stays at his height")
	check(road.nose("b1").y < before.y, "the faster one gains: %s from %s" % [road.nose("b1"), before])


func test_the_same_field_told_again_does_not_hold_the_riders_back() -> void:
	await _race()
	var road := _road()
	var list := [{"id": "me", "along_m": 100.0, "aside_m": 0.0, "speed_mps": 10.0}]
	road.set_riders([])
	road.set_riders(list)
	await _stage.frames(10)
	var age: float = road._me().age
	check(age > 0.0, "he glides on")
	# Told to the road itself: the layout would not tell it again.
	road.set_riders(list.duplicate(true))
	equal(road._me().age, age, "the same telling is not a new one")


func test_a_name_stands_over_the_head_the_road_shows() -> void:
	await _race(8000)
	var tags := _layout().race_tags
	var named: Array = _stage.core.object("live_ride").ride.race.name_tags
	equal(tags.wanted.map(func(t: RaceTags.Tag) -> String: return t.id),
		named.map(func(t: Dictionary) -> String: return t.rider_id), "those the core names")
	check(not named.is_empty(), "the recording names somebody here")
	var id: String = named[0].rider_id
	_field([[id, 2.0, 0.0]])
	await _stage.frames(3)
	var boxes := tags.boxes()
	check(boxes.has(id), "his name is shown: %s" % boxes)
	if boxes.has(id):
		var box: Rect2 = boxes[id]
		var head: Vector2 = _road().head_point(id)
		check(absf(box.get_center().x - head.x) < 1.0 and box.end.y < head.y, "over his head: %s %s" % [box, head])
	_field([[id, 80.0, 0.0]])
	await _stage.frames(3)
	equal(tags.boxes().has(id), false, "off the picture, not named")


## The recorded race is of 5 km: the lines lie across the road where they are
## from him.
func test_the_finish_and_the_last_kilometre_are_lines_across_the_road() -> void:
	await _race()
	var road := _road()
	for case: Array in [["finish", 5000.0], ["flamme_rouge", 4000.0]]:
		road.set_riders([])
		road.set_riders([{"id": "me", "along_m": case[1] - 6.0, "aside_m": 0.0, "speed_mps": 0.0}])
		equal(road.line_y(case[0]), RaceAbove.MINE_Y - 6.0 * RaceAbove.ALONG, "six metres ahead: " + case[0])
	road.set_gantries([{"kind": "finish", "at_m": 900.0}])
	equal(road.line_y("flamme_rouge"), null, "none in a short race")


func test_the_lead_car_is_on_the_road_where_the_core_says() -> void:
	await _race()
	_field([["b1", 2.0, -1.0]])
	var road := _road()
	equal(road.car_rect(), null, "none told")
	road.apply({"race": {"car": {"rear_m": 506.0, "aside_m": 0.0, "length_m": 4.7, "speed_mps": 0.0}}})
	var car: Rect2 = road.car_rect()
	check(absf(car.end.y - (RaceAbove.MINE_Y - 6.0 * RaceAbove.ALONG)) < 0.01, "its rear six metres ahead")
	check(absf(car.size.y - (4.7 * RaceAbove.ALONG)) < 0.01, "as long as told")
	check(absf(car.get_center().x - (960.0)) < 0.01, "in the middle")
	road.apply({"race": {"car": null}})
	equal(road.car_rect(), null, "gone")


func test_those_ahead_of_the_picture_are_told_of_at_its_head() -> void:
	await _race()
	_field([["b1", 60.0, 0.0], ["b2", 40.0, 0.0, "40 m"], ["b3", 5.0, 0.0], ["b4", -40.0, 0.0]])
	equal(_road().ahead_of_picture(), ["b2", "b1"] as Array[String], "the nearest first, none behind")


func test_a_ride_without_a_world_that_is_no_race_is_the_plain_screen() -> void:
	close()
	_stage = Stage.new(Vector2i(1920, 1080), "mockup", "ready", "dark", ReplayCore.new("ride"))
	add_child(_stage)
	await _stage.frames(8)
	var setup: Dictionary = _stage.core.object("ride_setup").duplicate(true)
	setup.ride.world = null
	(_stage.core.backend as ReplayCore).set_area("ride_setup", setup)
	await _stage.frames(8)
	var layout: Control = (_stage.shell.screen as RideScreen).layout
	check(layout is RideLayout, "the plain arrangement")
	equal(layout.find_children("RoadAbove", "", true, false).size(), 0, "no road from above")


func test_a_ride_first_said_to_be_a_race_later_turns_to_the_road() -> void:
	await _race(3500, func(replay: ReplayCore) -> void:
		RaceStates.edit_live(replay, func(live: Dictionary) -> void:
			live.race = null)
		replay.set_area("ride_race", {"race": null}))
	check((_stage.shell.screen as RideScreen).layout is RideLayout, "plain while nothing says race")
	var fresh := ReplayCore.new("race_ride", 3500)
	_replay.set_area("ride_race", fresh.state("ride_race").ride_race)
	_replay.set_area("live_ride", fresh.state("live_ride").live_ride)
	fresh.free()
	await _stage.frames(8)
	check(_road() != null, "from above")


func test_before_the_start_the_field_is_counted_and_nothing_has_happened() -> void:
	await _race(3500, RaceStates.lined_up)
	var box := _layout().race_box
	equal([box.rank_text, box.count_text], ["12", "riders"], "how many, not a place")
	equal([box.change_text, box.news_name], ["", ""], "no change and no news")
	equal(_layout().race_tags.wanted.size(), 0, "nobody attacks yet")
	RaceStates.edit_live(_replay, func(live: Dictionary) -> void:
		live.progress = "riding"
		live.race.standing_number_text = live.race.rank_text
		live.race.standing_word_text = live.race.rider_count_text)
	await _stage.frames(5)
	var race: Dictionary = _stage.core.object("live_ride").ride.race
	equal([box.rank_text, box.count_text], [race.rank_text, race.rider_count_text], "under way, his place")


func test_no_power_to_hold_while_the_core_tells_none() -> void:
	await _race(3500, RaceStates.holding)
	check(not _layout().power.target.is_empty(), "a power to hold while the core tells one")
	RaceStates.edit_live(_replay, func(live: Dictionary) -> void:
		live.race.wheel.hold_power_w = null)
	await _stage.frames(5)
	equal([_layout().power.target, _layout().power.adherence], ["", ""], "nothing to hold")


func test_twenty_riders_are_all_drawn_and_no_two_dots_alike() -> void:
	await _race(3500, func(replay: ReplayCore) -> void: RaceStates.ride_riders(replay, 20))
	equal(_road()._field.riders.size(), 21, "everybody")
	var road := _road()
	var on_picture := road._field.riders.keys().filter(func(id: String) -> bool: return road.is_seen(id))
	equal(on_picture.size() + road.ahead_of_picture().size() + road.behind_picture().size(), 21,
		"each is on the picture or told of at its head or foot")
	var seen := {}
	for index in 21:
		var jersey := Jersey.of(index)
		var key := "%s %s" % [jersey.main.to_html(), jersey.accent.to_html()]
		check(not seen.has(key), "rider %d is dotted like rider %s" % [index, seen.get(key)])
		seen[key] = index


func test_the_road_is_drawn_as_wide_as_the_race_is_ridden_on() -> void:
	await _race()
	var road := _road()
	equal(road.half_road(), 3.0 * RaceAbove.ACROSS, "the recorded race is on 6 m")
	var field: Dictionary = _stage.core.object("race_field").duplicate(true)
	field.road_width_m = 4.0
	_replay.set_area("race_field", field)
	await _stage.frames(5)
	equal(road.half_road(), 2.0 * RaceAbove.ACROSS, "what the core says")
	_field([["b1", 3.0, 9.0]])
	check(is_equal_approx(road.nose("b1").x, 960.0 + (2.0 - RaceAbove.EDGE_M) * RaceAbove.ACROSS),
		"nobody off the road: %s" % road.nose("b1"))


func test_those_behind_the_picture_are_told_of_at_its_foot() -> void:
	await _race()
	_field([["b1", -20.0, 0.0, "18 m"], ["b2", -9.0, 0.0, "7.3 m"], ["b3", -4.0, 0.0, "2.3 m"],
		["b4", 60.0, 0.0, "58 m"]])
	var road := _road()
	equal(road.behind_picture(), ["b2", "b1"] as Array[String], "the nearest first")
	equal(road.gap_text(road.behind_picture()[0]), "7.3 m", "and how far, in the core's words")
	check(road.is_seen("b3") and not road.is_seen("b2"), "one is on the picture or told of, never both")


func test_every_rider_told_by_the_core_has_his_gap() -> void:
	await _race()
	var road := _road()
	for rider: Dictionary in _stage.core.object("race_field").riders:
		equal(road.gap_text(rider.id), "" if rider.gap_text == null else str(rider.gap_text), rider.id)


## Before the start the riders stand around him: the words are a line at the
## foot, where the road's graph is once he rides, below everybody, and no box.
func test_a_race_is_started_from_a_line_at_the_foot() -> void:
	for window: Vector2i in [Vector2i(1920, 1080), Vector2i(1440, 900)]:
		close()
		_replay = ReplayCore.new("race_ride", 0)
		RaceStates.lined_up(_replay)
		_stage = Stage.new(window, "mockup", "ready", "dark", _replay)
		add_child(_stage)
		await _stage.frames(8)
		var lines := _stage.shell.find_children("StartLine", "PanelContainer", true, false)
		equal(lines.size(), 1, "the line")
		equal(_stage.shell.find_children("*", "PanelContainer", true, false).filter(
			func(panel: Node) -> bool: return (panel as PanelContainer).theme_type_variation == "Modal").size(), 0,
			"no box")
		for said: String in ["Start pedalling", "The race starts with your first strokes.", "Start now", "End ride"]:
			check(_stage.texts().contains(said), said)
		if lines.is_empty():
			continue
		for button: Button in lines[0].find_children("*", "Button", true, false):
			equal(button.get_theme_color("font_color"), Tokens.ride("ink"), "light on the dark line: " + button.text)
		var line := (lines[0] as Control).get_global_rect()
		var layout := _layout()
		var k := layout.size.x / 1920.0
		check(line.size.y <= 56.0, "slim: %s" % line)
		check(not layout.road_graph.visible, "the graph is not drawn under it")
		check(line.end.y >= window.y - 12.0, "at the very foot: %s" % line)
		# A whole grid of 21 behind the rider or around him: no bicycle on the
		# picture and no telling of those off it reaches the line.
		var lowest := layout.size.y - RaceAbove.BOTTOM * k + RaceAbove.BIKE_M * RaceAbove.ALONG * k
		var told := layout.size.y - RaceAbove.FOOT * k + 7.0 * k
		check(line.position.y >= maxf(lowest, told), "below the riders: %s, %d and %d" % [line, lowest, told])
		for piece: Control in [layout.power, layout.vitals, layout.race_box]:
			check(not line.intersects(piece.get_global_rect()), "clear of %s: %s" % [piece.name, line])
	_stage.press("End ride")
	await _stage.frames(3)
	check(_stage.texts().contains("End the ride?"), "the way out asks as ever: " + _stage.texts())
	_stage.press("Keep riding")
	RaceStates.edit_live(_replay, func(live: Dictionary) -> void:
		live.progress = "riding")
	await _stage.frames(5)
	check(_layout().road_graph.visible, "the graph once he rides")
