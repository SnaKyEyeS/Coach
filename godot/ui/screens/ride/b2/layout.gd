extends "res://ui/screens/ride/ride_view.gd"
## The ride over a world, as the approved mock-up B2: the rail of steps at the
## top left, power at the bottom left, heart rate and cadence at the bottom
## right, the workout with the power ridden between them, and controls that come
## with the mouse. This is the one place that reads the core's states for these
## pieces, which take plain values.

const Rail := preload("res://ui/screens/ride/b2/rail.gd")
const VitalsCard := preload("res://ui/screens/ride/b2/vitals_card.gd")
const RaceBox := preload("res://ui/screens/ride/b2/race_box.gd")
const RaceTags := preload("res://ui/screens/ride/b2/race_tags.gd")
const RaceFeed := preload("res://ui/screens/ride/race_feed.gd")
const RideOverlay := preload("res://ui/screens/ride/ride_overlay.gd")

## How much higher than in other rides the rider's wheels may sit in a race, in
## design units: with the world's camera moved up and aside, at their usual place
## the bicycle is cut by the foot of the screen and under the road's graph, and
## those just behind are under it too.
const RACE_LIFT := 100.0
## How far above the foot the line that starts a race ends, in design units: in
## the graph's place, which is not drawn until the start. Below every rider and
## every telling of those off the picture.
const START_FOOT := 8.0
var rail := Rail.new()
var vitals := VitalsCard.new()
## The pieces of a race, made when a ride first says it is one: the box in the
## rail's place and the names in the world. Null in every other ride.
var race_box: RaceBox
var race_tags: RaceTags
var _race: CoreTypes.RideRace
var _field := {}
## Whether the place behind has been told where the riders are.
var _field_told := false
var _stale := false
var pieces: Array[Control] = []


func _init(behind: WorldSlot, shell: Shell) -> void:
	super(shell, true)
	world = behind
	# A world stands behind the screen already; a road from above is this one's own.
	if behind.get_parent() == null:
		add_child(behind)
	pieces = [graph, road_graph, rail, power, zone_bar, vitals, controls]
	for piece in pieces:
		piece.set("panel_colour", world.panel_colour())
		add_child(piece)
	controls.shown_changed.connect(func(shown: bool) -> void:
		rail.controls = shown
		_draw_steps(true))
	resized.connect(_arrange)


func _ready() -> void:
	_arrange()


func show_live(live: Dictionary) -> void:
	super(live)
	world.apply(live)
	# Once, when the ride first says it is a race: the field itself is told when
	# it changes, and an old one told again would hold the riders back.
	if not _field_told:
		_tell_field()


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


func set_stale(stale: bool) -> void:
	for piece in pieces:
		# The zone bar is not drawn again with every snapshot: only when what it
		# shows changes.
		if piece == zone_bar and zone_bar.faded == stale:
			continue
		piece.set("faded", stale)
		piece.queue_redraw()
	_stale = stale
	graph.modulate.a = 0.4 if stale else 1.0
	road_graph.modulate.a = graph.modulate.a


static func place(scene: Dictionary, screen: Vector2, k: float) -> void:
	for piece: Control in scene.values():
		piece.set_scale_factor(k)
	var rail_piece: Control = scene.rail
	rail_piece.position = Vector2(16, 16) * k
	rail_piece.size = Vector2(Rail.WIDTH, rail_piece.design_height()) * k
	var power_piece: Control = scene.power
	power_piece.position = Vector2(16 * k, screen.y - (PowerCard.SIZE.y + 16.0) * k)
	power_piece.size = PowerCard.SIZE * k
	var bar_piece: Control = scene.bar
	# It lies on the whole card and draws in the card's measures, so that it is
	# rounded to pixels as the card is.
	bar_piece.set("card_top", PowerCard.BAR_AT.position.y)
	bar_piece.position = power_piece.position
	bar_piece.size = power_piece.size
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
	var scene := {"graph": graph, "road": road_graph, "rail": rail, "power": power, "bar": zone_bar,
		"vitals": vitals, "controls": controls}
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


