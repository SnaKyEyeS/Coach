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
const RaceBox := preload("res://ui/screens/ride/b2/race_box.gd")
const RaceTags := preload("res://ui/screens/ride/b2/race_tags.gd")
const RaceFeed := preload("res://ui/screens/ride/race_feed.gd")
const Controls := preload("res://ui/screens/ride/b2/controls.gd")
const RideOverlay := preload("res://ui/screens/ride/ride_overlay.gd")

## In the last seconds of a step the next one opens.
const CLOSING_S := 10.0
## How much higher than in other rides the rider's wheels may sit in a race, in
## design units: with the world's camera moved up and aside, at their usual place
## the bicycle is cut by the foot of the screen and under the road's graph, and
## those just behind are under it too.
const RACE_LIFT := 100.0
## How far above the foot the line that starts a race ends, in design units: in
## the graph's place, which is not drawn until the start. Below every rider and
## every telling of those off the picture.
const START_FOOT := 8.0
## A repeat of steps no longer than this is one row of the rail.
const SHORT_S := 60.0

var rail := Rail.new()
var power := PowerCard.new()
var vitals := VitalsCard.new()
var graph := Graph.new()
## Where the graph is, in a ride whose graph is the road's.
var road_graph := RoadGraph.new()
var controls := Controls.new()
## The pieces of a race, made when a ride first says it is one: the box in the
## rail's place and the names in the world. Null in every other ride.
var race_box: RaceBox
var race_tags: RaceTags
var _race: CoreTypes.RideRace
var _field := {}
## Whether the place behind has been told where the riders are.
var _field_told := false
var pieces: Array[Control] = []
var _shell: Shell
var _set_up: CoreTypes.RideSetup
var _live: CoreTypes.LiveRide
var _road: CoreTypes.RideRoad
## What each piece was last drawn from: only what changes is redrawn.
var _drawn := {}
var _stale := false


func _init(behind: WorldSlot, shell: Shell) -> void:
	world = behind
	_shell = shell
	clip_contents = true
	# A world stands behind the screen already; a road from above is this one's own.
	if behind.get_parent() == null:
		add_child(behind)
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
	# Once, when the ride first says it is a race: the field itself is told when
	# it changes, and an old one told again would hold the riders back.
	if not _field_told:
		_tell_field()


func show_road(road: Dictionary) -> void:
	_road = null if road.is_empty() else CoreTypes.RideRoad.new(road)
	if _road != null:
		RoadFeed.set_road(road_graph, _road)
	_drawn.clear()
	_draw_all()


func show_race(race: Dictionary) -> void:
	_race = null if race.is_empty() else CoreTypes.RideRace.new(race)
	_drawn.clear()
	_draw_all()
	world.set_gantries(RaceFeed.gantries(_race))
	# The jerseys come with the race.
	_tell_field()


func show_field(field: Dictionary) -> void:
	_field = field
	_tell_field()


func _tell_field() -> void:
	if _live != null and _live.race != null:
		var list := RaceFeed.field(_field, _race)
		_field_told = not list.is_empty()
		var width: Variant = _field.get("road_width_m")
		if width != null:
			world.set_road_width(float(width))
		world.set_riders(list)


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
	_stale = stale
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
	if scene.has("race"):
		var race_piece: Control = scene.race
		race_piece.position = Vector2(16, 16) * k
		race_piece.size = Vector2(RaceBox.WIDTH, race_piece.design_height()) * k
		var tags_piece: Control = scene.tags
		tags_piece.position = Vector2.ZERO
		tags_piece.size = screen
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
	var scene := {"graph": graph, "road": road_graph, "rail": rail, "power": power, "vitals": vitals,
		"controls": controls}
	if race_box != null:
		scene.merge({"race": race_box, "tags": race_tags})
	place(scene, size, k)
	var overlay := get_node_or_null("Overlay") as Control
	if overlay:
		overlay.position = Vector2.ZERO
		overlay.size = size
		overlay.set_foot(START_FOOT * k)
	var foot := 248.0 * k
	var lift := RACE_LIFT * k if race_box != null else 0.0
	world.set_room(Rect2(0, 0, size.x, size.y - foot),
		Rect2((PowerCard.SIZE.x + 16.0) * k, size.y - foot,
			size.x - (PowerCard.SIZE.x + VitalsCard.SIZE.x + 32.0) * k, foot - lift))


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
	if _live.race != null:
		_draw_race()
	_draw_rail()
	_draw_power()
	_draw_vitals()
	_draw_graph()
	_draw_controls()


## The pieces of a race, in the order they lie in: the names under the panels,
## the box where the rail stands in a workout.
func _make_race() -> void:
	race_box = RaceBox.new()
	race_tags = RaceTags.new()
	race_tags.locate = _head_of
	race_tags.keep_clear = _names_keep_clear
	for piece: Control in [race_tags, race_box]:
		piece.set("panel_colour", world.panel_colour())
		piece.set("faded", _stale)
		pieces.append(piece)
		add_child(piece)
	move_child(race_tags, graph.get_index())
	move_child(race_box, rail.get_index())
	rail.visible = false
	_arrange()


