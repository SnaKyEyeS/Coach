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
	var age: float = road._me().age
	await _stage.frames(10)
	RaceStates.edit_live(_replay, func(live: Dictionary) -> void:
		live.heart_rate = 131)
	await _stage.frames(3)
	check(road._me().age > age, "a new reading of the ride alone tells no field")


func test_names_only_over_the_followed_wheel_and_an_attacker() -> void:
	await _race(8000)
	var tags := _layout().race_tags
	var wheel: Dictionary = _stage.core.object("live_ride").ride.race.wheel
	var names := tags.wanted.map(func(t: RaceTags.Tag) -> String: return t.id)
	var attackers: Array = _stage.core.object("ride_race").race.events.filter(
		func(e: Dictionary) -> bool: return e.kind == "attack").map(func(e: Dictionary) -> String: return e.rider_id)
	check(names.has(wheel.rider_id) and names.all(func(id: String) -> bool:
		return id == wheel.rider_id or id in attackers), "the wheel and attackers only: %s" % [names])
	_field([[wheel.rider_id, 2.0, 0.0]])
	await _stage.frames(3)
	var boxes := tags.boxes()
	check(boxes.has(wheel.rider_id), "his name is shown: %s" % boxes)
	if boxes.has(wheel.rider_id):
		var box: Rect2 = boxes[wheel.rider_id]
		var head: Vector2 = _road().head_point(wheel.rider_id)
		check(absf(box.get_center().x - head.x) < 1.0 and box.end.y < head.y, "over his head: %s %s" % [box, head])
	_field([[wheel.rider_id, 80.0, 0.0]])
	await _stage.frames(3)
	equal(tags.boxes().has(wheel.rider_id), false, "off the picture, not named")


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
	equal([box.change_text, box.news_text], ["", ""], "no change and no news")
	equal(_layout().race_tags.wanted.size(), 0, "nobody attacks yet")
	RaceStates.edit_live(_replay, func(live: Dictionary) -> void:
		live.progress = "riding"
		live.race.change = {"from_rank": 9, "from_rank_text": "9th", "is_gain": true, "age_s": 2.0})
	await _stage.frames(5)
	var race: Dictionary = _stage.core.object("live_ride").ride.race
	equal([box.rank_text, box.count_text], [race.rank_text, race.rider_count_text], "under way, his place")
	check(not box.change_text.is_empty() and not box.news_text.is_empty(), "and what happens")


func test_no_power_to_hold_while_the_core_tells_none() -> void:
	await _race()
	RaceStates.edit_live(_replay, func(live: Dictionary) -> void:
		live.race.wheel.hold_power_w = null)
	await _stage.frames(5)
	equal([_layout().power.target, _layout().power.adherence], ["", ""], "nothing to hold")


func test_twenty_riders_are_all_drawn_and_no_two_dots_alike() -> void:
	await _race(3500, func(replay: ReplayCore) -> void: RaceStates.ride_riders(replay, 20))
	equal(_road()._field.riders.size(), 21, "everybody")
	var seen := {}
	for index in 21:
		var jersey := Jersey.of(index)
		var key := "%s %s" % [jersey.main.to_html(), jersey.accent.to_html()]
		check(not seen.has(key), "rider %d is dotted like rider %s" % [index, seen.get(key)])
		seen[key] = index
