extends RefCounted
## Gives the road graph what the core says of the road: `ride_road` once, then
## `live_ride`'s window and place on it. For both arrangements of the ride.

const RoadGraph := preload("res://ui/screens/ride/b2/road_graph.gd")


## The road itself, which does not change during a ride.
static func set_road(piece: RoadGraph, road: CoreTypes.RideRoad) -> void:
	var heights := PackedFloat32Array()
	for metres: Variant in road.profile.altitudes_m:
		heights.append(float(metres))
	piece.altitudes = heights
	piece.spacing = road.profile.spacing_m
	piece.length = road.length_m
	piece.is_repeating = road.is_repeating
	var stretches: Array[RoadGraph.Stretch] = []
	var tops := PackedFloat64Array()
	for climb in road.climbs:
		tops.append(climb.end_m)
		for one in climb.stretches:
			# Inside a climb even a flat stretch has a colour: it is the climb's.
			var easy := one.steepness in [CoreTypes.Steepness.DOWNHILL, CoreTypes.Steepness.EASY]
			stretches.append(RoadGraph.Stretch.new(one.from_m, one.to_m, one.text,
				CoreTypes.Steepness.EASY if easy else one.steepness))
	piece.stretches = stretches
	piece.tops = tops


## Whether the graph of this ride is the road's.
static func shows_road(live: CoreTypes.LiveRide) -> bool:
	return live.graph != null and live.graph.shows == CoreTypes.GraphShows.ROAD and live.road != null


## The window, the place on the road and what is said under them.
static func set_live(piece: RoadGraph, road: CoreTypes.RideRoad, live: CoreTypes.LiveRide) -> void:
	var graph := live.graph
	# A race gives its own after this; any other ride has none.
	piece.finish_place = NAN
	piece.flamme_place = NAN
	piece.zero_place = NAN
	var here := live.road
	var lap := 0 if here.lap == null else int(here.lap)
	piece.now = lap * road.length_m + here.lap_distance_m
	piece.low = 0.0 if graph.low_m == null else float(graph.low_m)
	piece.high = 0.0 if graph.high_m == null else float(graph.high_m)
	piece.whole = graph.is_whole
	piece.window(graph.from, graph.to)
	if graph.left_text == null:
		piece.left_figure = here.lap_distance_text
		piece.left_word = here.lap_distance_word_text
	else:
		piece.left_figure = str(graph.left_text)
		piece.left_word = ""
	if graph.right_text == null:
		piece.right_figure = here.to_go_text
		piece.right_word = here.to_go_word_text
	else:
		piece.right_figure = str(graph.right_text)
		piece.right_word = ""
	piece.middle = ""
	var near := here.climb
	if near != null and graph.reason == CoreTypes.GraphReason.CLIMB and near.index < road.climbs.size():
		var climb := road.climbs[near.index]
		# Before its foot the right end says what the climb is already.
		piece.middle = climb.steepest_text if near.stage == CoreTypes.ClimbStage.ANNOUNCED \
			else climb.facts_text
	piece.queue_redraw()
