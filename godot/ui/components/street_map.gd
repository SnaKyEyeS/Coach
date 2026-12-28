class_name StreetMap
extends Control
## One of the rider's own routes over the map of the streets, in the core's
## `route_map`: its tiles, the line, its named places, the scale, the
## attribution. It asks for the map in its own size, again if another has been
## asked for since, and until it is there shows the line on the plain ground.
## North is up.
##
## It can be zoomed and dragged (`MapGestures`). While it moves, the picture that
## is there is moved and scaled and nothing is asked; once it rests, the core is
## asked for that view, and its picture takes the place of the moved one. How far
## it goes is the picture's own `reach`. The map on a page keeps its view while
## the page is made anew; one over the page starts with the whole route.
##
## The core has one such map at a time: the one over the page (`over`) holds it
## while it is up, and the others keep what they have until it hands it back. A
## pop-up that shows several in turn holds it itself (`hold`), and may ask for
## each only once it has been looked at for a while (`rest`).

## The mark on the core's side of what has been asked for, so that a page that
## is made anew does not ask again.
const PictureFile := preload("res://ui/components/picture_file.gd")
const ASKED := "route_map_asked"
## Set while the map over the page holds the core's one.
const HELD := "route_map_held"
## Every such map, to be told when it is handed back.
const GROUP := "street_maps"
## Resizing settles before a map of the new size is asked for.
const SETTLED := 0.15
## How long one of several to choose from is looked at before its map is asked
## for: the tile server is asked for nothing that is only passed over.
const RESTED := 0.4
## How far a picture's shape may be from the control's for it to be taken.
const SAME_SHAPE := 0.05
## How long a view that was moved rests before it is asked for: a drag, or a run
## of notches of the wheel, is one request.
const MOVE_RESTED := 0.35
## The view of the page's map, kept over the page being made anew.
const LOOK := "route_map_look"

var core: CoreProxy
var route_id := ""

var _over := false
var _plain: RouteMap
var _sheet := Sheet.new()
## Runs out when a map is to be asked for.
var _later := Timer.new()
var _rest_of_its_own := SETTLED
var _hands := MapGestures.new()
var _whole := UI.button("Whole route", "OnMap", Callable(), 28)
## The view that is wanted, as `open_route_map` takes it; empty for the whole
## route.
var _look := {}
## Set from a move until the view is asked for.
var _moving := false
## What the keyboard and the pointer are on: this map, or what lies over it.
var _handled: Control


## `plain` is the line as it is drawn while there is no map; `rest` how long
## this one waits before it asks.
func _init(of_core: CoreProxy, route: String, plain: RouteMap, over := false, rest := SETTLED) -> void:
	core = of_core
	route_id = route
	_over = over
	if over:
		hold(core)
	add_to_group(GROUP)
	clip_contents = true
	_plain = plain
	for child: Control in [_plain, _sheet]:
		child.set_anchors_preset(Control.PRESET_FULL_RECT)
		add_child(child)
	_setup_hands()
	_later.one_shot = true
	_rest_of_its_own = rest
	_later.timeout.connect(_ask)
	add_child(_later)
	resized.connect(_on_resized)


func _setup_hands() -> void:
	_handled = self
	focus_mode = Control.FOCUS_ALL
	set_meta("focus_key", "street map")
	gui_input.connect(func(event: InputEvent) -> void: _hands.handle(event, self))
	focus_entered.connect(_sheet.queue_redraw)
	focus_exited.connect(_sheet.queue_redraw)
	_sheet.focus_of = self
	_hands.zoomed.connect(_on_zoomed)
	_hands.moved.connect(_on_moved)
	_hands.dragged.connect(_on_dragged)
	_hands.whole_wanted.connect(_go_whole.bind(MOVE_RESTED))
	_whole.name = "Whole route"
	_whole.add_theme_font_size_override("font_size", Tokens.size("small"))
	_whole.position = Vector2(10, 10)
	_whole.visible = false
	# A click is for the mouse: it has no need to wait.
	_whole.pressed.connect(_go_whole.bind(0.0))
	add_child(_whole)
	if not _over:
		_look = core.get_meta(LOOK, {}).get(route_id, {})


## For a map under a button that opens it large: the pointer and the keyboard
## are on `cover`, which is pressed by a click that was no drag.
func openable(cover: Button) -> void:
	_handled = cover
	focus_mode = Control.FOCUS_NONE
	# It would be pressed by a drag as well.
	cover.button_mask = 0
	cover.gui_input.connect(func(event: InputEvent) -> void: _hands.handle(event, cover))
	_hands.clicked.connect(func() -> void: cover.pressed.emit())
	add_child(cover)
	move_child(_whole, -1)


