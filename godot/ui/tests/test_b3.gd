extends TestCase
## The road where the workout would be (B3), on what a real core said.

const Rail := preload("res://ui/screens/ride/b2/rail.gd")
const Graph := preload("res://ui/screens/ride/b2/graph.gd")
const RoadGraph := preload("res://ui/screens/ride/b2/road_graph.gd")
const VitalsCard := preload("res://ui/screens/ride/b2/vitals_card.gd")


func _replay(scene: String) -> Stage:
	close()
	_stage = Stage.new(Vector2i(1920, 1080), "mockup", "ready", "dark", ReplayCore.new(scene))
	add_child(_stage)
	await _stage.frames(6)
	return _stage


func _piece(stage: Stage, name_of: StringName) -> Control:
	# Not by the screen's script: preloading it before other pages are made
	# leaves the engine with scripts it cannot free at exit.
	return (stage.shell.screen.get(&"layout") as Object).get(name_of) as Control


## The recorded ride moved, as the core would say it on the whole lap.
func _whole_lap(stage: Stage, at_m: float) -> void:
	var replay := stage.core.backend as ReplayCore
	var live: Dictionary = stage.core.object("live_ride").duplicate(true)
	var length: float = stage.core.object("ride_road").road.length_m
	live.ride.road.merge({"lap_distance_m": at_m, "lap_distance_text": "8.2 km", "to_go_text": "3.0 km",
		"lap_distance_word_text": "of lap 1", "to_go_word_text": "to the lap's end",
		"climb": null}, true)
	live.ride.graph.merge({"from": 0.0, "to": length, "is_whole": true, "reason": "whole", "left_text": null,
		"right_text": null}, true)
	replay.set_area("live_ride", live)
	await stage.frames(3)


func test_a_climb_is_shown_in_detail_under_the_road_s_window() -> void:
	var stage := await _replay("world")
	var road: RoadGraph = _piece(stage, &"road_graph")
	check(road.visible and not _piece(stage, &"graph").visible, "the road's graph, not the workout's")
	var said: Dictionary = stage.core.object("live_ride").ride.graph
	equal([road.from, road.to, road.is_whole()], [said.from, said.to, false], "the core's window")
	equal([road.left_figure, road.right_figure], [said.left_text, said.right_text], "the core's words")
	check(road.middle.ends_with("at its steepest"), "what the climb is: " + road.middle)
	var coloured := road.parts().filter(func(p: Dictionary) -> bool: return p.ramp != "")
	check(not coloured.is_empty(), "the climb in its colours")
	for part: Dictionary in road.parts():
		check(part.done == ((part.a + part.b) / 2.0 < road.now), "done is what lies behind: %s" % part)
	equal(road.flags().size(), 1, "a flag at its top")
	check(road.dot().x >= road.plot().position.x and road.dot().x <= road.plot().end.x, "the rider on it")
	# The gradients are written in the lowest 16 units.
	check(road.line_foot() <= road.plot().end.y - 17.0, "his line ends above the figures")
	var lowest := road.y_of_altitude(road.low)
	check(lowest + RoadGraph.DOT <= road.plot().end.y - 17.0, "and his dot stays above them: %s" % lowest)


func test_a_free_ride_says_the_gradient_at_the_top_left_and_nothing_twice() -> void:
	var stage := await _replay("world")
	var rail: Rail = _piece(stage, &"rail")
	var live: Dictionary = stage.core.object("live_ride").ride
	check(rail.road != null and rail.current == null, "the road in the rail")
	equal(rail.road.gradient + " " + rail.road.unit, live.road.gradient_text, "the gradient")
	equal([rail.road.lap, rail.road.elapsed], ["1", live.elapsed.text], "lap and time")
	equal(rail.design_height(), 190.0, "its height")
	var vitals: VitalsCard = _piece(stage, &"vitals")
	var units := vitals.stats.map(func(s: Array) -> String: return s[1])
	equal(units, ["km/h", "m ↑"], "neither the gradient nor the distance again")
	equal(vitals.place, "", "nor the line that says them")


func test_the_whole_lap_has_its_distances_and_no_hairline_words() -> void:
	var stage := await _replay("world")
	await _whole_lap(stage, 8200.0)
	var road: RoadGraph = _piece(stage, &"road_graph")
	check(road.is_whole(), "the whole lap")
	equal([road.left_figure, road.left_word], ["8.2 km", "of lap 1"], "ridden")
	equal([road.right_figure, road.right_word, road.middle], ["3.0 km", "to the lap's end", ""], "to come")
	equal(road.plot().size.y, Graph.SCALE, "tall: no hairline above")
	await get_tree().create_timer(Graph.GLIDE_S + 0.2).timeout
	equal([road.from, road.to], [0.0, road.length], "and there after a moment")


