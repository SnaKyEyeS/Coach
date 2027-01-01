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
const Jersey := preload("res://ui/components/jersey.gd")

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
	var car := {}

	func expect_riders() -> void:
		expected += 1

	func set_riders(list: Array) -> void:
		told = list

	func set_car(told_car: Dictionary) -> void:
		car = told_car

	var sign: Variant = null

	func car_sign_rect() -> Variant:
		return sign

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


func _race(scene := "race_ride", at_ms := -1, change := Callable(), window := Vector2i(1920, 1080)) -> Stage:
	close()
	_replay = ReplayCore.new(scene, at_ms)
	RaceStates.in_world(_replay)
	if change.is_valid():
		change.call(_replay)
	_stage = Stage.new(window, "mockup", "ready", "dark", _replay)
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
	equal(" ".join(box.news_line()), race.news.text, "what just happened")
	check(box.news_is_attack, "an attack is boxed")


func test_while_the_field_rolls_out_the_distance_stands_where_the_place_will() -> void:
	await _race("race_ride", 3500, RaceStates.rolling_out)
	var box := _layout().race_box
	var race: Dictionary = _live().race
	var car: Dictionary = race.roll_out
	equal([box.rank_text, box.count_text], [car.left_number_text, car.left_word_text], "the distance, not a place")
	equal([box.lap_text, box.left_value + " " + box.left_unit], [car.title_text, race.left_text],
		"its name and the race's distance")
	equal([_names(box.rows), box.rows[0].value], [["%d riders" % race.rider_count], ""],
		"the field in one row, without a gap")
	equal([box.change_text, box.news_name, box.notice_text, box.waits_text], ["", "", "", ""], "no event")
	equal(box.design_height(), RaceBox.GROUPS_TOP + RaceBox.ROW + 10.0, "the card of a race with one group")
	equal(box.size.y, box.design_height(), "laid out so")
	equal(_layout().road_graph.groups.size(), 0, "no dot of a group")


func test_the_pace_stands_where_the_draft_does_while_the_car_leads() -> void:
	for case: Array in [["field_waits", 0.1, "warning", "The field waits for you"], ["on_pace", 0.5, "soft", ""],
			["held", 1.0, "warning", "Held behind the car"]]:
		await _race("race_ride", 3500, RaceStates.behind_the_car.bind(case[0], case[1]))
		var power := _layout().power
		check(power.pace != null, "the pace: " + case[0])
		if power.pace == null:
			continue
		equal([power.pace.value, power.pace.from, power.pace.to], [case[1], 0.3, 0.7], "where he is, and the band")
		equal(power.pace_colour(), case[2], "the mark's colour: " + case[0])
		equal(_layout().race_box.waits_text, case[3], "what the race's card says: " + case[0])
		var said := _layout().race_box
		var start := "%s %s" % [said.rank_text, said.count_text]
		equal(said.under_text(), start if case[3] else said.lap_text, "the distance to the start is still there: " + case[0])
		var mark := power.pace_mark_box()
		var from := power.px(PowerCard.SIZE.x - 20.0 - PowerCard.DRAFT_WIDE)
		check(mark.position.x >= from - 0.01 and mark.end.x <= from + power.px(PowerCard.DRAFT_WIDE) + 0.01,
			"inside its track, at the ends too: %s" % mark)


## The state is the core's: it is not worked out from the value.
func test_the_pace_s_colour_is_the_state_s_and_not_the_value_s() -> void:
	await _race("race_ride", 3500, RaceStates.behind_the_car.bind("held", 0.65))
	equal(_layout().power.pace_colour(), "warning", "held, though inside the band")
	await _edit(func(live: Dictionary) -> void:
		live.race.pace.merge({"value": 0.9, "state": "on_pace", "state_text": null}, true))
	equal(_layout().power.pace_colour(), "soft", "on the pace, though beyond the band")
	equal(_layout().race_box.waits_text, "", "and nothing said")


