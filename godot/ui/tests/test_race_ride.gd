extends TestCase
## The ride screen of a race over a world, on what a real host said during one
## (`recorded/race_ride.jsonl`, `race_finish.jsonl`), which was on the flat road:
## it is put in a world here, and states no recording holds are made from it.

const RideScreen := preload("res://ui/screens/ride/ride_screen.gd")
const Layout := preload("res://ui/screens/ride/b2/layout.gd")
const Rail := preload("res://ui/screens/ride/b2/rail.gd")
const PowerCard := preload("res://ui/screens/ride/b2/power_card.gd")
const VitalsCard := preload("res://ui/screens/ride/b2/vitals_card.gd")
const RoadGraph := preload("res://ui/screens/ride/b2/road_graph.gd")
const RaceBox := preload("res://ui/screens/ride/b2/race_box.gd")
const RaceTags := preload("res://ui/screens/ride/b2/race_tags.gd")
const RaceFeed := preload("res://ui/screens/ride/race_feed.gd")

var _replay: ReplayCore


## A world's view as far as a race asks it: what it was told, and heads where
## the test puts them.
class View extends Control:
	var race_camera := Vector2.ZERO
	var paused := false
	var expected := 0
	var told: Array = []
	var motion: Array = []
	var heads := {}
	var gap := Rect2()

	func expect_riders() -> void:
		expected += 1

	func set_riders(list: Array) -> void:
		told = list

	func head_point(id: String) -> Dictionary:
		return {"point": heads.get(id, Vector2.ZERO), "visible": heads.has(id), "distance": 5.0}

	func set_motion(speed: float, cadence := -1.0, grade := NAN, distance := NAN) -> void:
		motion = [speed, cadence, grade, distance]

	func set_free_rect(_rect: Rect2) -> void:
		pass

	func set_gap(rect: Rect2) -> void:
		gap = rect

	func pause() -> void:
		paused = true

	func resume() -> void:
		paused = false


func _race(scene := "race_ride", at_ms := -1, change := Callable()) -> Stage:
	close()
	_replay = ReplayCore.new(scene, at_ms)
	RaceStates.in_world(_replay)
	if change.is_valid():
		change.call(_replay)
	_stage = Stage.new(Vector2i(1920, 1080), "mockup", "ready", "dark", _replay)
	add_child(_stage)
	await _stage.frames(8)
	return _stage


func _layout() -> Layout:
	return (_stage.shell.screen as RideScreen).layout as Layout


func _live() -> Dictionary:
	return _stage.core.object("live_ride").ride


func _edit(change: Callable) -> void:
	RaceStates.edit_live(_replay, change)
	await _stage.frames(5)


func _names(rows: Array) -> Array:
	return rows.map(func(row: RaceBox.Row) -> String: return row.name)


func test_the_race_stands_where_the_rail_did_in_the_core_s_words() -> void:
	await _race("race_ride", 3500)
	var layout := _layout()
	var box := layout.race_box
	var race: Dictionary = _live().race
	check(box.visible and not layout.rail.visible, "the race's box, not the rail")
	equal(box.position, Vector2(16, 16), "at the top left")
	equal([box.rank_text, box.count_text, box.lap_text], [race.rank_text, race.rider_count_text, race.lap_text],
		"place and lap")
	equal(box.left_value + " " + box.left_unit, race.left_text, "the distance to go")
	equal(_names(box.rows), race.groups.map(func(g: Dictionary) -> String: return g.name), "the groups")
	equal(box.news_text, race.news.text, "what just happened")
	check(box.news_is_attack, "an attack is boxed")


func test_the_power_that_holds_the_wheel_is_the_target_and_the_card_keeps_its_size() -> void:
	await _race("race_ride", 3500, RaceStates.holding)
	var card := _layout().power
	var race: Dictionary = _live().race
	equal([card.target_word, card.target], ["TO HOLD", str(int(race.wheel.hold_power_w))], "to hold")
	equal([card.adherence, card.adherence_colour], [race.shelter_text, "good"], "the shelter")
	equal(card.size, PowerCard.SIZE, "its size")
	equal(card.mark, float(_live().target_mark), "its mark on the zone bar, where the core places it")
	await _edit(func(live: Dictionary) -> void:
		live.race.wheel = null)
	equal([card.target, card.adherence], ["", ""], "nothing by himself")
	equal(card.size, PowerCard.SIZE, "its size still")


