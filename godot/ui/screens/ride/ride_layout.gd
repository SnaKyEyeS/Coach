extends Control
## Where the pieces of the ride screen stand. Design size 1440 by 900 (plain) or
## 1440 by 810 (over the world); the whole is scaled to the window, and the
## width beyond the design goes to the pieces.
##
## Over a world there are two arrangements. The default is that of the mock-up
## `RideWorld.dc.html`. The compact one is what the art review of the worlds
## proposes, for the owner to choose: only the clock at the top, power at one
## side, heart rate and cadence together at the other, and the step with the
## workout at the foot.

const StepHeader := preload("res://ui/screens/ride/step_header.gd")
const PowerTile := preload("res://ui/screens/ride/power_tile.gd")
const NumberTile := preload("res://ui/screens/ride/number_tile.gd")
const SummaryLine := preload("res://ui/screens/ride/ride_summary_line.gd")
const StatRow := preload("res://ui/screens/ride/stat_row.gd")
const WorldClock := preload("res://ui/screens/ride/world_clock.gd")
const WorldLine := preload("res://ui/screens/ride/world_line.gd")

## In the compact arrangement, in design units: the margin, and the sizes of the panels.
const EDGE := 16.0
const CLOCK := Vector2(345, 96)
const SIDE := Vector2(433, 136)
const LINE := 40.0

var has_world := false
var compact := false
var header: RideWidget
var power: RideWidget = PowerTile.new()
var heart: RideWidget = NumberTile.new("HEART RATE", "bpm", "heart_rate", "heart_rate_zone")
var cadence: RideWidget = NumberTile.new("CADENCE", "rpm", "cadence_rpm")
var zone_bar := ZoneBar.new()
var strip := ProfileStrip.new()
var summary: RideWidget
var stats: RideWidget
var line: RideWidget
var world: WorldSlot
var pieces: Array[RideWidget] = []
var k := 1.0
var _shell: Shell
## The panels over a world: those of the pieces that have their own, and those
## several pieces share (the foot; in the compact arrangement the right side).
var _frames := {}
var _shared: Array[Panel] = []
## A free ride has no workout to draw; its room goes to the numbers.
var _has_profile := true
var _rules: Array[ColorRect] = []


## The project setting `coach/world_layout`, or `-- --world-layout=compact`.
static func wanted_compact() -> bool:
	var wanted := str(ProjectSettings.get_setting("coach/world_layout", "approved"))
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--world-layout="):
			wanted = argument.trim_prefix("--world-layout=")
	return wanted == "compact"


func _init(set_up: Dictionary, behind: WorldSlot, shell: Shell, in_compact := false) -> void:
	world = behind
	has_world = world != null
	compact = has_world and in_compact
	_shell = shell
	clip_contents = true
	_has_profile = not (set_up.get("strip", []) as Array).is_empty()
	var colour := world.panel_colour() if has_world else Color.TRANSPARENT
	var edge := Tokens.c("world_edge") if has_world and world.is_tinted() else Tokens.c("line")
	if has_world:
		header = WorldClock.new() if compact else StepHeader.new()
		if compact:
			line = WorldLine.new()
			line.place = world.title
			pieces.append(line)
		else:
			header.place = world.title
		for i in 2 if compact else 1:
			_shared.append(_panel(colour, edge))
	else:
		header = StepHeader.new()
		summary = SummaryLine.new()
		stats = StatRow.new()
		pieces.append_array([summary, stats])
		for i in 4:
			var rule := UI.rule()
			_rules.append(rule)
			add_child(rule)
		strip.fades = true
	pieces.append_array([header, power, heart, cadence, strip, zone_bar])
	var framed: Array = [] if not has_world else [header, power] if compact else [header, power, heart, cadence]
	for piece in framed:
		_frames[piece] = _panel(colour, edge)
	for piece in pieces:
		piece.floating = has_world and piece in [header, power, heart, cadence, line]
		piece.small = compact and piece in [power, heart, cadence]
		if not piece.get_parent():
			add_child(piece)
		piece.show_setup(set_up)
	if has_world:
		zone_bar.bar_height = 36.0
		zone_bar.label_gap = 8.0
		zone_bar.label_size = 13
	resized.connect(_arrange)


func _panel(colour: Color, edge: Color) -> Panel:
	var panel := Panel.new()
	panel.mouse_filter = Control.MOUSE_FILTER_IGNORE
	panel.add_theme_stylebox_override("panel", ThemeBuilder.box(colour, edge, 12))
	add_child(panel)
	return panel


func _ready() -> void:
	_arrange()


func show_live(live: Dictionary) -> void:
	for piece in pieces:
		piece.show_live(live)
	if world:
		world.apply(live)