func test_the_next_lap_s_climbs_are_where_they_are() -> void:
	var stage := await _replay("world")
	var road: RoadGraph = _piece(stage, &"road_graph")
	var first := road.shown_stretches()[0].from
	road.from += road.length
	road.to += road.length
	equal(road.shown_stretches()[0].from, first + road.length, "a lap on")
	equal(road.altitude(100.0), road.altitude(100.0 + road.length), "the same ground")


func test_a_window_that_overlaps_glides_and_one_elsewhere_does_not() -> void:
	var graph := Graph.new()
	add_child(graph)
	graph.window(0.0, 1.0)
	graph.window(0.2, 0.6)
	equal([graph.from, graph.to], [0.0, 1.0], "on its way")
	await get_tree().create_timer(Graph.GLIDE_S + 0.2).timeout
	check(is_equal_approx(graph.from, 0.2) and is_equal_approx(graph.to, 0.6), "there")
	graph.window(0.7, 0.9)
	check(is_equal_approx(graph.from, 0.7) and is_equal_approx(graph.to, 0.9), "nothing in between")
	graph.queue_free()


func test_short_steps_are_windowed_with_their_watts() -> void:
	var stage := await _replay("short_steps")
	var replay := stage.core.backend as ReplayCore
	var set_up: Dictionary = stage.core.object("ride_setup").duplicate(true)
	set_up.ride.world = "larch_climb"
	replay.set_area("ride_setup", set_up)
	await stage.frames(6)
	var graph: Graph = _piece(stage, &"graph")
	var said: Dictionary = stage.core.object("live_ride").ride.graph
	var total: float = stage.core.object("ride_setup").ride.workout.length.s
	check(is_equal_approx(graph.from, said.from / total) and is_equal_approx(graph.to, said.to / total),
		"the core's window, as shares of the workout: %s to %s" % [graph.from, graph.to])
	check(graph.blocks.any(func(b: Graph.Block) -> bool: return b.label.ends_with(" W")), "watts on short blocks")


func test_a_workout_on_a_climb_says_how_far_the_top_is() -> void:
	var stage := await _replay("ride")
	var replay := stage.core.backend as ReplayCore
	var other := ReplayCore.new("world")
	replay.set_area("ride_road", other.state("ride_road").ride_road)
	var set_up: Dictionary = stage.core.object("ride_setup").duplicate(true)
	set_up.ride.world = "holloway"
	replay.set_area("ride_setup", set_up)
	var live: Dictionary = stage.core.object("live_ride").duplicate(true)
	live.ride.road = other.state("live_ride").live_ride.ride.road
	live.ride.gradient_percent = 9.1
	replay.set_area("live_ride", live)
	other.free()
	await stage.frames(6)
	check(_piece(stage, &"graph").visible and not _piece(stage, &"road_graph").visible, "the workout stays")
	var vitals: VitalsCard = _piece(stage, &"vitals")
	equal(vitals.stats[-1][0], live.ride.road.climb.to_top_text, "the top")
	equal(vitals.stats[-2].size(), 3, "the gradient with its mark")
	var rail: Rail = _piece(stage, &"rail")
	check(rail.road == null and rail.current != null, "the rail keeps the step")


func test_a_route_without_a_world_has_its_road_too() -> void:
	var stage := await _replay("world")
	var replay := stage.core.backend as ReplayCore
	var set_up: Dictionary = stage.core.object("ride_setup").duplicate(true)
	set_up.ride.world = null
	replay.set_area("ride_setup", set_up)
	await stage.frames(6)
	var road: RoadGraph = _piece(stage, &"road_graph")
	check(road.visible and road.boxed, "on its own dark ground")
	check(road.size.y > 80.0, "with room: %s" % road.size)


func test_a_profile_that_stops_short_of_the_road_is_not_drawn_as_flat_ground() -> void:
	var stage := await _replay("world")
	var road: RoadGraph = _piece(stage, &"road_graph")
	check(road.has_profile(), "the recorded road has its whole profile")
	road.altitudes = road.altitudes.slice(0, 3)
	check(not road.has_profile(), "three points are no profile of it")