func test_after_the_flag_the_draft_is_back() -> void:
	await _race("race_ride", 3500, RaceStates.behind_the_car)
	check(_layout().power.pace != null, "behind the car")
	await _edit(func(live: Dictionary) -> void:
		live.race.merge({"roll_out": null, "pace": null}, true))
	equal(_layout().power.pace, null, "no pace from the flag on")
	equal(_layout().power.draft, float(_live().race.shelter_fill), "the shelter's bar")


func test_without_a_pace_there_is_no_bar_of_it() -> void:
	await _race("race_ride", 3500)
	equal(_layout().power.pace, null, "a race without a roll-out")


func test_the_world_is_told_where_the_lead_car_is_and_when_it_is_gone() -> void:
	await _race("race_ride", 3500, RaceStates.behind_the_car)
	var view := View.new()
	var slot := _layout().world
	slot.add_child(view)
	slot._view = view
	slot._ready_to_ride = true
	slot.apply(_live())
	equal(view.car, _live().race.car, "the car as the core tells it")
	await _edit(func(live: Dictionary) -> void:
		live.race.car = null)
	slot.apply(_live())
	equal(view.car, {}, "gone")


## The longest figures and words a roll-out has stand inside the card, at every
## size of the screen.
func test_the_distance_to_the_start_has_the_room() -> void:
	var box := RaceBox.new()
	add_child(box)
	box.is_neutral = true
	for k: float in [0.4, 0.6, 0.75, 1.0, 1.33]:
		box.set_scale_factor(k)
		box.size = Vector2(RaceBox.WIDTH, 400) * k
		for case: Array in [["320", "m to the start"], ["990", "m to the start"], ["2.0", "km to the start"]]:
			box.rank_text = case[0]
			box.count_text = case[1]
			check(box.place_boxes()[1].end.x <= box.px(RaceBox.WIDTH - 8) + 0.01, "%s %s at %s" % [case[0], case[1], k])
			if k >= 0.75:
				equal(box.place_boxes()[0].size.y, box._line_box(0.0, 0.0, case[0], RaceBox.PLACE_SIZE, "semibold").size.y,
					"as large as a place: %s at %s" % [case[0], k])
		var waits := box.advance("The field waits for you", RaceBox.WAITS_SIZE, "semibold")
		check(box.px(16) + waits <= box.px(RaceBox.WIDTH - 8), "the line that waits at %s" % k)
	box.queue_free()


func test_a_field_that_waits_for_him_is_said_where_the_distance_was() -> void:
	await _race("race_ride", 3500, RaceStates.rolling_out.bind(320, true))
	var box := _layout().race_box
	equal(box.waits_text, _live().race.roll_out.waits_text, "the core's words")
	equal([box.lap_text, box.rows.size()], ["Neutral start", 1], "the rest as it was")


func test_the_flag_is_boxed_for_as_long_as_the_core_tells_it() -> void:
	await _race("race_ride", 3500, RaceStates.rolling_out)
	var box := _layout().race_box
	await _edit(func(live: Dictionary) -> void:
		var recorded := ReplayCore.new("race_ride", 3500)
		var groups: Array = recorded.state("live_ride").live_ride.ride.race.groups
		recorded.free()
		live.race.merge({"roll_out": null, "lap_text": "Lap 1 of 1", "groups": groups,
			"notice": {"kind": "flag", "text": "Racing", "age_s": 0.2}}, true))
	equal([box.is_neutral, box.notice_text, box.notice_mark], [false, "Racing", "flag"], "the flag")
	check(box.rows.size() > 0, "the groups are back")
	equal(box.size.y, box.design_height(), "laid out anew")
	var with_notice := box.design_height()
	await _edit(func(live: Dictionary) -> void:
		live.race.notice = null)
	equal([box.notice_text, box.design_height()], ["", with_notice - RaceBox.BOXED], "gone, and the card closes")
	equal(box.size.y, box.design_height(), "laid out anew")