## Whether a road is one of the rider's own with a place on the map.
static func has_place(world_id: Variant, preview: CoreTypes.RoutePreview) -> bool:
	return world_id == null and preview != null and preview.track != null


## Puts away the map the core has open, if it has one.
static func close(of_core: CoreProxy) -> void:
	of_core.remove_meta(ASKED)
	of_core.remove_meta(LOOK)
	if of_core.object("route_map").get("map") != null:
		of_core.act("close_route_map")


## A pop-up over the page takes the core's one map.
static func hold(of_core: CoreProxy) -> void:
	of_core.set_meta(HELD, true)


static func is_held(of_core: CoreProxy) -> bool:
	return of_core.has_meta(HELD)


## The map over the page has gone: the others ask for their own again.
static func hand_back(of_core: CoreProxy, tree: SceneTree) -> void:
	of_core.remove_meta(HELD)
	tree.call_group(GROUP, "ask_again")


func ask_again() -> void:
	# The core may still have this one's own, which is then not asked for.
	if not _sheet.visible:
		_show()
	_ask_soon()


func _held() -> bool:
	return not _over and is_held(core)


func _ready() -> void:
	core.changed.connect(_on_changed)
	core.connection_changed.connect(_on_connection)
	_show()
	_ask_soon()


func _ask_soon() -> void:
	# It is sized before its own children are in the tree; `_ready` asks then.
	# A view that is moved waits out its own rest.
	if _later.is_inside_tree() and not (_moving and (_hands.is_dragging or not _later.is_stopped())):
		_later.start(_rest_of_its_own)


## The picture that can be moved: the one that is shown.
func _picture() -> CoreTypes.MappedRoute:
	return _sheet.map if _sheet.visible and not _held() else null


func _on_zoomed(by: float, at: Vector2) -> void:
	var map := _picture()
	if map == null:
		return
	var reach := map.reach
	var zoom := clampf(_sheet.zoom * by, reach.wider, reach.closer)
	# As far out as it goes is the whole route.
	if by < 1.0 and zoom <= reach.wider * 1.001:
		_go_whole(MOVE_RESTED)
		return
	var under := _sheet.middle + (at - Vector2(0.5, 0.5)) / _sheet.zoom
	_move_to(under - (at - Vector2(0.5, 0.5)) / zoom, zoom)


func _on_moved(by: Vector2) -> void:
	if _picture() != null:
		_move_to(_sheet.middle - by / _sheet.zoom, _sheet.zoom)


## Shows the part of the picture around `middle`, and wants that as the view.
func _move_to(middle: Vector2, zoom: float) -> void:
	var map := _picture()
	var reach := map.reach
	middle = middle.clamp(Vector2(reach.left, reach.top), Vector2(reach.right, reach.bottom))
	if middle.is_equal_approx(_sheet.middle) and is_equal_approx(zoom, _sheet.zoom):
		return
	_sheet.middle = middle
	_sheet.zoom = zoom
	# Back where the picture was drawn, it is the view it was drawn for.
	if middle.is_equal_approx(Vector2(0.5, 0.5)) and is_equal_approx(zoom, 1.0):
		_look = _asked_of(map)
	else:
		_look = {"of": map.view.raw, "x": middle.x, "y": middle.y, "zoom": zoom}
	_wait(MOVE_RESTED)


func _go_whole(rest: float) -> void:
	var map := _picture()
	if map == null or _look.is_empty() and map.is_whole and _sheet.is_still():
		return
	_look = {}
	_sheet.middle = Vector2(map.reach.home_left, map.reach.home_top)
	_sheet.zoom = map.reach.wider
	_wait(rest)


func _on_dragged(is_dragging: bool) -> void:
	_handled.mouse_default_cursor_shape = Control.CURSOR_DRAG if is_dragging else 		(Control.CURSOR_ARROW if _handled == self else Control.CURSOR_POINTING_HAND)
	if is_dragging:
		_later.stop()
	elif _moving:
		_wait(MOVE_RESTED)


## Asks for the wanted view once it has rested this long; not while it is held.
func _wait(rest: float) -> void:
	_moving = true
	if not _over:
		core.set_meta(LOOK, {route_id: _look})
	_show_whole()
	_sheet.queue_redraw()
	if _hands.is_dragging:
		return
	if rest > 0.0:
		_later.start(rest)
	else:
		_later.stop()
		_ask()


func _show_whole() -> void:
	var map := _picture()
	_whole.visible = map != null and not _look.is_empty() \
		and not (map.is_whole and _same_look(map.asked, _look))


