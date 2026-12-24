extends "res://ui/screens/ride/ride_view.gd"
## The ride over a world, as the approved mock-up B2: the rail of steps at the
## top left, power at the bottom left, heart rate and cadence at the bottom
## right, the workout with the power ridden between them, and controls that come
## with the mouse. This is the one place that reads the core's states for these
## pieces, which take plain values.

## A button was pressed: a word of `CoreTypes.Action`.
signal offer_wanted(action: String)
## The rider asks how to end the ride.
signal end_wanted

const Rail := preload("res://ui/screens/ride/b2/rail.gd")
const PowerCard := preload("res://ui/screens/ride/b2/power_card.gd")
const VitalsCard := preload("res://ui/screens/ride/b2/vitals_card.gd")
const Graph := preload("res://ui/screens/ride/b2/graph.gd")
const RoadGraph := preload("res://ui/screens/ride/b2/road_graph.gd")
const RoadFeed := preload("res://ui/screens/ride/road_feed.gd")
const Controls := preload("res://ui/screens/ride/b2/controls.gd")
const RideOverlay := preload("res://ui/screens/ride/ride_overlay.gd")

## In the last seconds of a step the next one opens.
const CLOSING_S := 10.0
## A repeat of steps no longer than this is one row of the rail.
const SHORT_S := 60.0

var rail := Rail.new()
var power := PowerCard.new()
var vitals := VitalsCard.new()
var graph := Graph.new()
## Where the graph is, in a ride whose graph is the road's.
var road_graph := RoadGraph.new()
var controls := Controls.new()
var pieces: Array[Control] = []
var _shell: Shell
var _set_up: CoreTypes.RideSetup
var _live: CoreTypes.LiveRide
var _road: CoreTypes.RideRoad
## What each piece was last drawn from: only what changes is redrawn.
var _drawn := {}


func _init(behind: WorldSlot, shell: Shell) -> void:
	world = behind
	_shell = shell
	clip_contents = true
	road_graph.visible = false
	pieces = [graph, road_graph, rail, power, vitals, controls]
	for piece in pieces:
		piece.set("panel_colour", world.panel_colour())
		add_child(piece)
	rail.back_wanted.connect(func() -> void: offer_wanted.emit(CoreTypes.Action.BACK))
	rail.minute_wanted.connect(func() -> void: offer_wanted.emit(CoreTypes.Action.EXTEND))
	rail.skip_wanted.connect(func() -> void: offer_wanted.emit(CoreTypes.Action.SKIP))
	controls.pause_wanted.connect(func() -> void:
		offer_wanted.emit(CoreTypes.Action.GO_ON if _offer(CoreTypes.Action.GO_ON) else CoreTypes.Action.PAUSE))
	controls.easier_wanted.connect(func() -> void: offer_wanted.emit(CoreTypes.Action.EASIER))
	controls.harder_wanted.connect(func() -> void: offer_wanted.emit(CoreTypes.Action.HARDER))
	controls.end_wanted.connect(func() -> void: end_wanted.emit())
	controls.shown_changed.connect(func(shown: bool) -> void:
		rail.controls = shown
		_draw_rail(true))
	power.toggle_wanted.connect(toggle_zones)
	resized.connect(_arrange)


func _ready() -> void:
	_arrange()


func show_setup(set_up: Dictionary) -> void:
	_set_up = CoreTypes.RideSetup.new(set_up)
	_drawn.clear()
	_draw_all()


func show_live(live: Dictionary) -> void:
	_live = CoreTypes.LiveRide.new(live)
	_draw_all()
	world.apply(live)


func show_road(road: Dictionary) -> void:
	_road = null if road.is_empty() else CoreTypes.RideRoad.new(road)
	if _road != null:
		RoadFeed.set_road(road_graph, _road)
	_drawn.clear()
	_draw_all()


func show_curve(curve: Dictionary) -> void:
	var heights := PackedFloat32Array()
	var said: Array = [] if curve.is_empty() else curve.heights
	for height: Variant in said:
		heights.append(NAN if height == null else float(height))
	graph.heights = heights
	graph.changed()


func set_stale(stale: bool) -> void:
	for piece in pieces:
		piece.set("faded", stale)
		piece.queue_redraw()
	graph.modulate.a = 0.4 if stale else 1.0
	road_graph.modulate.a = graph.modulate.a


func toggle_zones() -> void:
	by_time = not by_time
	_draw_power(true)