func test_a_mark_stands_beside_the_distance_near_the_finish() -> void:
	await _race("race_ride", 3500, RaceStates.near_the_finish.bind("400 m to go", "last_kilometre"))
	var box := _layout().race_box
	equal(box.left_value + " " + box.left_unit, "400 m to go", "the core's words")
	equal(box.left_mark, "last_kilometre", "the triangle of the last kilometre")
	var mark := box.left_mark_box()
	check(mark.size.x > 0.0 and Rect2(Vector2.ZERO, box.size).encloses(mark), "inside the card: %s" % mark)
	var height := box.design_height()
	await _edit(func(live: Dictionary) -> void:
		live.race.merge({"left_text": "80 m to go", "left_number_text": "80", "left_word_text": "m to go",
			"left_mark": "finish"}, true))
	equal([box.left_mark, box.design_height()], ["finish", height], "the chequers, and the card no taller")
	await _edit(func(live: Dictionary) -> void:
		live.race.left_mark = null)
	equal(box.left_mark, "", "no mark")


func test_what_is_said_of_the_laps_and_the_last_kilometre_is_boxed() -> void:
	await _race("race_ride", 3500)
	var box := _layout().race_box
	var plain := box.design_height()
	for said: Array in [["laps_to_go", "2 laps to go"], ["laps_to_go", "Last lap"],
			["last_kilometre", "Last kilometre"]]:
		await _edit(func(live: Dictionary) -> void:
			live.race.notice = {"kind": said[0], "text": said[1], "age_s": 2.0}
			live.race.news = null)
		equal([box.notice_mark, box.notice_text], said, "told: " + said[1])
		check(box.design_height() > plain - RaceBox.BOXED, "there is room for it")
		check(box.px(16) + box.advance(said[1], RaceBox.NOTICE_SIZE, "semibold") + box.px(RaceBox.NOTICE_MARK_WIDE + 8)
			<= box.px(RaceBox.WIDTH - 8), "inside the card: " + said[1])


func test_the_graph_marks_the_finish_the_last_kilometre_and_kilometre_zero() -> void:
	var road := RoadGraph.new()
	add_child(road)
	road.altitudes = PackedFloat32Array([0.0, 10.0, 0.0, 10.0, 0.0, 10.0, 0.0])
	road.length = 6000.0
	road.spacing = 1000.0
	road.size = Vector2(1000, 160)
	road.finish_place = 6000.0
	road.flamme_place = 5000.0
	road.zero_place = 500.0
	road.now = 0.0
	road.window(0.0, 6000.0)
	var marks := road.marks()
	equal(marks.map(func(mark: Dictionary) -> String: return mark.kind), ["zero", "flamme_rouge", "finish"],
		"the three, along the road")
	check(marks[0].foot.x < marks[1].foot.x and marks[1].foot.x < marks[2].foot.x, "in order: %s" % [marks])
	var parts := road.parts()
	check(parts.any(func(part: Dictionary) -> bool: return part.neutral)
		and parts.any(func(part: Dictionary) -> bool: return not part.neutral),
		"the roll-out apart from the race")
	road.from = 1000.0
	road.to = 3000.0
	equal(road.marks(), [], "none outside what is shown")
	road.flamme_place = NAN
	road.zero_place = NAN
	road.from = 0.0
	road.to = 6000.0
	equal(road.marks().map(func(mark: Dictionary) -> String: return mark.kind), ["finish"], "a short race")
	check(not road.parts().any(func(part: Dictionary) -> bool: return part.neutral), "no roll-out")
	road.queue_free()


## The recorded race is one of 5 km on a loop, with a roll-out before the line.
func test_the_graph_and_the_gantries_stand_where_the_core_says() -> void:
	await _race("race_ride", 3500)
	var told: Dictionary = _stage.core.object("ride_race").race
	var road := _layout().road_graph
	equal([road.finish_place, road.flamme_place], [float(told.length_m), float(told.flamme_m)], "the graph")
	equal(road.zero_place, float(told.zero_m), "kilometre zero")
	equal(_layout().world._gantries, [{"kind": "finish", "at_m": told.length_m},
		{"kind": "flamme_rouge", "at_m": told.flamme_m}], "the world")
	var short := CoreTypes.RideRace.new({"length_m": 900.0, "flamme_m": null})
	equal(RaceFeed.gantries(short), [{"kind": "finish", "at_m": 900.0}],
		"a short race has the finish alone")