func _on_changed(area: String) -> void:
	if area != "route_map" or _held():
		return
	_show()
	var map: Variant = core.object("route_map").get("map")
	# The other's tiles that still come in do not put off the asking.
	if map != null and str(map.route_id) != route_id and _later.is_stopped():
		_ask_soon()


## A picture on the sheet is stretched with it until the new size's is there.
func _on_resized() -> void:
	if not _sheet.visible:
		_show()
	_ask_soon()


## A core that comes back has no map open.
func _on_connection(_status: String) -> void:
	core.remove_meta(ASKED)
	_ask_soon()


func _ask() -> void:
	if _held() or _hands.is_dragging or not is_visible_in_tree() or core.status() != "ready" \
			or size.x < 2.0 or size.y < 2.0:
		return
	_moving = false
	var wanted := [route_id, roundi(size.x), roundi(size.y), _look]
	var map: Variant = core.object("route_map").get("map")
	# What another asked for, or for another size or view, is asked for again.
	if core.get_meta(ASKED, []) == wanted and (map == null or str(map.route_id) == route_id):
		# A view that was left and come back to is the one that is there.
		_show()
		return
	core.set_meta(ASKED, wanted.duplicate(true))
	var asked := {"route_id": route_id, "width_px": wanted[1], "height_px": wanted[2]}
	if not _look.is_empty():
		asked["view"] = _look.duplicate(true)
	core.act("open_route_map", asked)


## The map if it is of this route and drawn for this shape, else the line
## alone: another pane's picture would be squeezed into this one. A picture of
## this map that is moved stays until the one of the wanted view is there.
func _show() -> void:
	var said: Variant = core.object("route_map").get("map")
	var mine: bool = not _held() and said != null and str(said.route_id) == route_id and _is_of_this_shape(said)
	var had := _sheet.map if _sheet.visible else null
	_sheet.ends = _plain.ends
	if not mine:
		# Another size or another pane's view: the plain line, until ours is there.
		if had == null or _held() or said == null or str(said.route_id) != route_id:
			_sheet.map = null
	else:
		var map := CoreTypes.MappedRoute.new(said)
		if had != null and map.view.raw == had.view.raw and _same_look(map.asked, _asked_of(had)):
			# The same picture, with more of its tiles.
			_sheet.map = map
		elif _same_look(map.asked, _look) and not _moving:
			_sheet.map = map
			_sheet.middle = Vector2(0.5, 0.5)
			_sheet.zoom = 1.0
	_sheet.visible = _sheet.map != null
	_plain.visible = not _sheet.visible
	_show_whole()
	_sheet.queue_redraw()


## The view that a picture was asked for with; empty for the whole route.
static func _asked_of(map: CoreTypes.MappedRoute) -> Dictionary:
	return {} if map.asked == null else map.asked.raw


## Whether a picture was asked for with this view. What came over the wire is the
## same but for the last digits.
static func _same_look(asked: CoreTypes.MapLook, look: Dictionary) -> bool:
	if asked == null or look.is_empty():
		return asked == null and look.is_empty()
	var near := func(a: float, b: float) -> bool: return absf(a - b) <= 1e-9 * maxf(absf(a), 1e-3)
	var of: Dictionary = look.of
	return near.call(asked.x, look.x) and near.call(asked.y, look.y) and near.call(asked.zoom, look.zoom) \
		and near.call(asked.of.east, of.east) and near.call(asked.of.south, of.south) \
		and near.call(asked.of.scale, of.scale)


func _is_of_this_shape(map: Dictionary) -> bool:
	if size.x < 2.0 or size.y < 2.0:
		return false
	return absf(float(map.width_px) / float(map.height_px) / (size.x / size.y) - 1.0) <= SAME_SHAPE