static func place(scene: Dictionary, screen: Vector2, k: float) -> void:
	for piece: Control in scene.values():
		piece.set_scale_factor(k)
	var rail_piece: Control = scene.rail
	rail_piece.position = Vector2(16, 16) * k
	rail_piece.size = Vector2(Rail.WIDTH, rail_piece.design_height()) * k
	var power_piece: Control = scene.power
	power_piece.position = Vector2(16 * k, screen.y - (PowerCard.SIZE.y + 16.0) * k)
	power_piece.size = PowerCard.SIZE * k
	var vitals_piece: Control = scene.vitals
	var tall: float = vitals_piece.design_height()
	vitals_piece.position = Vector2(screen.x - (VitalsCard.SIZE.x + 16.0) * k, screen.y - (tall + 16.0) * k)
	vitals_piece.size = Vector2(VitalsCard.SIZE.x, tall) * k
	var graph_piece: Control = scene.graph
	graph_piece.position = Vector2(0, screen.y - Graph.HEIGHT * k)
	graph_piece.size = Vector2(screen.x, Graph.HEIGHT * k)
	if scene.has("road"):
		var road_piece: Control = scene.road
		road_piece.position = graph_piece.position
		road_piece.size = graph_piece.size
	var controls_piece: Control = scene.controls
	controls_piece.position = Vector2.ZERO
	controls_piece.size = screen
	for piece: Control in scene.values():
		piece.arrange()


func _arrange() -> void:
	if size.x <= 0.0 or size.y <= 0.0:
		return
	var k := minf(size.x / 1920.0, size.y / 1080.0)
	# Zoomed below 100 % the rider asks for smaller; above it the screen is full.
	k *= minf(_shell.zoom_percent() / 100.0, 1.0)
	place({"graph": graph, "road": road_graph, "rail": rail, "power": power, "vitals": vitals, "controls": controls}, size, k)
	var overlay := get_node_or_null("Overlay") as Control
	if overlay:
		overlay.position = Vector2.ZERO
		overlay.size = size
	var foot := 248.0 * k
	world.set_room(Rect2(0, 0, size.x, size.y - foot),
		Rect2((PowerCard.SIZE.x + 16.0) * k, size.y - foot,
			size.x - (PowerCard.SIZE.x + VitalsCard.SIZE.x + 32.0) * k, foot))


func _offer(action: String) -> CoreTypes.Offer:
	if _set_up != null:
		for offer in _set_up.offers:
			if offer.action == action:
				return offer
	return null


## True once for each new value of `key` under `name_of`.
func _is_new(name_of: String, key: Array, anyway := false) -> bool:
	var said := str(key)
	if not anyway and _drawn.get(name_of) == said:
		return false
	_drawn[name_of] = said
	return true


func _draw_all() -> void:
	if _set_up == null or _live == null:
		return
	_draw_rail()
	_draw_power()
	_draw_vitals()
	_draw_graph()
	_draw_controls()


func _closing() -> bool:
	var workout := _set_up.workout
	if workout == null or _live.step == null:
		return false
	var at := int(_live.step)
	var steps := workout.steps
	return at + 1 < steps.size() and _live.step_left != null and _live.step_left.s <= CLOSING_S \
		and steps[at].length.s > SHORT_S


func _draw_rail(anyway := false) -> void:
	if _set_up == null or _live == null:
		return
	var closing := _closing()
	var road := _free_road()
	var key := [_live.step, _live.raw.get("step_left"), _live.raw.get("step_target"), closing, rail.controls,
		null if road == null else [road.gradient_text, road.lap_text, _live.raw.get("elapsed")]]
	if not _is_new("rail", key, anyway):
		return
	var workout := _set_up.workout
	rail.road = null
	if road != null:
		var here := Rail.Road.new()
		here.elapsed = _live.elapsed.text if _live.elapsed != null else ""
		here.lap = "" if road.lap == null else str(int(road.lap) + 1)
		var split := road.gradient_text.rfind(" ")
		here.gradient = road.gradient_text.left(split)
		here.unit = road.gradient_text.substr(split + 1)
		here.ramp = _ramp(road.steepness)
		rail.road = here
	rail.current = null
	rail.rows = []
	rail.more = ""
	if workout != null and _live.step != null:
		var steps := workout.steps
		var at := int(_live.step)
		var step := steps[at]
		var current := Rail.Current.new()
		current.name = step.name
		current.detail = str(_live.step_target) if _live.step_target != null else step.target_text
		current.countdown = _live.step_left.text if _live.step_left != null else ""
		current.progress = float(_live.step_progress) if _live.step_progress != null else 0.0
		if _live.step_elapsed != null and _live.step_length != null:
			current.done_text = "%s of %s" % [_live.step_elapsed.text, _live.step_length.text]
		current.zone = _zone(step.zone)
		rail.current = current
		rail.rows = _rows(workout, at)
		rail.more = _more(rail.rows)
	rail.closing = closing
	rail.closing_left = _live.step_left.s / CLOSING_S if closing else 0.0
	_offered(rail.back, CoreTypes.Action.BACK)
	_offered(rail.minute, CoreTypes.Action.EXTEND)
	var skip := _offer(CoreTypes.Action.SKIP)
	rail.skip_text = skip.label if skip != null else ""
	_offered(rail.skip, CoreTypes.Action.SKIP)
	rail.changed()
	_arrange()