func test_his_dot_stays_on_the_road_before_the_line_of_a_loop() -> void:
	var road := RoadGraph.new()
	add_child(road)
	road.altitudes = PackedFloat32Array([10.0, 30.0, 10.0])
	road.length = 2000.0
	road.spacing = 1000.0
	road.is_repeating = true
	# As a real core told it: the window begins exactly where he is.
	road.now = -286.1806216407961
	road.window(-286.1806216407961, 2000.0)
	check(road.dot().x >= 0.0, "his dot is there")
	road.queue_free()


func test_a_window_that_begins_before_the_line_glides_on() -> void:
	var road := RoadGraph.new()
	add_child(road)
	road.window(-300.0, 2000.0)
	equal([road.from, road.to], [-300.0, 2000.0], "the first at once")
	road.window(-200.0, 2000.0)
	equal(road.from, -300.0, "no jump")
	await get_tree().create_timer(RoadGraph.GLIDE_S + 0.2).timeout
	equal(road.from, -200.0, "there after the glide")
	road.queue_free()


func test_a_race_without_a_roll_out_has_the_card_as_it_was() -> void:
	await _race("race_ride", 3500)
	var box := _layout().race_box
	var race: Dictionary = _live().race
	equal([race.roll_out, race.notice, race.left_mark], [null, null, null], "none told")
	equal([box.is_neutral, box.waits_text, box.notice_text, box.left_mark], [false, "", "", ""], "none shown")
	equal(box.design_height(), RaceBox.GROUPS_TOP + box.rows.size() * RaceBox.ROW
		+ (58.0 if box.news_name else 10.0), "the height it had")


func test_the_power_that_holds_the_wheel_is_the_target_and_the_card_keeps_its_size() -> void:
	await _race("race_ride", 3500, RaceStates.holding)
	var card := _layout().power
	var race: Dictionary = _live().race
	equal([card.target_word, card.target], ["TO HOLD", str(int(race.wheel.hold_power_w))], "to hold")
	equal([card.adherence, card.draft], ["", float(race.shelter_fill)], "the shelter is a bar, with no words")
	equal(card.size, PowerCard.SIZE, "its size")
	equal(_layout().zone_bar.mark, float(_live().target_mark), "its mark on the zone bar, where the core places it")
	await _edit(func(live: Dictionary) -> void:
		live.race.wheel.hold_power_w = null
		live.race.wheel.hold_power_text = null
		live.race.wheel.rides_away = true
		live.race.wheel.rides_away_text = "Rides away"
		live.target_mark = null)
	equal([card.target_word, card.target], ["RIDES AWAY", Format.DASH], "a wheel that rides away: no number")
	equal(card.size, PowerCard.SIZE, "its size")
	await _edit(func(live: Dictionary) -> void:
		live.race.wheel = null)
	equal([card.target, card.adherence], ["", ""], "nothing by himself")
	equal(card.draft, float(race.shelter_fill), "but the bar stays")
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
	equal(road.own_colour, Tokens.jersey(0, "holloway"), "the rider's own dot")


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
	equal(lifts.size(), 2, "both")
	check(lifts[0] >= RoadGraph.OWN_DOT and lifts[1] > lifts[0], "stacked on their stems over the rider's: %s" % [lifts])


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


## The core says for how long these are news: what it tells is shown, and nothing
## once it tells nothing.
func test_a_change_of_place_and_news_are_shown_as_told() -> void:
	await _race("race_ride")
	await _edit(func(live: Dictionary) -> void:
		live.race.change = {"from_rank": 9, "from_rank_text": "9th", "is_gain": true, "text": "▲ 8 as told",
			"age_s": 2.0}
		live.race.news = {"number": 3, "rider_id": "b7", "kind": "attack", "text": "Gus attacks",
			"name": "Gus", "deed_text": "attacks", "age_s": 2.0})
	var box := _layout().race_box
	equal([box.change_text, box.change_is_gain], ["▲ 8 as told", true], "gained, in the core's words")
	equal(" ".join(box.news_line()), "Gus attacks", "the news")
	var tall := box.design_height()
	await _edit(func(live: Dictionary) -> void:
		live.race.change = null
		live.race.news = null)
	equal([box.change_text, box.news_name], ["", ""], "told no more")
	equal(box.design_height(), tall - 48.0, "and the box closes over it")
	equal(box.size.y, box.design_height(), "laid out anew")


