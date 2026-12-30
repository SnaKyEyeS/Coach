class_name WorldSlot
extends Control
## The place behind the numbers where the 3D world goes. It holds a `WorldView`
## of `res://world/` (the worlds, see its README), gives it
## the core's readings and the room the tiles leave, and lets it go when the
## ride ends. Without a world to show it draws a plain backdrop that says why.
## The shell owns one for as long as it lives, so that the ride screen can be
## made anew over it without building the world again. A view may be freed at any
## moment, also while it builds.

## The world is there, or it will not come.
signal settled
## The world being built is so far along.
signal progressed

const SCENE := "res://world/world_view.tscn"
## The field of a world's `world.json` with the colour of the panels over it.
const COLOUR_FIELD := "panel_colour"
## A race's camera: metres right of and above the world's own, so that the wheel
## the rider follows is not hidden behind him. The world takes it only while it
## has riders, so no other ride sees it.
const RACE_CAMERA := Vector2(-1.3, 1.2)

## A test's view in the place of a world's, made by this; none outside tests.
static var stand_in := Callable()
var world_id := ""
## How much of the world has been built, of 1.
var share := 0.0
var title := ""
## How it is drawn, as the setting `worlds.quality` says.
var quality := ""
## For measuring: a quality that wins over the setting.
static var forced_quality := ""
var _colour := Color.TRANSPARENT
var _view: Control
var _note := ""
var _ready_to_ride := false
var _building := false
## Whether the view was made ready for the riders of a race.
var _expects_riders := false
## The banners of a race, told to whatever view comes.
var _gantries: Array = []
## The lead car of a race's neutral start, told likewise; empty without one.
var _car := {}


## Headless, as in the tests, there is nothing to draw with.
static func can_draw() -> bool:
	return stand_in.is_valid() \
		or ResourceLoader.exists(SCENE) and DisplayServer.get_name() != "headless"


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
	share = 0.0
	_colour = _declared_colour(id)
	queue_redraw()
	if not can_draw():
		_note = "%s is not drawn here" % title
		return
	_note = "Building %s…" % title
	_building = true
	_view = _make_view()
	var drawn := forced_quality if forced_quality else quality
	_view.prepare(id, "", drawn if drawn else "medium")


func _make_view() -> Control:
	var view: Control = stand_in.call() if stand_in.is_valid() \
		else (load(SCENE) as PackedScene).instantiate()
	view.set_anchors_preset(Control.PRESET_FULL_RECT)
	view.connect("progress", func(value: float) -> void:
		_note = "Building %s… %d %%" % [title, int(value * 100.0)]
		share = value
		progressed.emit()
		queue_redraw())
	view.connect("world_ready", func(_info: Dictionary) -> void: _show_when_drawn(view))
	view.connect("error", func(_message: String) -> void:
		_note = "%s cannot be shown. The ride goes on." % title
		_drop()
		settled.emit())
	add_child(view)
	_expects_riders = false
	if view.has_method(&"set_gantries"):
		view.call(&"set_gantries", _gantries)
	if view.has_method(&"set_car"):
		view.call(&"set_car", _car)
	return view


## A new scene's first frame can take a second or two, when shaders compile: the
## note stays up until one has been drawn.
func _show_when_drawn(view: Control) -> void:
	view.modulate.a = 0.0
	for i in 2:
		queue_redraw()
		# Without a window nothing is ever drawn.
		if DisplayServer.get_name() == "headless":
			await get_tree().process_frame
		else:
			await RenderingServer.frame_post_draw
		if view != _view:
			return
	view.modulate.a = 1.0
	_ready_to_ride = true
	_building = false
	queue_redraw()
	settled.emit()


## Whether the world declares a colour of its own for the panels.
func is_tinted() -> bool:
	return _colour.a > 0.0


