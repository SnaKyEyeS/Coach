extends "res://ui/screens/ride/ride_view.gd"
## Where the pieces of the plain ride screen stand. Design size 1440 by 900; the
## whole is scaled to the window, and the width beyond the design goes to the
## pieces. Over a world the arrangement is `b2/layout.gd`.

const StepHeader := preload("res://ui/screens/ride/step_header.gd")
const NumberTile := preload("res://ui/screens/ride/number_tile.gd")
const SummaryLine := preload("res://ui/screens/ride/ride_summary_line.gd")
const StatRow := preload("res://ui/screens/ride/stat_row.gd")
## How long the row of buttons takes to come and to go.
const FADE_S := 0.15
## The height of the summary line above the head, in design units.
const LINE := 46.0

var header := StepHeader.new()
var heart := NumberTile.new("HEART RATE", "bpm")
var cadence := NumberTile.new("CADENCE", "rpm")
var summary := SummaryLine.new()
var stats := StatRow.new()
var pieces: Array[Control] = []
var k := 1.0
var _rules: Array[ColorRect] = []
var _geared := false


func _init(shell: Shell) -> void:
	super(shell, false)
	for i in 4:
		var rule := UI.rule()
		_rules.append(rule)
		add_child(rule)
	road_graph.boxed = true
	road_graph.margin_left = 30.0
	road_graph.margin_right = 30.0
	controls.fade_s = FADE_S
	# The buttons are over the others, in a band of their own.
	pieces.assign([summary, stats, header, power, heart, cadence, graph, zone_bar, road_graph, controls])
	for piece in pieces:
		add_child(piece)
	resized.connect(_arrange)


func _ready() -> void:
	_arrange()


## A free ride has no workout to draw; its room goes to the numbers.
func show_setup(set_up: Dictionary) -> void:
	super(set_up)
	_arrange()


## Numbers the core no longer confirms are shown faded.
func set_stale(stale: bool) -> void:
	for piece in pieces:
		if piece != controls:
			piece.modulate.a = 0.4 if stale else 1.0


func _shows_workout() -> bool:
	return _set_up.workout != null


func _graph_moved() -> void:
	_arrange()


func _draw_steps() -> void:
	var workout := _set_up.workout
	var now := Steps.current(workout, _live)
	var closing := _closing()
	var left := Steps.closing_left(_live) if closing else 0.0
	var name_said := str(_live.step_name) if _live.step_name != null else _set_up.title
	var detail := str(_live.step_target) if _live.step_target != null \
		else "" if _live.resistance == null or _live.held_kind == CoreTypes.HeldWord.SLOPE \
		else str(_live.resistance)
	var countdown := _live.step_left.text if _live.step_left != null else ""
	if not _is_new("steps", [_live.step, _live.step_text, name_said, detail, _live.target_zone, countdown, closing,
			left, _live.step_progress, _live.step_done_text, null if workout == null else workout.raw.hash()]):
		return
	header.step_text = "" if _live.step_text == null else str(_live.step_text)
	header.step_name = name_said
	header.detail = detail
	header.zone = Steps.zone_of(_live.target_zone)
	header.countdown = countdown
	header.current = now
	header.rows = Steps.rows(workout, _live)
	header.more = Steps.more(header.rows)
	header.closing = closing
	header.closing_left = left
	header.changed()


func _draw_figures() -> void:
	# A ride with gears has a higher tile, which the band must clear.
	if (_live.gears != null) != _geared:
		_geared = _live.gears != null
		_arrange()
	heart.tell(Format.whole(_live.heart_rate), Steps.zone_of(_live.heart_rate_zone))
	cadence.tell(Format.whole(_live.cadence_rpm), 0, _live.gears)
	_draw_summary()
	stats.tell(_cells())


func _draw_summary() -> void:
	var planned := _set_up.planned
	var time := _live.elapsed.text
	if planned != null:
		time += " / " + planned.text
	var groups := [["WORKOUT" if planned != null else "ELAPSED", time]]
	if _live.remaining != null:
		groups.append(["REMAINING", _live.remaining.text])
	if _set_up.ftp_w != null:
		groups.append(["FTP", Format.whole(_set_up.ftp_w, "W")])
	groups.append(["INTENSITY", "%d %%" % _live.intensity_percent])
	summary.tell(_set_up.title, groups)


func _cells() -> Array:
	var list := []
	if _live.speed_number_text != null:
		list.append(["SPEED", str(_live.speed_number_text), "km/h"])
	if _live.distance_number_text != null:
		list.append(["DISTANCE", str(_live.distance_number_text), "km"])
	if _live.climbed_m != null:
		list.append(["CLIMBED", Format.whole(_live.climbed_m), "m"])
	var road := _free_road()
	if road != null:
		var said := _road_gradient(road)
		list.append(["GRADIENT", said[0], said[1], Tokens.ramp(_ramp(road.steepness))])
		if road.lap != null:
			list.append(["LAP", str(int(road.lap) + 1), ""])
	elif _live.road != null:
		var said := _road_gradient(_live.road)
		list.append(["GRADIENT", said[0], said[1], Tokens.ramp(_ramp(_live.road.steepness))])
	if _live.temperature_c != null:
		list.append(["TEMPERATURE", Format.one_decimal(_live.temperature_c), "°C"])
	# The profile of a free ride's road says its climbs; a workout's has no road.
	var climb := _climb() if _set_up.workout != null else null
	if climb != null:
		var said := _told_climb(climb)
		list.append(["CLIMB", said[0], said[1]])
	return list