func test_the_mark_of_a_place_gained_or_lost_is_clear_of_the_place_and_the_field() -> void:
	var box := RaceBox.new()
	add_child(box)
	# The screen's factor at every window and zoom there is, small ones included,
	# where type stops shrinking before the box does.
	for k: float in [0.4, 0.53, 0.6, 0.67, 0.75, 0.83, 1.0, 1.33]:
		box.set_scale_factor(k)
		box.size = Vector2(RaceBox.WIDTH, 400) * k
		for case: Array in [["1st", "of 2"], ["12th", "of 12"], ["20th", "of 21"]]:
			box.rank_text = case[0]
			box.count_text = case[1]
			box.change_text = "▼ 19"
			var said := "%s %s at %s" % [case[0], case[1], k]
			var mark := box.change_box()
			for words: Rect2 in box.place_boxes():
				check(not mark.intersects(words), "%s: %s meets %s" % [said, mark, words])
			check(Rect2(Vector2.ZERO, box.size).encloses(mark), "%s: in the box: %s" % [said, mark])
			check(mark.position.x > box.size.x / 2.0 and mark.end.y < box.px(RaceBox.PLACE_Y - 24.0),
				"%s: in the upper right corner: %s" % [said, mark])
	box.queue_free()


## Gus is followed and attacks; the recording ends with no wheel beside him, so
## the state is made.
func _gus_followed_and_attacking() -> void:
	await _edit(func(live: Dictionary) -> void:
		live.race.wheel = {"rider_id": "b7", "name": "Gus", "gap_m": 0.8, "gap_text": "0.8 m",
			"hold_power_w": 160, "hold_power_text": "160 W to hold this wheel",
			"rides_away": false, "rides_away_text": null}
		live.race.name_tags = [_tag("b7", "Gus", "0.8 m", true)])


static func _tag(id: String, name_of: String, gap: String, attacking: bool) -> Dictionary:
	return {"rider_id": id, "name": name_of, "gap_m": null if gap.is_empty() else 0.8,
		"gap_text": null if gap.is_empty() else gap, "is_attacking": attacking}


func _wanted(tags: RaceTags) -> Array:
	return tags.wanted.map(func(t: RaceTags.Tag) -> Array: return [t.name, t.detail, t.is_attacking])


## Who is named is the core's to say, whatever the race's events hold.
func test_the_riders_the_core_names_are_named() -> void:
	await _race("race_ride")
	await _gus_followed_and_attacking()
	var tags := _layout().race_tags
	equal(_wanted(tags), [["Gus", "0.8 m", true]], "one name, with the gap")
	await _edit(func(live: Dictionary) -> void:
		live.race.name_tags = [_tag("b4", "Dora", "0.8 m", false), _tag("b7", "Gus", "", true)])
	equal(_wanted(tags), [["Dora", "0.8 m", false], ["Gus", "", true]], "the wheel's and the attacker's")
	tags.locate = func(_id: String) -> Variant: return Vector2(900, 500)
	tags.changed()
	var boxes := tags.boxes()
	equal(boxes.size(), 2, "both seen")
	check(not (boxes.b4 as Rect2).intersects(boxes.b7), "not on each other: %s" % boxes)
	tags.locate = func(_id: String) -> Variant: return null
	tags.changed()
	equal(tags.boxes(), {}, "nobody to be seen, nobody named")
	await _edit(func(live: Dictionary) -> void:
		live.race.name_tags = [])
	equal(_wanted(tags), [], "and none once the core names none")