## The button as the core offers it: absent, refused with its sentence, or ready.
func _offered(button: Button, action: String) -> void:
	var offer := _offer(action)
	button.set_meta("offered", offer != null)
	button.disabled = offer != null and offer.refused_text != null
	button.tooltip_text = str(offer.refused_text) if button.disabled else ""


## The road of a ride with no workout: the rail tells of it.
func _free_road() -> CoreTypes.LiveRoad:
	return _live.road if _set_up.workout == null else null


## The climb that is told: coming or ridden.
func _climb() -> CoreTypes.LiveClimb:
	var near: CoreTypes.LiveClimb = null if _live.road == null else _live.road.climb
	return null if near == null or near.stage == CoreTypes.ClimbStage.OVER else near


static func _ramp(steepness: String) -> String:
	return "down" if steepness == CoreTypes.Steepness.DOWNHILL else steepness


static func _zone(zone: Variant) -> int:
	return 0 if zone == null else int(zone)


## The steps to come; what is left of a repeat of short ones is one row.
func _rows(workout: CoreTypes.RideWorkout, at: int) -> Array[Rail.Row]:
	var steps := workout.steps
	var sets := workout.sets
	var rows: Array[Rail.Row] = []
	var i := at + 1
	while i < steps.size():
		var step := steps[i]
		var group: CoreTypes.RideSet = null
		if step.set != null:
			group = sets[int(step.set)]
		# The very next step stands for itself: it is what to get ready for.
		if group != null and i > at + 1 and step.length.s <= SHORT_S and group.last_step > i:
			rows.append(Rail.Row.new(group.text, "", "", _zone(steps[group.first_step].zone)))
			i = group.last_step + 1
			continue
		rows.append(Rail.Row.new(step.name, step.length.text, step.target_text, _zone(step.zone)))
		i += 1
	return rows


static func _more(rows: Array[Rail.Row]) -> String:
	var rest := rows.size() - 3
	if rest <= 0:
		return ""
	if rest == 1:
		var last := rows[-1]
		return "then " + " · ".join(PackedStringArray([last.name, last.length]))
	return "then %d more" % rest


func _draw_power(anyway := false) -> void:
	if _set_up == null or _live == null:
		return
	var times := _live.zone_times
	var key := [_live.power_3s_w, _live.target_w, _live.adherence_text, _live.power_zone, _live.needle,
		_live.target_mark, _live.power_source_text, by_time, _live.raw.get("zone_times") if by_time else null]
	if not _is_new("power", key, anyway):
		return
	power.source = _live.power_source_text
	power.power = Format.whole(_live.power_3s_w)
	power.target = "" if _live.target_w == null else Format.whole(_live.target_w)
	power.adherence = "" if _live.adherence_text == null else str(_live.adherence_text)
	# A word when on target, else by how much it is off.
	power.on_target = _live.adherence is String and _live.adherence == "on_target"
	var zones: Array[PowerCard.Zone] = []
	for band in _set_up.zone_bar:
		zones.append(PowerCard.Zone.new(band.zone, band.start, band.end,
			"" if band.upper_w == null else Format.whole(band.upper_w)))
	power.zones = zones
	power.zone = _zone(_live.power_zone)
	power.needle = -1.0 if _live.needle == null else float(_live.needle)
	power.mark = -1.0 if _live.target_mark == null else float(_live.target_mark)
	power.no_zones = "" if _set_up.no_ftp_text == null else str(_set_up.no_ftp_text)
	power.by_time = by_time
	var spent: Array = []
	for time in times:
		if time.share > 0.0 or time.zone == power.zone:
			spent.append([time.zone, time.share, time.time.text])
	power.times = spent
	power.changed()


