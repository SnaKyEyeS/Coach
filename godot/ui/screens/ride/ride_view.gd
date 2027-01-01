extends Control
## What the two arrangements of the ride share: the plain one and the one over a
## world. The parts both have (the power, the zone bar, the workout's profile, the
## road's and the buttons) are made and told here, from the core's states read
## through the typed layer; an arrangement places them and adds its own. Nothing
## is computed, and a part is told only when what it shows has changed.

## A button was pressed: a word of `CoreTypes.Action`.
signal offer_wanted(action: String)
## The rider asks how to end the ride.
signal end_wanted

const PowerCard := preload("res://ui/screens/ride/b2/power_card.gd")
const Graph := preload("res://ui/screens/ride/b2/graph.gd")
const RoadGraph := preload("res://ui/screens/ride/b2/road_graph.gd")
const RoadFeed := preload("res://ui/screens/ride/road_feed.gd")
const Controls := preload("res://ui/screens/ride/b2/controls.gd")
const Steps := preload("res://ui/screens/ride/parts/steps.gd")
const RideKeys := preload("res://ui/screens/ride/parts/ride_keys.gd")

## The place behind, if there is one.
var world: WorldSlot
## Whether the zones are shown as time spent in each.
var by_time := false

var power := PowerCard.new()
var zone_bar: ZoneBar
var graph := Graph.new()
## The profile of the road, where the workout's would be.
var road_graph := RoadGraph.new()
var controls: Controls

var _shell: Shell
var _set_up: CoreTypes.RideSetup
var _live: CoreTypes.LiveRide
var _road: CoreTypes.RideRoad
## What each part was last told from: only what changes is redrawn.
var _drawn := {}


func _init(shell: Shell, over_world: bool) -> void:
	_shell = shell
	clip_contents = true
	power.page = not over_world
	graph.page = not over_world
	if not over_world:
		graph.margin_left = 0.0
		graph.margin_right = 0.0
	zone_bar = ZoneBar.new(over_world)
	controls = Controls.new(not over_world)
	road_graph.visible = false
	zone_bar.toggled.connect(func() -> void:
		by_time = zone_bar.by_time
		_draw_zones(true))
	controls.pause_wanted.connect(func() -> void:
		offer_wanted.emit(CoreTypes.Action.GO_ON if _offer(CoreTypes.Action.GO_ON) else CoreTypes.Action.PAUSE))
	controls.easier_wanted.connect(func() -> void: offer_wanted.emit(CoreTypes.Action.EASIER))
	controls.harder_wanted.connect(func() -> void: offer_wanted.emit(CoreTypes.Action.HARDER))
	controls.back_wanted.connect(func() -> void: offer_wanted.emit(CoreTypes.Action.BACK))
	controls.minute_wanted.connect(func() -> void: offer_wanted.emit(CoreTypes.Action.EXTEND))
	controls.skip_wanted.connect(func() -> void: offer_wanted.emit(CoreTypes.Action.SKIP))
	controls.end_wanted.connect(func() -> void: end_wanted.emit())


func show_setup(set_up: Dictionary) -> void:
	_set_up = CoreTypes.RideSetup.new(set_up)
	_drawn.clear()
	_draw_all()


func show_live(live: Dictionary) -> void:
	_live = CoreTypes.LiveRide.new(live)
	_draw_all()


## The content of `ride_road.road`, or {} while there is none.
func show_road(road: Dictionary) -> void:
	_road = null if road.is_empty() else CoreTypes.RideRoad.new(road)
	if _road != null:
		RoadFeed.set_road(road_graph, _road)
	_drawn.clear()
	_draw_all()


## The content of `ride_curve.ride`, or {} while there is none: the power ridden.
func show_curve(curve: Dictionary) -> void:
	var heights := PackedFloat32Array()
	var said: Array = [] if curve.is_empty() else curve.heights
	for height: Variant in said:
		heights.append(NAN if height == null else float(height))
	graph.heights = heights
	graph.changed()


## The content of `ride_race.race`, or {} in a ride that is no race.
func show_race(_told: Dictionary) -> void:
	pass