## A plan allows a name of 100 characters: the name is cut, never what follows it,
## and a tag stays on the screen.
func test_a_long_name_is_cut_and_nothing_else() -> void:
	for length: int in [40, 100]:
		var long := "Maximiliane Vandenbrouck-".repeat(4).left(length)
		for window: Vector2i in [Vector2i(1440, 900), Vector2i(1920, 1080)]:
			await _race("race_ride", -1, Callable(), window)
			await _edit(func(live: Dictionary) -> void:
				live.race.news = {"number": 3, "rider_id": "b7", "kind": "attack", "text": long + " attacks",
					"name": long, "deed_text": "attacks", "age_s": 1.0}
				live.race.name_tags = [_tag("b4", long, "0.8 m", false), _tag("b7", long, "", true)])
			var said := "%d characters at %s" % [length, window]
			var box := _layout().race_box
			var line := box.news_line()
			check(line[0].ends_with("…") and line[0].length() > 3, "%s: the name is cut: %s" % [said, line])
			equal(line[1], "attacks", said + ": what he did is whole")
			check(box.advance(" ".join(line), 20, "semibold") <= box.px(RaceBox.WIDTH - 62.0),
				said + ": it fits the box")
			var tags := _layout().race_tags
			for head: Vector2 in [Vector2(window.x - 30, 400), Vector2(20, 10), Vector2(window) / 2.0]:
				tags.locate = func(_id: String) -> Variant: return head
				tags.changed()
				for id: String in tags.boxes():
					var shown: Rect2 = tags.boxes()[id]
					check(Rect2(Vector2.ZERO, tags.size).encloses(shown),
						"%s: the tag of a head at %s stays on the screen: %s" % [said, head, shown])
				equal(tags.boxes().size(), 2, said + ": both tags")
			var tag := tags.wanted[0]
			check(tags.shown_name(tag).ends_with("…"), said + ": a tag's name is cut")
			equal(tag.detail, "0.8 m", said + ": and the gap is not")


func test_the_bar_of_the_shelter_is_as_full_as_the_core_says() -> void:
	await _race("race_ride", 3500, RaceStates.holding)
	var card := _layout().power
	for fill: float in [0.0, 0.4, 1.0]:
		await _edit(func(live: Dictionary) -> void:
			live.race.shelter_fill = fill)
		equal(card.draft, fill, "as the core says: %s" % fill)
	equal(card.size, PowerCard.SIZE, "the card keeps its size")


## The ride was ready and the box stood over the middle: once it is said to be a
## race the box must give way to the line, or it covers the riders.
func test_a_ride_that_turns_out_to_be_a_race_is_started_from_the_line() -> void:
	await _race("race_ride", 0, func(replay: ReplayCore) -> void:
		RaceStates.lined_up(replay)
		RaceStates.edit_live(replay, func(live: Dictionary) -> void:
			live.race = null)
		replay.set_area("ride_race", {"race": null}))
	var modals := func() -> int:
		return _stage.shell.find_children("*", "PanelContainer", true, false).filter(
			func(panel: Node) -> bool: return (panel as PanelContainer).theme_type_variation == "Modal").size()
	equal(modals.call(), 1, "no race yet: the box")
	var fresh := ReplayCore.new("race_ride", 0)
	RaceStates.lined_up(fresh)
	_replay.set_area("ride_race", fresh.state("ride_race").ride_race)
	_replay.set_area("live_ride", fresh.state("live_ride").live_ride)
	fresh.free()
	await _stage.frames(8)
	equal(modals.call(), 0, "the box is gone")
	equal(_stage.shell.find_children("StartLine", "PanelContainer", true, false).size(), 1, "the line")