func _draw_vitals() -> void:
	var stats: Array = []
	# What the graph or the rail already says is not said again here. A workout
	# has the graph, so a climb near it is told in this line.
	var road := _free_road()
	var climb := _climb() if _set_up.workout != null else null
	var said_below := road != null and (road.lap == null or int(road.lap) == 0)
	if _live.speed_kmh != null:
		stats.append([Format.one_decimal(_live.speed_kmh), "km/h"])
	if _live.distance_m != null and climb == null and not said_below:
		stats.append([Format.one_decimal(float(_live.distance_m) / 1000.0), "km"])
	if _live.climbed_m != null and climb == null:
		stats.append([Format.whole(_live.climbed_m), "m ↑"])
	if _live.gradient_percent != null and road == null:
		var gradient := ["%+.1f" % float(_live.gradient_percent), "%"]
		if _live.road != null:
			gradient.append(Tokens.ramp(_ramp(_live.road.steepness)))
		stats.append(gradient)
	if climb != null:
		stats.append([climb.to_top_text if climb.stage == CoreTypes.ClimbStage.CLIMBING else climb.text, ""])
	var place_line := "" if _live.place_line == null or road != null or climb != null else str(_live.place_line)
	var gears: Variant = _live.raw.get("gears")
	if not _is_new("vitals", [_live.heart_rate, _live.heart_rate_zone, _live.cadence_rpm, stats, place_line, gears]):
		return
	var was := vitals.design_height()
	vitals.heart = Format.whole(_live.heart_rate)
	vitals.heart_zone = _zone(_live.heart_rate_zone)
	vitals.cadence = Format.whole(_live.cadence_rpm)
	vitals.stats = stats
	vitals.place = place_line
	vitals.gears = gears if gears is Dictionary else {}
	vitals.changed()
	if vitals.design_height() != was:
		_arrange()


func _draw_graph() -> void:
	var on_road := _road != null and RoadFeed.shows_road(_live)
	graph.visible = not on_road
	road_graph.visible = on_road
	if on_road:
		if _is_new("road", [_live.raw.get("graph"), _live.road.lap, snappedf(_live.road.lap_distance_m, 0.5),
				_live.road.lap_distance_text, _live.road.to_go_text]):
			RoadFeed.set_live(road_graph, _road, _live)
		return
	var workout := _set_up.workout
	var closing := _closing()
	var elapsed := _live.elapsed.text if _live.elapsed != null else ""
	var remaining := _live.remaining.text if _live.remaining != null else ""
	var now := _live.strip_position if workout != null else 0.0
	if workout != null and _live.graph != null and _live.graph.shows == CoreTypes.GraphShows.WORKOUT:
		var total := maxf(workout.length.s, 1.0)
		graph.window(_live.graph.from / total, _live.graph.to / total)
	else:
		graph.window(0.0, 1.0)
	# The line moves by less than a pixel between two snapshots.
	if not _is_new("graph", [snappedf(now, 0.0005), elapsed, remaining, closing,
			null if workout == null else workout.raw.hash()]):
		return
	var blocks: Array[Graph.Block] = []
	graph.next = -1
	graph.next_text = ""
	if workout != null:
		var steps := workout.steps
		for step in steps:
			var block := Graph.Block.new(step.left, step.right, step.left_height, step.right_height, _zone(step.zone))
			if step.length.s <= SHORT_S:
				block.label = step.target_text.get_slice(" · ", 0)
			blocks.append(block)
		if closing:
			graph.next = int(_live.step) + 1
			graph.next_text = steps[graph.next].target_text
	graph.blocks = blocks
	graph.now = now
	graph.left_figure = elapsed
	graph.left_word = "elapsed" if elapsed else ""
	graph.right_figure = remaining
	graph.right_word = "left" if remaining else ""
	graph.changed()


func _draw_controls() -> void:
	var pause := _offer(CoreTypes.Action.GO_ON)
	if pause == null:
		pause = _offer(CoreTypes.Action.PAUSE)
	var caption := "Intensity %d %%" % _live.intensity_percent
	var gears: Variant = _live.raw.get("gears")
	var shifting := " · ".join(RideOverlay.gear_keys(gears, " ", "ring", "mode"))
	var key := [caption, _set_up.raw.get("offers"), shifting]
	if not _is_new("controls", key):
		return
	controls.caption = caption
	controls.shifting = shifting
	controls.pause.text = pause.label if pause != null else ""
	controls.pause.set_meta("offered", pause != null)
	_offered(controls.easier, CoreTypes.Action.EASIER)
	_offered(controls.harder, CoreTypes.Action.HARDER)
	controls.end.set_meta("offered", _offer(CoreTypes.Action.SAVE) != null)
	controls.changed()