func test_distance_is_not_said_twice_and_the_time_is_under_the_road() -> void:
	await _race("race_ride", 3500)
	var layout := _layout()
	var live := _live()
	var units := layout.vitals.stats.map(func(s: Array) -> String: return s[1])
	equal(units, ["km/h", "m ↑", "%"], "speed, climbed and gradient")
	equal(layout.vitals.place, "", "no line of the place")
	var road := layout.road_graph
	equal([road.left_figure, road.left_word, road.right_figure], [live.elapsed.text, "elapsed", ""], "the time")
	equal(road.own_colour, Tokens.jersey(0), "the rider's own dot")


func test_a_dot_for_each_other_group_and_none_on_another() -> void:
	await _race("race_ride")
	var road := _layout().road_graph
	var groups: Array = _live().race.groups.filter(func(g: Dictionary) -> bool: return not g.has_me)
	equal(road.groups.size(), groups.size(), "the others")
	equal(road.group_dots().size(), groups.size(), "all on the lap")
	await _edit(func(live: Dictionary) -> void:
		var mine: Dictionary = live.race.groups.filter(func(g: Dictionary) -> bool: return g.has_me)[0]
		var ahead: Dictionary = mine.duplicate()
		ahead.merge({"has_me": false, "name": "3 riders", "size": 3, "at_m": mine.at_m + 1.0}, true)
		var third := ahead.duplicate()
		third.at_m = mine.at_m + 2.0
		live.race.groups = [third, ahead, mine])
	var lifts := road.group_dots().map(func(d: Dictionary) -> float: return d.lift)
	equal(lifts, [15.0, 30.0], "stacked on their stems over the rider's")


func test_five_groups_at_most_the_rider_s_among_them() -> void:
	await _race("race_ride")
	await _edit(func(live: Dictionary) -> void:
		var template: Dictionary = live.race.groups[0]
		var groups := []
		for i in 9:
			var group := template.duplicate()
			group.name = "g%d" % i
			group.has_me = i == 6
			group.gap_number_text = null if i == 6 else "%d s" % i
			groups.append(group)
		live.race.groups = groups)
	var rows := _layout().race_box.rows
	equal(_names(rows), ["g4", "g5", "g6", "g7", "g8"], "around him")
	equal([rows[2].is_me, rows[2].value], [true, ""], "his own without a gap")


func test_a_change_of_place_and_news_are_shown_a_while() -> void:
	await _race("race_ride")
	await _edit(func(live: Dictionary) -> void:
		live.race.change = {"from_rank": 9, "from_rank_text": "9th", "is_gain": true, "age_s": 2.0}
		live.race.news.age_s = 2.0)
	var box := _layout().race_box
	equal([box.change_text, box.change_is_gain], ["▲ %d" % (9 - int(_live().race.rank)), true], "gained")
	var tall := box.design_height()
	await _edit(func(live: Dictionary) -> void:
		live.race.change.age_s = 30.0
		live.race.news.age_s = 30.0)
	equal([box.change_text, box.news_text], ["", ""], "old by now")
	equal(box.design_height(), tall - 48.0, "and the box closes over it")
	equal(box.size.y, box.design_height(), "laid out anew")


## Gus is followed and attacked a few seconds ago; Jill's attack is old. The
## recording ends with no wheel beside him, so the state is made.
func _gus_followed_and_attacking() -> void:
	var told: Dictionary = _replay.state("ride_race").ride_race
	var now: float = _live().elapsed.s
	var attack := func(number: int, rider: String, name_of: String, at: float) -> Dictionary:
		return {"number": number, "rider_id": rider, "kind": "attack", "text": name_of + " attacks",
			"at": {"s": at, "text": ""}}
	told.race.events = [attack.call(0, "b10", "Jill", now - 100.0), attack.call(1, "b7", "Gus", now - 3.0)]
	_replay.set_area("ride_race", told)
	await _edit(func(live: Dictionary) -> void:
		live.race.wheel = {"rider_id": "b7", "name": "Gus", "gap_m": 0.8, "gap_text": "0.8 m",
			"hold_power_w": 160, "hold_power_text": "160 W to hold this wheel"})