## The connection is lost before the ride is known to be a race: the pieces made
## then are as old as the rest.
func test_pieces_of_a_race_made_while_stale_are_faded() -> void:
	await _race("race_ride", 3500, func(replay: ReplayCore) -> void:
		RaceStates.edit_live(replay, func(live: Dictionary) -> void:
			live.race = null)
		replay.set_area("ride_race", {"race": null}))
	var layout := _layout()
	check(layout.race_box == null, "no race yet")
	layout.set_stale(true)
	var fresh := ReplayCore.new("race_ride", 3500)
	layout.show_live(fresh.state("live_ride").live_ride.ride)
	fresh.free()
	check(layout.race_box.faded and layout.race_tags.faded, "faded from the first")
	layout.set_stale(false)
	check(not layout.race_box.faded and not layout.race_tags.faded, "and no more once it is back")


func test_his_dot_hides_no_group_on_the_road() -> void:
	await _race("race_ride")
	await _edit(func(live: Dictionary) -> void:
		var mine: Dictionary = live.race.groups.filter(func(g: Dictionary) -> bool: return g.has_me)[0]
		var groups := []
		for i in 3:
			var one: Dictionary = mine.duplicate()
			one.merge({"has_me": false, "name": "%d riders" % (3 + i), "size": 3 + 8 * i, "rider_id": null,
				"at_m": mine.at_m + 0.5 * i}, true)
			groups.append(one)
		live.race.groups = groups + [mine])
	var road := _layout().road_graph
	var dots := road.group_dots()
	equal(dots.size(), 3, "three beside him")
	var own := road.dot()
	for i in dots.size():
		var centre: Vector2 = dots[i].centre - Vector2(0, dots[i].lift)
		check(centre.distance_to(own) >= RoadGraph.OWN_DOT + dots[i].radius + 2.0 - 0.01,
			"clear of his dot: %s from %s" % [centre, own])
		for j in i:
			var other: Vector2 = dots[j].centre - Vector2(0, dots[j].lift)
			check(centre.distance_to(other) >= dots[i].radius + dots[j].radius + 4.0 - 0.01,
				"and of each other: %s %s" % [centre, other])


## One statement of the jerseys, the worlds' own: each world dresses the rider in
## the colour that the panels over it give him.
func test_the_panels_and_every_world_dress_the_riders_alike() -> void:
	var ids := World.ids()
	check(ids.size() >= 9, "the worlds: %s" % [ids])
	equal(Array(RiderLooks.OWN_IN.keys()).filter(func(id: String) -> bool: return not id in ids), [],
		"no colour for a world that is not")
	for id: String in ids:
		var material := World.load_world(id).rider_material("jersey") as ShaderMaterial
		equal(material.get_shader_parameter("albedo"), Jersey.of(0, id).main, id + ": his own")
	for index in range(1, 21):
		equal(Jersey.of(index).main, RiderLooks.jersey(index).main, "rider %d" % index)


func test_in_white_rim_he_is_teal_on_the_panels_too() -> void:
	await _race("race_ride", 3500, func(replay: ReplayCore) -> void: RaceStates.in_world(replay, "white_rim"))
	var teal := Color("#1f8f90")
	var layout := _layout()
	equal([layout.race_box.own_colour, layout.road_graph.own_colour], [teal, teal], "bar and dot")
	var mine := layout.race_box.rows.filter(func(row: RaceBox.Row) -> bool: return row.is_me)
	equal(mine[0].jersey.main, teal, "and his line")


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


func test_a_name_over_a_world_keeps_off_the_lead_car_s_sign() -> void:
	await _race("race_ride")
	var layout := _layout()
	var view := View.new()
	var slot := layout.world
	slot.add_child(view)
	slot._view = view
	slot._ready_to_ride = true
	view.heads = {"b7": Vector2(1000, 600)}
	await _gus_followed_and_attacking()
	await _stage.frames(3)
	var over: Rect2 = layout.race_tags.boxes().b7
	view.sign = Rect2(over.position + Vector2(10, -4), Vector2(90, 30))
	await _stage.frames(3)
	var box: Rect2 = layout.race_tags.boxes().b7
	check(not box.intersects(view.sign), "off the sign: %s and %s" % [box, view.sign])
	check(box.position.distance_to(over.position) < 200.0, "and near his head still: %s" % box)
	view.sign = null
	await _stage.frames(3)
	equal(layout.race_tags.boxes().b7, over, "back once the car is gone")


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