func _draw_all() -> void:
	if _set_up != null and _live != null and _live.race != null:
		_draw_race()
	super()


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


func _draw_steps(anyway := false) -> void:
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
		var said := _road_gradient(road)
		here.gradient = said[0]
		here.unit = said[1]
		here.ramp = _ramp(road.steepness)
		rail.road = here
	rail.current = Steps.current(workout, _live)
	rail.rows = Steps.rows(workout, _live)
	rail.more = Steps.more(rail.rows)
	rail.closing = closing
	rail.closing_left = Steps.closing_left(_live) if closing else 0.0
	rail.changed()
	_arrange()


func _race_key() -> Variant:
	var race := _live.race
	if race == null:
		return null
	var wheel := _wheel()
	return [null if wheel == null else [wheel.hold_power_w, wheel.rides_away_text], race.shelter_fill,
		race.result != null, race.raw.get("pace")]


## The wheel he is to hold, as the core tells it; null if it tells none.
func _wheel() -> CoreTypes.LiveWheel:
	var race := _live.race
	var wheel: CoreTypes.LiveWheel = null if race == null or race.result != null else race.wheel
	# The core may tell no power to hold while he does not hold the wheel; of a
	# wheel that takes more than he has it says that it rides away instead.
	return null if wheel != null and wheel.hold_power_w == null and not wheel.rides_away else wheel


func _draw_race_power() -> void:
	var race := _live.race
	var wheel := _wheel()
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


func _draw_figures() -> void:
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
	if _live.road != null and road == null:
		var gradient := Array(_road_gradient(_live.road))
		gradient.append(Tokens.ramp(_ramp(_live.road.steepness)))
		stats.append(gradient)
	if climb != null:
		stats.append([climb.to_top_text if climb.stage == CoreTypes.ClimbStage.CLIMBING else climb.text, ""])
	var place_line := "" if _live.place_line == null or road != null or climb != null or _live.race != null \
		else str(_live.place_line)
	var gears: Variant = _live.raw.get("gears")
	var temperature := "" if _live.temperature_c == null else Format.one_decimal(_live.temperature_c) + " °C"
	if not _is_new("vitals", [_live.heart_rate, _live.heart_rate_zone, _live.cadence_rpm, stats, temperature,
			place_line, gears]):
		return
	var was := vitals.design_height()
	vitals.heart = Format.whole(_live.heart_rate)
	vitals.heart_zone = Steps.zone_of(_live.heart_rate_zone)
	vitals.cadence = Format.whole(_live.cadence_rpm)
	vitals.stats = stats
	vitals.temperature = temperature
	vitals.place = place_line
	vitals.gears = gears if gears is Dictionary else {}
	vitals.changed()
	if vitals.design_height() != was:
		_arrange()


func _graph_ends(elapsed: String, remaining: String) -> void:
	graph.left_figure = elapsed
	# What is planned follows the time ridden, in a ride that has a planned length.
	var of_planned: Variant = _set_up.planned_of_text
	graph.left_word = "" if not elapsed else "elapsed" if of_planned == null else str(of_planned)
	graph.right_figure = remaining
	graph.right_word = "left" if remaining else ""


## Before a race starts its place is the start line's.
func _road_may_show() -> bool:
	return not (_live.race != null and str(_live.raw.get("progress", "")) == CoreTypes.Progress.READY)


func _road_race_key() -> Variant:
	var race := _live.race
	return null if race == null else [_live.raw.race.groups, race.result == null, _live.elapsed.text, _race == null]


func _draw_road_race() -> void:
	var race := _live.race
	if race == null:
		return
	# The box tells the distance: under the road stands the time.
	road_graph.left_figure = _live.elapsed.text
	road_graph.left_word = "elapsed"
	road_graph.right_figure = ""
	road_graph.right_word = ""
	RaceFeed.set_road(road_graph, race, _race, world.world_id)
	road_graph.queue_redraw()