func test_names_only_over_the_followed_wheel_and_an_attacker() -> void:
	await _race("race_ride")
	await _gus_followed_and_attacking()
	var tags := _layout().race_tags
	var live := _live()
	var wheel: Dictionary = live.race.wheel
	# Gus is followed, and attacked a few seconds ago; Jill's attack is old.
	equal(tags.wanted.map(func(t: RaceTags.Tag) -> Array: return [t.name, t.detail, t.is_attacking]),
		[[wheel.name, wheel.gap_text, true]], "one name, with the gap")
	await _edit(func(state: Dictionary) -> void:
		state.race.wheel.rider_id = "b4"
		state.race.wheel.name = "Dora")
	equal(tags.wanted.map(func(t: RaceTags.Tag) -> Array: return [t.name, t.detail, t.is_attacking]),
		[["Dora", wheel.gap_text, false], ["Gus", "", true]], "the wheel's and the attacker's")
	tags.locate = func(_id: String) -> Variant: return Vector2(900, 500)
	tags.changed()
	var boxes := tags.boxes()
	equal(boxes.size(), 2, "both seen")
	check(not (boxes.b4 as Rect2).intersects(boxes.b7), "not on each other: %s" % boxes)
	tags.locate = func(_id: String) -> Variant: return null
	tags.changed()
	equal(tags.boxes(), {}, "nobody to be seen, nobody named")


func test_the_world_is_told_the_riders_and_asked_for_their_heads() -> void:
	await _race("race_ride")
	var layout := _layout()
	var view := View.new()
	var slot := layout.world
	slot.add_child(view)
	slot._view = view
	slot._ready_to_ride = true
	await _gus_followed_and_attacking()
	view.heads = {"b7": Vector2(1000, 600)}
	layout.show_field(_stage.core.object("race_field"))
	slot.apply(_live())
	equal(view.told.size(), 12, "everybody")
	var colours := {}
	for rider: Dictionary in view.told:
		colours[rider.id] = rider.colour
	equal([colours.me, colours.b7], [0, 7], "each in his jersey")
	equal([view.race_camera, view.expected], [WorldSlot.RACE_CAMERA, 1], "the race's camera, made ready once")
	equal(view.motion[3], float(_live().race.place_m), "ridden by his place on the course")
	await _stage.frames(3)
	var boxes := layout.race_tags.boxes()
	check(boxes.has("b7"), "his name over him: %s" % boxes)
	if boxes.has("b7"):
		var box: Rect2 = boxes.b7
		check(absf(box.get_center().x - 1000.0) < 1.0 and box.end.y < 600.0, "over his head: %s" % box)


func test_in_a_race_the_rider_sits_higher_so_that_he_is_whole() -> void:
	await _race("race_ride", 3500)
	var gap := _gap_told()
	equal(gap.end.y, _layout().size.y - Layout.RACE_LIFT, "the gap for his wheels ends higher")
	check(Layout.RACE_LIFT > 0.0 and gap.size.y > 90.0, "and leaves room for them: %s" % gap)


## Where the layout tells a world that the rider's wheels may sit.
func _gap_told() -> Rect2:
	var layout := _layout()
	var view := View.new()
	layout.world.add_child(view)
	layout.world._view = view
	layout._arrange()
	return view.gap


func test_home_shows_the_result_and_asks_nothing() -> void:
	await _race("race_finish")
	var layout := _layout()
	var box := layout.race_box
	var live := _live()
	var race: Dictionary = _stage.core.object("ride_race").race
	check(box.is_home, "home")
	equal([box.rank_text, box.time_text, box.gap_text, box.finish_text],
		[live.race.rank_text, live.race.result.time.text, live.race.result.gap_text, live.race.finish_text],
		"his result, in the core's words")
	equal(box.rows.size(), RaceFeed.LISTED, "five lines")
	equal(_names(box.rows).slice(0, 4), race.result.slice(0, 4).map(func(l: Dictionary) -> String: return l.name),
		"the first four")
	check(box.rows[-1].is_me, "and himself, though 12th")
	equal(box.rows[0].value, race.result[0].time.text, "the winner's time")
	equal(box.rows[1].value, race.result[1].gap_text, "the others behind him")
	equal([layout.power.target, layout.race_tags.wanted.size(), layout.road_graph.groups.size()], ["", 0, 0],
		"nothing to hold, nobody named, no dots")


func test_a_ride_that_is_no_race_has_none_of_it() -> void:
	close()
	_stage = Stage.new(Vector2i(1920, 1080), "mockup", "ready", "dark", ReplayCore.new("ride"))
	add_child(_stage)
	await _stage.frames(8)
	var setup: Dictionary = _stage.core.object("ride_setup").duplicate(true)
	setup.ride.world = "holloway"
	(_stage.core.backend as ReplayCore).set_area("ride_setup", setup)
	await _stage.frames(8)
	var layout := _layout()
	check(layout.race_box == null and layout.race_tags == null, "no pieces of a race")
	check(layout.rail.visible, "the rail")
	equal([layout.power.target_word, layout.power.adherence_colour], ["TARGET", ""], "the card as ever")
	equal(layout.road_graph.own_colour.a, 0.0, "no dot of a race")
	equal(_gap_told().end.y, layout.size.y, "his wheels where they always were")