## The panels over this world, dark glass in both themes: a world is a picture and
## not a page, and what is written on the panels is light (`Tokens.ride`). Its own
## darkest colour, 0.90 opaque and flat, as the art review asks; without one, the
## neutral dark panel.
func panel_colour() -> Color:
	return Color(_colour, 0.9) if is_tinted() else Color(Tokens.DARK.surface_float)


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
	set_car(car_of(live))
	if not _view:
		return
	var progress := str(live.get("progress", ""))
	# Standing still costs nothing: the last picture stays.
	if _ready_to_ride and (bool(live.get("is_paused", false)) or progress == "finished"):
		_view.pause()
		return
	if _view.get(&"paused"):
		_view.resume()
	var slope: Variant = live.get("gradient_percent")
	# In a race the others are placed by the course, and so is he: the grid's
	# offset is not in the distance ridden.
	var race: Variant = live.get("race")
	var distance: Variant = race.place_m if race is Dictionary else live.get("distance_m")
	var cadence: Variant = live.get("cadence_rpm")
	var speed: Variant = live.get("speed_mps")
	_view.set_motion(float(speed) if speed != null and progress == "riding" else 0.0,
		float(cadence) if cadence != null else -1.0,
		float(slope) / 100.0 if slope != null else NAN,
		float(distance) if distance != null else NAN)


## The lead car of this reading, as the core tells it; empty without one.
static func car_of(live: Dictionary) -> Dictionary:
	var race: Variant = live.get("race")
	var car: Variant = race.get("car") if race is Dictionary else null
	return car if car is Dictionary else {}


## Where the lead car is. A view that draws none is left alone.
func set_car(car: Dictionary) -> void:
	_car = car.duplicate()
	if _view and _view.has_method(&"set_car"):
		_view.call(&"set_car", _car)


## Riders are to come: the view makes itself ready for them, once.
func expect_riders() -> void:
	if _view and _view.has_method(&"expect_riders") and not _expects_riders:
		_expects_riders = true
		_view.set(&"race_camera", RACE_CAMERA)
		_view.call(&"expect_riders")


## Where everybody in a race is, as `race_field` says, each with his jersey's
## index. A view that draws no riders is left alone.
func set_riders(list: Array) -> void:
	if not _view or not _view.has_method(&"set_riders"):
		return
	if not list.is_empty():
		expect_riders()
	_view.call(&"set_riders", list)


## Where a race's banners stand, as {kind: "finish" or "flamme_rouge", at_m};
## none without a race. A view that draws none is left alone.
func set_gantries(list: Array) -> void:
	_gantries = list.duplicate(true)
	if _view and _view.has_method(&"set_gantries"):
		_view.call(&"set_gantries", _gantries)


## How wide the road of the race is, in metres. A world draws its own road.
func set_road_width(_metres: float) -> void:
	pass


## Where a rider's head is, in this control's coordinates, for a name over him;
## null if it is not to be seen, or the view does not say.
func head_point(id: String) -> Variant:
	if not _view or not _ready_to_ride or not _view.has_method(&"head_point"):
		return null
	var head: Dictionary = _view.call(&"head_point", id)
	return head.point if head.visible else null


## What a name over a rider may not cover, in this control's coordinates: the
## roof sign of the lead car, where the view draws one and says where.
func keep_clear() -> Array[Rect2]:
	var list: Array[Rect2] = []
	if _view and _ready_to_ride and _view.has_method(&"car_sign_rect"):
		var sign: Variant = _view.call(&"car_sign_rect")
		if sign != null:
			list.append(sign)
	return list


## The band the tiles leave clear and the gap for the wheels, in this control's
## coordinates.
func set_room(free: Rect2, gap: Rect2) -> void:
	if _view:
		_view.set_free_rect(free)
		_view.set_gap(gap)


func release() -> void:
	_gantries = []
	_car = {}
	_drop()
	world_id = ""
	_note = ""


func _drop() -> void:
	_ready_to_ride = false
	_building = false
	if _view:
		remove_child(_view)
		_view.queue_free()
		_view = null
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