## A rider's head in the pixels of the names, from the world's behind them.
func _head_of(id: String) -> Variant:
	var head: Variant = world.head_point(id)
	return null if head == null else world.global_position + head - race_tags.global_position


## What the names may not cover, in their pixels.
func _names_keep_clear() -> Array[Rect2]:
	var list: Array[Rect2] = []
	var offset := world.global_position - race_tags.global_position
	for rect in world.keep_clear():
		list.append(Rect2(rect.position + offset, rect.size))
	return list


func _draw_race() -> void:
	if race_box == null:
		_make_race()
	if not _is_new("race", [_live.raw.race, _race == null]):
		return
	var was := race_box.design_height()
	RaceFeed.set_box(race_box, _live.race, _race, world.world_id)
	race_tags.wanted = RaceFeed.tags(_live.race, _race, world.world_id)
	race_tags.changed()
	if race_box.design_height() != was:
		_arrange()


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
		if _live.step_done_text != null:
			current.done_text = str(_live.step_done_text)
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
	# A race has its own box there, and its road is told in the line of numbers.
	return _live.road if _set_up.workout == null and _live.race == null else null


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
	var race := _live.race
	var wheel: CoreTypes.LiveWheel = null if race == null or race.result != null else race.wheel
	# The core may tell no power to hold while he does not hold the wheel; of a
	# wheel that takes more than he has it says that it rides away instead.
	if wheel != null and wheel.hold_power_w == null and not wheel.rides_away:
		wheel = null
	var key := [_live.power_3s_w, _live.target_w, _live.adherence_text, _live.power_zone, _live.needle,
		null if wheel == null else [wheel.hold_power_w, wheel.rides_away_text],
		null if race == null else [race.shelter_fill, race.result != null, race.raw.get("pace")],
		_live.target_mark, _live.power_source_text, by_time, _live.raw.get("zone_times") if by_time else null]
	if not _is_new("power", key, anyway):
		return
	power.source = _live.power_source_text
	power.power = Format.whole(_live.power_3s_w)
	power.target = "" if _live.target_w == null else Format.whole(_live.target_w)
	power.adherence = "" if _live.adherence_text == null else str(_live.adherence_text)
	# A word when on target, else by how much it is off.
	power.on_target = _live.adherence is String and _live.adherence == "on_target"
	power.target_word = "TARGET"
	power.adherence_colour = ""
	# In a race nothing is asked of him but what holds the wheel ahead; of a wheel
	# that takes more than he has, the core's words stand over a dash.
	if wheel != null:
		power.target_word = str(wheel.rides_away_text).to_upper() if wheel.rides_away else "TO HOLD"
		power.target = Format.DASH if wheel.hold_power_w == null else str(wheel.hold_power_w)
		power.adherence = ""
	# How much the others shelter him is a bar, at every moment of a race.
	power.draft = -1.0 if race == null or race.result != null else float(race.shelter_fill)
	# Behind the lead car the pace stands in its place.
	var pace: CoreTypes.LivePace = null if race == null else race.pace
	power.pace = null if pace == null else PowerCard.Pace.new(pace.value, pace.on_pace_from, pace.on_pace_to,
		pace.state != CoreTypes.PaceWord.ON_PACE)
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
	if _live.speed_number_text != null:
		stats.append([str(_live.speed_number_text), "km/h"])
	# In a race the lap and the distance to go tell it.
	if _live.distance_number_text != null and climb == null and not said_below and _live.race == null:
		stats.append([str(_live.distance_number_text), "km"])
	if _live.climbed_m != null and climb == null:
		stats.append([Format.whole(_live.climbed_m), "m ↑"])
	if _live.gradient_percent != null and road == null:
		var gradient := ["%+.1f" % float(_live.gradient_percent), "%"]
		if _live.road != null:
			gradient.append(Tokens.ramp(_ramp(_live.road.steepness)))
		stats.append(gradient)
	if climb != null:
		stats.append([climb.to_top_text if climb.stage == CoreTypes.ClimbStage.CLIMBING else climb.text, ""])
	var place_line := "" if _live.place_line == null or road != null or climb != null or _live.race != null \
		else str(_live.place_line)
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
	# Before a race starts its place is the start line's.
	road_graph.visible = on_road and not (_live.race != null
		and str(_live.raw.get("progress", "")) == CoreTypes.Progress.READY)
	if on_road:
		var race := _live.race
		if _is_new("road", [_live.raw.get("graph"), _live.road.lap, snappedf(_live.road.lap_distance_m, 0.5),
				_live.road.lap_distance_text, _live.road.to_go_text,
				null if race == null else [_live.raw.race.groups, race.result == null, _live.elapsed.text,
					_race == null]]):
			RoadFeed.set_live(road_graph, _road, _live)
			if race != null:
				# The box tells the distance: under the road stands the time.
				road_graph.left_figure = _live.elapsed.text
				road_graph.left_word = "elapsed"
				road_graph.right_figure = ""
				road_graph.right_word = ""
				RaceFeed.set_road(road_graph, race, _race, world.world_id)
				road_graph.queue_redraw()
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
			block.free = step.is_free
			block.has_height = step.has_height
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