## Numbers the core no longer confirms are shown faded.
func set_stale(stale: bool) -> void:
	for piece in pieces:
		piece.modulate.a = 0.4 if stale else 1.0


func _place(piece: Control, x: float, y: float, w: float, h: float) -> void:
	for one: Control in [piece, _frames.get(piece)]:
		if one:
			one.position = Vector2(round(x), round(y))
			one.size = Vector2(round(w), round(h))


func _arrange() -> void:
	if size.x <= 0.0 or size.y <= 0.0:
		return
	var design := Vector2(1440, 810 if has_world else 900)
	k = minf(size.x / design.x, size.y / design.y)
	# Zoomed below 100 % the rider asks for smaller; above it the screen is full.
	k *= minf(_shell.zoom_percent() / 100.0, 1.0)
	for piece in pieces:
		piece.set_scale_factor(k)
	var overlay := get_node_or_null("Overlay")
	if overlay:
		_place(overlay, 0, 0, size.x, size.y)
	if has_world:
		_arrange_world(size.x, size.y)
	else:
		_arrange_plain(size.x, size.y)


func _arrange_world(w: float, h: float) -> void:
	if compact:
		_arrange_compact(w, h)
		return
	var m := EDGE * k
	var head := minf(900.0 * k, w - 2 * m)
	var tall: float = header.design_height() * k
	_place(header, (w - head) / 2.0, m, head, tall)
	var bar := 117.0 * k
	var bar_top := h - m - bar
	_place(_shared[0], m, bar_top, w - 2 * m, bar)
	_place(zone_bar, m, bar_top, w - 2 * m, (10.0 + zone_bar.design_height()) * k)
	_place(strip, m + 24.0 * k, bar_top + bar - (10.0 + 28.0) * k, w - 2 * m - 48.0 * k, 28.0 * k)
	var tile_top := h - 148.0 * k - 170.0 * k
	_place(power, m, tile_top, 500.0 * k, 170.0 * k)
	_place(cadence, w - m - 242.0 * k, tile_top, 242.0 * k, 170.0 * k)
	_place(heart, w - 270.0 * k - 276.0 * k, tile_top, 276.0 * k, 170.0 * k)
	var sky := m + tall + m
	world.set_room(Rect2(0, sky, w, tile_top - sky),
		Rect2(m + 500.0 * k, tile_top, w - m - 500.0 * k - 546.0 * k, 170.0 * k))


func _arrange_compact(w: float, h: float) -> void:
	var m := EDGE * k
	_place(header, (w - CLOCK.x * k) / 2.0, m, CLOCK.x * k, CLOCK.y * k)
	var bar := (10.0 + zone_bar.design_height()) * k
	var foot := LINE * k + bar + (36.0 * k if _has_profile else 8.0 * k)
	var foot_top := h - m - foot
	_place(_shared[0], m, foot_top, w - 2 * m, foot)
	_place(line, m, foot_top, w - 2 * m, LINE * k)
	_place(zone_bar, m, foot_top + LINE * k - 8.0 * k, w - 2 * m, bar)
	_place(strip, m + 24.0 * k, h - m - 36.0 * k, w - 2 * m - 48.0 * k, 28.0 * k)
	strip.visible = _has_profile
	var side := SIDE * k
	var top := foot_top - 8.0 * k - side.y
	_place(power, m, top, side.x, side.y)
	var right := w - m - side.x
	_place(_shared[1], right, top, side.x, side.y)
	_place(heart, right, top, side.x * 0.54, side.y)
	_place(cadence, right + side.x * 0.54, top, side.x * 0.46, side.y)
	# What the tiles leave clear, and the hole between them for the wheels.
	var sky := m + CLOCK.y * k + m
	world.set_room(Rect2(0, sky, w, top - sky), Rect2(m + side.x, top, w - 2 * (m + side.x), side.y))


func _arrange_plain(w: float, h: float) -> void:
	var line_height := 46.0 * k
	var head := 112.0 * k
	var tiles := 215.0 * k
	var bar := (10.0 + zone_bar.design_height() + 16.0) * k
	var footer := 76.0 * k
	# The profile takes what height is left, up to a limit; the tiles the rest.
	var left := h - line_height - head - tiles - bar - footer
	var profile := clampf(left, 60.0 * k, 230.0 * k) if _has_profile else 0.0
	tiles += maxf(left - profile, 0.0)
	_place(summary, 0, 0, w, line_height)
	_place(header, 0, line_height, w, head)
	_place(strip, 30.0 * k, line_height + head + 8.0 * k, w - 60.0 * k, maxf(profile - 24.0 * k, 0.0))
	var top := line_height + head + profile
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