## The content of `race_field`: where the riders of a race are.
func show_field(_field: Dictionary) -> void:
	pass


## Numbers the core no longer confirms are shown faded.
func set_stale(_stale: bool) -> void:
	pass


func toggle_zones() -> void:
	by_time = not by_time
	zone_bar.by_time = by_time
	_draw_zones(true)


func _draw_all() -> void:
	if _set_up == null or _live == null:
		return
	_draw_steps()
	_draw_power()
	_draw_zones()
	_draw_figures()
	_draw_graph()
	_draw_controls()


## The step and what comes after it.
func _draw_steps() -> void:
	pass


## Heart rate, cadence and the other numbers.
func _draw_figures() -> void:
	pass


## True once for each new value of `key` under `name_of`.
func _is_new(name_of: String, key: Array, anyway := false) -> bool:
	var said := str(key)
	if not anyway and _drawn.get(name_of) == said:
		return false
	_drawn[name_of] = said
	return true


func _offer(action: String) -> CoreTypes.Offer:
	if _set_up != null:
		for offer in _set_up.offers:
			if offer.action == action:
				return offer
	return null


## The button as the core offers it: absent, refused with its sentence, or ready.
func _offered(button: Button, action: String) -> void:
	var offer := _offer(action)
	button.set_meta("offered", offer != null)
	button.disabled = offer != null and offer.refused_text != null
	button.tooltip_text = str(offer.refused_text) if button.disabled else ""


func _closing() -> bool:
	return Steps.closing(_set_up.workout, _live)


## The road of a ride with no workout.
func _free_road() -> CoreTypes.LiveRoad:
	# A race has its own box, and its road is told in the line of numbers.
	return _live.road if _set_up.workout == null and _live.race == null else null


## The climb that is told: coming or ridden.
func _climb() -> CoreTypes.LiveClimb:
	var near: CoreTypes.LiveClimb = null if _live.road == null else _live.road.climb
	return null if near == null or near.stage == CoreTypes.ClimbStage.OVER else near


static func _ramp(steepness: String) -> String:
	return "down" if steepness == CoreTypes.Steepness.DOWNHILL else steepness


## The road's gradient as the core writes it, its number and its unit apart.
static func _road_gradient(road: CoreTypes.LiveRoad) -> PackedStringArray:
	var split := road.gradient_text.rfind(" ")
	return [road.gradient_text.left(split), road.gradient_text.substr(split + 1)]


## The gradient of a ride that tells one without a road's sentence, likewise.
func _told_gradient() -> PackedStringArray:
	return ["%+.1f" % float(_live.gradient_percent), "%"]


## What a race adds to the power display's key and to the display.
func _race_key() -> Variant:
	return null


func _draw_race_power() -> void:
	power.draft = -1.0
	power.pace = null


func _draw_power(anyway := false) -> void:
	if _set_up == null or _live == null:
		return
	var key := [_live.power_3s_w, _live.target_w, _live.adherence_text, _live.adherence, _live.target_zone,
		_live.power_source_text, _race_key()]
	if not _is_new("power", key, anyway):
		return
	power.source = _live.power_source_text
	power.power = Format.whole(_live.power_3s_w)
	power.target = "" if _live.target_w == null else Format.whole(_live.target_w)
	power.target_zone = Steps.zone_of(_live.target_zone)
	power.adherence = "" if _live.adherence_text == null else str(_live.adherence_text)
	# A word when on target, else by how much it is off.
	power.on_target = _live.adherence is String and _live.adherence == "on_target"
	power.target_word = "TARGET"
	power.adherence_colour = ""
	_draw_race_power()
	power.changed()