## The core's words for the climb, set as every cell is where they begin with a
## figure: that large, and what follows it small.
static func _told_climb(climb: CoreTypes.LiveClimb) -> PackedStringArray:
	var said: String = climb.to_top_text if climb.stage == CoreTypes.ClimbStage.CLIMBING else climb.text
	var split := said.find(" ")
	if split > 0 and said.left(split).is_valid_float():
		return [said.left(split), said.substr(split + 1)]
	return [said, ""]


func _place(piece: Control, x: float, y: float, w: float, h: float) -> void:
	piece.position = Vector2(round(x), round(y))
	piece.size = Vector2(round(w), round(h))


func _arrange() -> void:
	if size.x <= 0.0 or size.y <= 0.0:
		return
	# Zoomed below 100 % the rider asks for smaller; above it the screen is full.
	var zoomed := minf(_shell.zoom_percent() / 100.0, 1.0)
	k = minf(size.x / 1440.0, size.y / 900.0) * zoomed
	for piece in pieces:
		if piece != road_graph and piece != controls:
			piece.call(&"set_scale_factor", k)
	var overlay := get_node_or_null("Overlay")
	if overlay:
		_place(overlay, 0, 0, size.x, size.y)
		# Under the head, which says how far through the step he is: an alert lies
		# on the profile and moves nothing.
		overlay.call(&"set_banner_top", (LINE + StepHeader.HEIGHT + 4.0) * k)
	_arrange_plain(size.x, size.y, minf(size.x / 1920.0, size.y / 1080.0) * zoomed)


## `buttons_k` is the buttons' scale, the same as over a world, so that they are as
## large and as far from the window's edges.
func _arrange_plain(w: float, h: float, buttons_k: float) -> void:
	var line_height := LINE * k
	var head := StepHeader.HEIGHT * k
	var tiles := 215.0 * k
	var bar := (10.0 + zone_bar.design_height() + 16.0) * k
	var footer := 76.0 * k
	# The profile takes what height is left, up to a limit; the tiles the rest.
	var left := h - line_height - head - tiles - bar - footer
	var drawn := _set_up != null and _set_up.workout != null or road_graph.visible
	var profile := clampf(left, 60.0 * k, 230.0 * k) if drawn else 0.0
	# Where the profile ends, or the head without one; under it the band of the
	# buttons, which nothing else stands in. The figures stand under the band.
	var under := 0.0 if profile <= 0.0 else 8.0 * k if road_graph.visible else 16.0 * k
	controls.set_scale_factor(buttons_k)
	var band := controls.height() + 8.0 * buttons_k
	# What the higher of the figures lacks under the band is taken from the profile.
	var high := (262.0 if _geared else 215.0) * k
	var lacking := high - (tiles + maxf(left - profile, 0.0) - band + under)
	if profile > 0.0 and lacking > 0.0:
		profile = maxf(profile - lacking, 60.0 * k)
	tiles += maxf(left - profile, 0.0)
	_place(summary, 0, 0, w, line_height)
	_place(header, 0, line_height, w, head)
	_place(graph, 30.0 * k, line_height + head - 8.0 * k, w - 60.0 * k, maxf(profile - 8.0 * k, 0.0))
	var top := line_height + head + profile
	if road_graph.visible:
		road_graph.set_scale_factor(maxf(profile - 8.0 * k, 0.0) / RoadGraph.HEIGHT)
		_place(road_graph, 30.0 * k, line_height + head, w - 60.0 * k, profile - 8.0 * k)
	var band_top := top - under
	var foot := top + tiles
	top = band_top + band
	tiles = foot - top
	var first := w * 0.46
	var other := w * 0.27
	_place(power, 0, top, first, tiles)
	_place(heart, first, top, other, tiles)
	_place(cadence, first + other, top, w - first - other, tiles)
	_place(zone_bar, 0, top + tiles, w, bar)
	_place(stats, 0, h - footer, w, footer)
	_place(_rules[0], 0, top, w, 1)
	_place(_rules[1], 0, top + tiles, w, 1)
	_place(_rules[2], first, top, 1, tiles)
	_place(_rules[3], first + other, top, 1, tiles)
	var edge := 30.0 * k
	controls.row = Rect2(Vector2(edge, band_top) / buttons_k, Vector2(w - 2.0 * edge, band) / buttons_k)
	controls.arrange()
	_place(controls, 0, 0, w, h)