## The picture the core describes, stretched over the control.
class Sheet extends Control:
	var map: CoreTypes.MappedRoute:
		set(value):
			map = value
			_road = PackedVector2Array()
			if value != null:
				for point: Array in value.line:
					_road.append(Vector2(point[0], point[1]))
	var ends := RouteMap.Ends.UNMARKED
	## What of the picture is in the middle of the control, and how much larger
	## than it was drawn for: (0.5, 0.5) and 1 unless it is moved.
	var middle := Vector2(0.5, 0.5)
	var zoom := 1.0
	## Whose ring is drawn while it has the keyboard.
	var focus_of: Control

	## The line, in parts of the picture.
	var _road := PackedVector2Array()
	## Tiles read so far, by path, the latest last.
	static var _tiles := {}
	## Read tiles that are kept, at most: some 50 MB.
	const KEPT := 160

	func _init() -> void:
		mouse_filter = Control.MOUSE_FILTER_PASS
		texture_filter = CanvasItem.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS
		resized.connect(queue_redraw)

	func is_still() -> bool:
		return zoom == 1.0 and middle == Vector2(0.5, 0.5)

	## Where a place of the picture is drawn.
	func at(share: Vector2) -> Vector2:
		return ((share - middle) * zoom + Vector2(0.5, 0.5)) * size

	func line_at() -> PackedVector2Array:
		var road := PackedVector2Array()
		for share in _road:
			road.append(at(share))
		return road

	func _draw() -> void:
		if map == null:
			return
		# The streets' tiles are light in both themes: over them the colours are
		# those that read on light ground.
		var under: Array = map.raw.get("under", [])
		var streets := not map.tiles.is_empty() or not under.is_empty()
		var paper := Color.WHITE if streets else Tokens.c("bg")
		var ink := Color("2e3440") if streets else Tokens.c("text")
		var road_colour := Color("3f5f86") if streets else Tokens.c("accent")
		# The map is dimmed in the dark theme; what lies on it is not.
		var shade := Color.WHITE
		if streets and Tokens.dark:
			shade = Color(Tokens.STREETS_IN_DARK, Tokens.STREETS_IN_DARK, Tokens.STREETS_IN_DARK)
		draw_rect(Rect2(Vector2.ZERO, size), Color("e8e6e1") * shade if streets else paper)
		for tile: Dictionary in under + map.raw.tiles:
			var picture := _tile(tile.path)
			if picture:
				var from := at(Vector2(tile.left, tile.top))
				draw_texture_rect(picture, Rect2(from, Vector2(tile.width, tile.height) * zoom * size), false, shade)
		var road := line_at()
		if road.size() > 1:
			draw_polyline(road, Color(paper, 0.9), 6.0, true)
			draw_polyline(road, road_colour, 3.0, true)
			draw_circle(road[0], 5.0, paper, true, -1.0, true)
			draw_circle(road[0], 5.0, ink, false, 2.0, true)
		for one in map.landmarks:
			var place := at(Vector2(one.left, one.top))
			draw_circle(place, 4.5, paper, true, -1.0, true)
			draw_circle(place, 3.0, ink, true, -1.0, true)
		if ends == RouteMap.Ends.ONE_WAY and road.size() > 1:
			draw_rect(Rect2(road[road.size() - 1], Vector2.ZERO).grow(6.0), paper)
			draw_rect(Rect2(road[road.size() - 1], Vector2.ZERO).grow(4.0), ink)
		for label in labels():
			_words(label.foot, label.words, paper, ink)
		_draw_scale(paper, ink)
		var said: Variant = map.problem_text
		if said != null:
			_words(_problem_at(), str(said), paper, ink)
		# On the picture whenever the core says it, and behind nothing.
		if map.attribution_text != null:
			var font := Fonts.face("regular")
			var small := Tokens.size("tiny")
			var wide := font.get_string_size(str(map.attribution_text), HORIZONTAL_ALIGNMENT_LEFT, -1, small).x
			var box := Rect2(size - Vector2(wide + 12.0, small + 8.0), Vector2(wide + 12.0, small + 8.0))
			draw_rect(box, Color(paper, 0.85))
			draw_string(font, box.position + Vector2(6, small + 2), str(map.attribution_text),
				HORIZONTAL_ALIGNMENT_LEFT, -1, small, ink)
		if focus_of != null and focus_of.has_focus():
			draw_rect(Rect2(Vector2.ZERO, size).grow(-1.0), Tokens.c("accent"), false, 2.0)

	## The words at the ends of a race and at the named places, {words, foot,
	## box}, none on another or on what else is written on the picture. The ends
	## keep their place; a place's name takes the other side, or is left out.
	func labels() -> Array[Dictionary]:
		var wanted: Array = []
		if map == null:
			return []
		var road := line_at()
		# An end that is out of sight has no word at the edge for it.
		var is_seen := func(place: Vector2) -> bool: return Rect2(Vector2.ZERO, size).has_point(place)
		if road.size() > 1:
			var start := road[0]
			var finish := road[road.size() - 1]
			if ends == RouteMap.Ends.LOOP and is_seen.call(start):
				wanted.append(_end("Start and finish", start, Vector2(8, 16)))
			elif ends == RouteMap.Ends.ONE_WAY:
				if is_seen.call(start):
					wanted.append(_end("Start", start, Vector2(8, 16)))
				if is_seen.call(finish):
					wanted.append(_end("Finish", finish, Vector2(-20, 18)))
		for one in map.landmarks:
			var place := at(Vector2(one.left, one.top))
			var wide := _wide(one.name)
			var rise: float = Tokens.size("tiny") * 0.36
			var sides: Array = [_label(one.name, place + Vector2(8.0, rise)),
				_label(one.name, place + Vector2(-8.0 - wide, rise))]
			if place.x + 8.0 + wide > size.x - 4.0:
				sides.reverse()
			wanted.append(sides)
		return RouteMap.clear_of(wanted, _written(), Rect2(Vector2.ZERO, size))

	## The places an end's word may take: its own first, then above its point, then
	## a line further under or above, past another word there.
	func _end(words: String, at: Vector2, from: Vector2) -> Array:
		var wide := _wide(words)
		var own := at + from
		own.x = clampf(own.x, 4.0, maxf(size.x - wide - 4.0, 4.0))
		if own.y > size.y - 4.0:
			own.y = at.y - 9.0
		var next := Tokens.size("tiny") + 4.0
		return [own.y, at.y - 9.0, own.y + next, at.y - 9.0 - next].map(
			func(y: float) -> Dictionary: return _label(words, Vector2(own.x, y)))

	func _wide(words: String) -> float:
		return Fonts.face("medium").get_string_size(words, HORIZONTAL_ALIGNMENT_LEFT, -1, Tokens.size("tiny")).x

	func _label(words: String, foot: Vector2) -> Dictionary:
		var small := Tokens.size("tiny")
		return {"words": words, "foot": foot, "box": Rect2(foot - Vector2(0, small), Vector2(_wide(words), small + 4.0))}

	func _problem_at() -> Vector2:
		return Vector2(10, 54 if _has_button() else 18)

	func _has_button() -> bool:
		var button := get_parent().get_node_or_null("Whole route") as Control if get_parent() else null
		return button != null and button.visible

	## Where the button, the scale, north, the problem and the attribution are.
	func _written() -> Array[Rect2]:
		var small := Tokens.size("tiny")
		var taken: Array[Rect2] = [Rect2(size.x - 25.0, 12.0, 14.0, 32.0)]
		if _has_button():
			taken.append(Rect2(10, 10, 110, 28))
		var wide := map.scale_share * zoom * size.x
		if wide > 0.0:
			taken.append(Rect2(12.0, size.y - 22.0 - small, maxf(wide, _wide(map.scale_text)), small + 14.0))
		if map.problem_text != null:
			taken.append(_label(str(map.problem_text), _problem_at()).box)
		if map.attribution_text != null:
			var said := Fonts.face("regular").get_string_size(str(map.attribution_text), HORIZONTAL_ALIGNMENT_LEFT,
				-1, small).x
			taken.append(Rect2(size - Vector2(said + 12.0, small + 8.0), Vector2(said + 12.0, small + 8.0)))
		return taken

	func _words(at: Vector2, words: String, paper: Color, ink: Color) -> void:
		var font := Fonts.face("medium")
		var small := Tokens.size("tiny")
		draw_string_outline(font, at, words, HORIZONTAL_ALIGNMENT_LEFT, -1, small, 4, paper)
		draw_string(font, at, words, HORIZONTAL_ALIGNMENT_LEFT, -1, small, ink)

	func _draw_scale(paper: Color, ink: Color) -> void:
		# The same distance, as long as it is drawn now.
		var wide := map.scale_share * zoom * size.x
		var foot := Vector2(12, size.y - 12)
		if wide > 0.0:
			draw_line(foot, foot + Vector2(wide, 0), Color(paper, 0.9), 4.0)
			draw_line(foot, foot + Vector2(wide, 0), ink, 1.5)
			for end: float in [0.0, wide]:
				draw_line(foot + Vector2(end, -4), foot + Vector2(end, 4), ink, 1.5)
			_words(foot + Vector2(0, -10), map.scale_text, paper, ink)
		var north := Vector2(size.x - 18, 14)
		draw_colored_polygon(PackedVector2Array([north, north + Vector2(5, 13), north + Vector2(0, 10),
			north + Vector2(-5, 13)]), ink)
		_words(north + Vector2(-4, 27), "N", paper, ink)

	static func _tile(path: String) -> ImageTexture:
		if not _tiles.has(path):
			var image := PictureFile.read(path)
			if image == null:
				return null
			image.generate_mipmaps()
			# The longest kept makes room.
			if _tiles.size() >= KEPT:
				_tiles.erase(_tiles.keys()[0])
			_tiles[path] = ImageTexture.create_from_image(image)
		return _tiles[path]
