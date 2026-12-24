class_name WorldSlot
extends Control
## The place behind the numbers where the 3D world goes. It holds a `WorldView`
## of `res://world/` (links to the worlds' own project, see the README), gives it
## the core's readings and the room the tiles leave, and lets it go when the
## ride ends. Without a world to show it draws a plain backdrop that says why.
## The shell owns one for as long as it lives, so that the ride screen can be
## made anew over it, and so that the view never leaves the tree: a `WorldView`
## that is taken out while it builds waits for its thread on the main loop, which
## can wait for ever.

## The world is there, or it will not come.
signal settled

const SCENE := "res://world/world_view.tscn"
## The field of a world's `world.json` with the colour of the panels over it.
const COLOUR_FIELD := "panel_colour"

var world_id := ""
var title := ""
var _colour := Color.TRANSPARENT
var _view: Control
var _note := ""
var _ready_to_ride := false
var _building := false


## Headless, as in the tests, there is nothing to draw with.
static func can_draw() -> bool:
	return ResourceLoader.exists(SCENE) and DisplayServer.get_name() != "headless"


func _init() -> void:
	name = "World"
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_anchors_preset(Control.PRESET_FULL_RECT)
	resized.connect(queue_redraw)


## `name_of` is what the world is called.
func show_world(id: String, name_of: String) -> void:
	title = name_of
	if id == world_id:
		return
	release()
	world_id = id
	_colour = _declared_colour(id)
	queue_redraw()
	if not can_draw():
		_note = "%s is not drawn here" % title
		return
	_note = "Building %s…" % title
	_building = true
	if not _view:
		_view = _make_view()
	_view.visible = true
	_view.prepare(id, "", str(ProjectSettings.get_setting("coach/world_quality", "full")))


func _make_view() -> Control:
	var view: Control = (load(SCENE) as PackedScene).instantiate()
	view.set_anchors_preset(Control.PRESET_FULL_RECT)
	view.progress.connect(func(value: float) -> void:
		_note = "Building %s… %d %%" % [title, int(value * 100.0)]
		queue_redraw())
	view.world_ready.connect(func(_info: Dictionary) -> void:
		_ready_to_ride = true
		_building = false
		settled.emit())
	view.error.connect(func(_message: String) -> void:
		_note = "%s cannot be shown. The ride goes on." % title
		_drop()
		settled.emit())
	add_child(view)
	return view


## Whether the world declares a colour of its own for the panels.
func is_tinted() -> bool:
	return Tokens.dark and _colour.a > 0.0


## The panels over this world: its own darkest colour, 0.90 opaque and flat, as
## the art review asks; without one, or in the light theme (which the review did
## not try), the neutral panel.
func panel_colour() -> Color:
	return Color(_colour, 0.9) if is_tinted() else Tokens.c("surface_float")


static func _declared_colour(id: String) -> Color:
	var path := "res://world/worlds/%s/world.json" % id
	if not FileAccess.file_exists(path):
		return Color.TRANSPARENT
	var described: Variant = JSON.parse_string(FileAccess.get_file_as_string(path))
	if not described is Dictionary or not described.get(COLOUR_FIELD) is String:
		return Color.TRANSPARENT
	return Color.from_string(described[COLOUR_FIELD], Color.TRANSPARENT)


func is_settled() -> bool:
	return not _building


## For every snapshot of the ride: the core's figures, as they are.
func apply(live: Dictionary) -> void:
	if not _view or not _view.visible:
		return
	var progress := str(live.get("progress", ""))
	# Standing still costs nothing: the last picture stays.
	if _ready_to_ride and (progress.begins_with("paused") or progress == "finished"):
		_view.pause()
		return
	if _view.paused:
		_view.resume()
	var slope: Variant = live.get("gradient_percent")
	var distance: Variant = live.get("distance_m")
	var cadence: Variant = live.get("cadence_rpm")
	var speed: Variant = live.get("speed_mps")
	_view.set_motion(float(speed) if speed != null and progress == "riding" else 0.0,
		float(cadence) if cadence != null else -1.0,
		float(slope) / 100.0 if slope != null else NAN,
		float(distance) if distance != null else NAN)


## The band the tiles leave clear and the gap for the wheels, in this control's
## coordinates.
func set_room(free: Rect2, gap: Rect2) -> void:
	if _view:
		_view.set_free_rect(free)
		_view.set_gap(gap)


func release() -> void:
	_drop()
	world_id = ""
	_note = ""


func _drop() -> void:
	_ready_to_ride = false
	_building = false
	if _view:
		_view.release()
		_view.visible = false
	queue_redraw()


func _draw() -> void:
	if _view and _ready_to_ride:
		return
	var stops := [[0.0, "world_top"], [0.45, "world_mid"], [0.55, "world_low"], [1.0, "world_low"]]
	for i in stops.size() - 1:
		var y0: float = size.y * stops[i][0]
		var y1: float = size.y * stops[i + 1][0]
		var a := Tokens.c(stops[i][1]).darkened(0.25 if Tokens.dark else 0.0)
		var b := Tokens.c(stops[i + 1][1]).darkened(0.25 if Tokens.dark else 0.0)
		draw_polygon(PackedVector2Array([Vector2(0, y0), Vector2(size.x, y0), Vector2(size.x, y1), Vector2(0, y1)]),
			PackedColorArray([a, a, b, b]))
	Draw.text(self, size / 2.0, _note, 18, Tokens.c("text"), "regular", HORIZONTAL_ALIGNMENT_CENTER)
