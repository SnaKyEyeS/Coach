extends Control
## Where the pieces of the ride screen stand. Design size 1440 by 900 (plain) or
## 1440 by 810 (over the world); the whole is scaled to the window, and the
## width beyond the design goes to the pieces.

const StepHeader := preload("res://ui/screens/ride/step_header.gd")
const PowerTile := preload("res://ui/screens/ride/power_tile.gd")
const NumberTile := preload("res://ui/screens/ride/number_tile.gd")
const SummaryLine := preload("res://ui/screens/ride/ride_summary_line.gd")
const StatRow := preload("res://ui/screens/ride/stat_row.gd")

var has_world := false
var header: RideWidget = StepHeader.new()
var power: RideWidget = PowerTile.new()
var heart: RideWidget = NumberTile.new("HEART RATE", "bpm", "heart_rate", "heart_rate_zone")
var cadence: RideWidget = NumberTile.new("CADENCE", "rpm", "cadence_rpm")
var zone_bar := ZoneBar.new()
var strip := ProfileStrip.new()
var summary: RideWidget
var stats: RideWidget
var world: Control
var pieces: Array[RideWidget] = []
var k := 1.0
var _shell: Shell
var _bar_panel: Panel
## A free ride has no workout to draw; its room goes to the numbers.
var _has_profile := true
var _rules: Array[ColorRect] = []


func _init(set_up: Dictionary, with_world: bool, shell: Shell) -> void:
	has_world = with_world
	_shell = shell
	clip_contents = true
	_has_profile = not (set_up.get("strip", []) as Array).is_empty()
	if has_world:
		var scene := str(ProjectSettings.get_setting("coach/world_scene", ""))
		world = load(scene).instantiate() if scene else WorldSlot.new()
		add_child(world)
		world.setup(set_up)
		_bar_panel = Panel.new()
		_bar_panel.add_theme_stylebox_override("panel",
			ThemeBuilder.box(Tokens.c("surface_float"), Tokens.c("line"), 12))
		add_child(_bar_panel)
	else:
		summary = SummaryLine.new()
		stats = StatRow.new()
		pieces.append_array([summary, stats])
		for i in 4:
			var line := UI.rule()
			_rules.append(line)
			add_child(line)
		strip.fades = true
	pieces.append_array([header, power, heart, cadence, strip, zone_bar])
	for piece in pieces:
		piece.floating = has_world and not piece in [zone_bar, strip]
		add_child(piece)
		piece.show_setup(set_up)
	zone_bar.floating = false
	if has_world:
		zone_bar.bar_height = 36.0
		zone_bar.label_gap = 8.0
		zone_bar.label_size = 13
	resized.connect(_arrange)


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
	piece.position = Vector2(round(x), round(y))
	piece.size = Vector2(round(w), round(h))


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
	var w := size.x
	var h := size.y
	if has_world:
		_arrange_world(w, h)
	else:
		_arrange_plain(w, h)


func _arrange_world(w: float, h: float) -> void:
	_place(world, 0, 0, w, h)
	var m := 16.0 * k
	var head := minf(900.0 * k, w - 2 * m)
	_place(header, (w - head) / 2.0, m, head, 102.0 * k)
	var bar := 117.0 * k
	var bar_top := h - m - bar
	_place(_bar_panel, m, bar_top, w - 2 * m, bar)
	_place(zone_bar, m, bar_top, w - 2 * m, (10.0 + zone_bar.design_height()) * k)
	_place(strip, m + 24.0 * k, bar_top + bar - (10.0 + 28.0) * k, w - 2 * m - 48.0 * k, 28.0 * k)
	var tile_top := h - 148.0 * k - 170.0 * k
	_place(power, m, tile_top, 500.0 * k, 170.0 * k)
	_place(cadence, w - m - 242.0 * k, tile_top, 242.0 * k, 170.0 * k)
	_place(heart, w - 270.0 * k - 276.0 * k, tile_top, 276.0 * k, 170.0 * k)


func _arrange_plain(w: float, h: float) -> void:
	var line := 46.0 * k
	var head := 112.0 * k
	var tiles := 215.0 * k
	var bar := (10.0 + zone_bar.design_height() + 16.0) * k
	var footer := 76.0 * k
	# The profile takes what height is left, up to a limit; the tiles the rest.
	var left := h - line - head - tiles - bar - footer
	var profile := clampf(left, 60.0 * k, 230.0 * k) if _has_profile else 0.0
	tiles += maxf(left - profile, 0.0)
	_place(summary, 0, 0, w, line)
	_place(header, 0, line, w, head)
	_place(strip, 30.0 * k, line + head + 8.0 * k, w - 60.0 * k, maxf(profile - 24.0 * k, 0.0))
	var top := line + head + profile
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
