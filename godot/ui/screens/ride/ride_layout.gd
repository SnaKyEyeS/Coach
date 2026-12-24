extends "res://ui/screens/ride/ride_view.gd"
## Where the pieces of the plain ride screen stand. Design size 1440 by 900; the
## whole is scaled to the window, and the width beyond the design goes to the
## pieces. Over a world the arrangement is `b2/layout.gd`.

const StepHeader := preload("res://ui/screens/ride/step_header.gd")
const PowerTile := preload("res://ui/screens/ride/power_tile.gd")
const NumberTile := preload("res://ui/screens/ride/number_tile.gd")
const SummaryLine := preload("res://ui/screens/ride/ride_summary_line.gd")
const StatRow := preload("res://ui/screens/ride/stat_row.gd")
const RoadGraph := preload("res://ui/screens/ride/b2/road_graph.gd")
const RoadFeed := preload("res://ui/screens/ride/road_feed.gd")

var header: RideWidget = StepHeader.new()
var power: RideWidget = PowerTile.new()
var heart: RideWidget = NumberTile.new("HEART RATE", "bpm", "heart_rate", "heart_rate_zone")
var cadence: RideWidget = NumberTile.new("CADENCE", "rpm", "cadence_rpm")
var zone_bar := ZoneBar.new()
var strip := ProfileStrip.new()
var summary: RideWidget = SummaryLine.new()
var stats: RideWidget = StatRow.new()
## The profile of a route ridden without a world, where a workout's would be.
var road_graph := RoadGraph.new()
var _road: CoreTypes.RideRoad
var pieces: Array[RideWidget] = []
var k := 1.0
var _shell: Shell
## A free ride has no workout to draw; its room goes to the numbers.
var _has_profile := true
var _rules: Array[ColorRect] = []


func _init(shell: Shell) -> void:
	_shell = shell
	clip_contents = true
	for i in 4:
		var rule := UI.rule()
		_rules.append(rule)
		add_child(rule)
	strip.fades = true
	pieces.assign([summary, stats, header, power, heart, cadence, strip, zone_bar])
	for piece in pieces:
		add_child(piece)
	road_graph.boxed = true
	road_graph.margin_left = 30.0
	road_graph.margin_right = 30.0
	road_graph.visible = false
	add_child(road_graph)
	resized.connect(_arrange)


func _ready() -> void:
	_arrange()


func show_setup(set_up: Dictionary) -> void:
	_has_profile = not (set_up.get("strip", []) as Array).is_empty()
	for piece in pieces:
		piece.show_setup(set_up)
	zone_bar.by_time = by_time
	_arrange()


func show_live(live: Dictionary) -> void:
	for piece in pieces:
		piece.show_live(live)
	by_time = zone_bar.by_time
	var now := CoreTypes.LiveRide.new(live)
	# A workout on a route keeps its own profile.
	var on_road := _road != null and not _has_profile and RoadFeed.shows_road(now)
	if on_road:
		RoadFeed.set_live(road_graph, _road, now)
	if road_graph.visible != on_road:
		road_graph.visible = on_road
		_arrange()


func show_road(road: Dictionary) -> void:
	_road = null if road.is_empty() else CoreTypes.RideRoad.new(road)
	if _road != null:
		RoadFeed.set_road(road_graph, _road)


func toggle_zones() -> void:
	zone_bar.toggle()
	by_time = zone_bar.by_time


## Numbers the core no longer confirms are shown faded.
func set_stale(stale: bool) -> void:
	for piece in pieces:
		piece.modulate.a = 0.4 if stale else 1.0
	road_graph.modulate.a = 0.4 if stale else 1.0


func _place(piece: Control, x: float, y: float, w: float, h: float) -> void:
	piece.position = Vector2(round(x), round(y))
	piece.size = Vector2(round(w), round(h))


func _arrange() -> void:
	if size.x <= 0.0 or size.y <= 0.0:
		return
	k = minf(size.x / 1440.0, size.y / 900.0)
	# Zoomed below 100 % the rider asks for smaller; above it the screen is full.
	k *= minf(_shell.zoom_percent() / 100.0, 1.0)
	for piece in pieces:
		piece.set_scale_factor(k)
	var overlay := get_node_or_null("Overlay")
	if overlay:
		_place(overlay, 0, 0, size.x, size.y)
	_arrange_plain(size.x, size.y)


func _arrange_plain(w: float, h: float) -> void:
	var line_height := 46.0 * k
	var head := 112.0 * k
	var tiles := 215.0 * k
	var bar := (10.0 + zone_bar.design_height() + 16.0) * k
	var footer := 76.0 * k
	# The profile takes what height is left, up to a limit; the tiles the rest.
	var left := h - line_height - head - tiles - bar - footer
	var profile := clampf(left, 60.0 * k, 230.0 * k) if _has_profile or road_graph.visible else 0.0
	tiles += maxf(left - profile, 0.0)
	_place(summary, 0, 0, w, line_height)
	_place(header, 0, line_height, w, head)
	_place(strip, 30.0 * k, line_height + head + 8.0 * k, w - 60.0 * k, maxf(profile - 24.0 * k, 0.0))
	var top := line_height + head + profile
	if road_graph.visible:
		road_graph.set_scale_factor(maxf(profile - 8.0 * k, 0.0) / RoadGraph.HEIGHT)
		_place(road_graph, 30.0 * k, line_height + head, w - 60.0 * k, profile - 8.0 * k)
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