func _draw_zones(anyway := false) -> void:
	if _set_up == null or _live == null:
		return
	var no_zones := "" if _set_up.no_ftp_text == null else str(_set_up.no_ftp_text)
	var key := [_live.power_zone, _live.needle, _live.target_mark, no_zones, by_time,
		_live.raw.get("zone_times") if by_time else null]
	if not _is_new("zones", key, anyway):
		return
	var zones: Array[ZoneBar.Zone] = []
	for band in _set_up.zone_bar:
		zones.append(ZoneBar.Zone.new(band.zone, band.start, band.end,
			"" if band.upper_w == null else Format.whole(band.upper_w)))
	zone_bar.zones = zones
	zone_bar.zone = Steps.zone_of(_live.power_zone)
	zone_bar.needle = -1.0 if _live.needle == null else float(_live.needle)
	zone_bar.mark = -1.0 if _live.target_mark == null else float(_live.target_mark)
	zone_bar.no_zones = no_zones
	zone_bar.by_time = by_time
	var spent: Array = []
	for time in _live.zone_times:
		if time.share > 0.0 or time.zone == zone_bar.zone:
			spent.append([time.zone, time.share, time.time.text])
	zone_bar.times = spent
	zone_bar.changed()
	zone_bar.aim()


## Whether the workout's profile has a place when the road's does not take it.
func _shows_workout() -> bool:
	return true


## Whether the road's graph may be drawn now.
func _road_may_show() -> bool:
	return true


func _draw_graph() -> void:
	var on_road := _road != null and RoadFeed.shows_road(_live)
	var workout := _set_up.workout
	var was := [graph.visible, road_graph.visible]
	graph.visible = not on_road and _shows_workout()
	road_graph.visible = on_road and _road_may_show()
	if was != [graph.visible, road_graph.visible]:
		_graph_moved()
	if on_road:
		_draw_road()
		return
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
			var block := Graph.Block.new(step.left, step.right, step.left_height, step.right_height,
				Steps.zone_of(step.zone))
			block.free = step.is_free
			block.has_height = step.has_height
			if step.length.s <= Steps.SHORT_S:
				block.label = step.target_text.get_slice(" · ", 0)
			blocks.append(block)
		if closing:
			graph.next = int(_live.step) + 1
			graph.next_text = steps[graph.next].target_text
	graph.blocks = blocks
	graph.now = now
	_graph_ends(elapsed, remaining)
	graph.changed()


## The times under the ends of the profile.
func _graph_ends(_elapsed: String, _remaining: String) -> void:
	pass


## One of the two profiles has come or gone.
func _graph_moved() -> void:
	pass


## What a race changes of the road's graph: its key, and the graph once told.
func _road_race_key() -> Variant:
	return null


func _draw_road_race() -> void:
	pass


func _draw_road() -> void:
	if _is_new("road", [_live.raw.get("graph"), _live.road.lap, snappedf(_live.road.lap_distance_m, 0.5),
			_live.road.lap_distance_text, _live.road.to_go_text, _road_race_key()]):
		RoadFeed.set_live(road_graph, _road, _live)
		_draw_road_race()


func _draw_controls() -> void:
	var pause := _offer(CoreTypes.Action.GO_ON)
	if pause == null:
		pause = _offer(CoreTypes.Action.PAUSE)
	var caption := "Intensity %d %%" % _live.intensity_percent
	var shifting := " · ".join(RideKeys.gear_keys(_live.gears, " ", "ring", "mode"))
	var workout := _set_up.workout
	var has_step := workout != null and _live.step != null
	var has_next := has_step and int(_live.step) + 1 < workout.steps.size()
	var closing := _closing()
	if not _is_new("controls", [caption, _set_up.raw.get("offers"), shifting, has_step, has_next, closing]):
		return
	controls.caption = caption
	controls.shifting = shifting
	controls.has_step = has_step
	controls.has_next = has_next
	controls.closing = closing
	controls.pause.text = pause.label if pause != null else ""
	controls.pause.set_meta("offered", pause != null)
	_offered(controls.easier, CoreTypes.Action.EASIER)
	_offered(controls.harder, CoreTypes.Action.HARDER)
	_offered(controls.back, CoreTypes.Action.BACK)
	_offered(controls.minute, CoreTypes.Action.EXTEND)
	var skip := _offer(CoreTypes.Action.SKIP)
	controls.skip_text = skip.label if skip != null else ""
	_offered(controls.skip, CoreTypes.Action.SKIP)
	controls.end.set_meta("offered", _offer(CoreTypes.Action.SAVE) != null)
	controls.changed()
