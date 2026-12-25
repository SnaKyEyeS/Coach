class_name StreetMap
extends Control
## One of the rider's own routes over the map of the streets, in the core's
## `route_map`: its tiles, the line, its named places, the scale, the
## attribution. It asks for the map in its own size, again if another has been
## asked for since, and until it is there shows the line on the plain ground.
## North is up.
##
## The core has one such map at a time: the one over the page (`over`) holds it
## while it is up, and the others keep what they have until it hands it back.

## The mark on the core's side of what has been asked for, so that a page that
## is made anew does not ask again.
const ASKED := "route_map_asked"
## Set while the map over the page holds the core's one.
const HELD := "route_map_held"
## Every such map, to be told when it is handed back.
const GROUP := "street_maps"

var core: CoreProxy
var route_id := ""

var _over := false
var _plain: RouteMap
var _sheet := Sheet.new()
## Resizing settles before a map of the new size is asked for.
var _later := Timer.new()


## `plain` is the line as it is drawn while there is no map.
func _init(of_core: CoreProxy, route: String, plain: RouteMap, over := false) -> void:
	core = of_core
	route_id = route
	_over = over
	if over:
		core.set_meta(HELD, true)
	add_to_group(GROUP)
	clip_contents = true
	_plain = plain
	for child: Control in [_plain, _sheet]:
		child.set_anchors_preset(Control.PRESET_FULL_RECT)
		add_child(child)
	_later.one_shot = true
	_later.wait_time = 0.15
	_later.timeout.connect(_ask)
	add_child(_later)
	resized.connect(_ask_soon)


## Puts away the map the core has open, if it has one.
static func close(of_core: CoreProxy) -> void:
	of_core.remove_meta(ASKED)
	if of_core.object("route_map").get("map") != null:
		of_core.act("close_route_map")


## The map over the page has gone: the others ask for their own again.
static func hand_back(of_core: CoreProxy, tree: SceneTree) -> void:
	of_core.remove_meta(HELD)
	tree.call_group(GROUP, "ask_again")


func ask_again() -> void:
	_ask_soon()


func _held() -> bool:
	return not _over and core.has_meta(HELD)


func _ready() -> void:
	core.changed.connect(_on_changed)
	core.connection_changed.connect(_on_connection)
	_show()
	_ask_soon()


func _ask_soon() -> void:
	# It is sized before its own children are in the tree; `_ready` asks then.
	if _later.is_inside_tree():
		_later.start()


func _on_changed(area: String) -> void:
	if area != "route_map" or _held():
		return
	_show()
	var map: Variant = core.object("route_map").get("map")
	if map != null and str(map.route_id) != route_id:
		_ask_soon()


## A core that comes back has no map open.
func _on_connection(_status: String) -> void:
	core.remove_meta(ASKED)
	_ask_soon()


func _ask() -> void:
	if _held() or not is_visible_in_tree() or core.status() != "ready" or size.x < 2.0 or size.y < 2.0:
		return
	var wanted := [route_id, roundi(size.x), roundi(size.y)]
	var map: Variant = core.object("route_map").get("map")
	# What another asked for, or for another size, is asked for again.
	if core.get_meta(ASKED, []) == wanted and (map == null or str(map.route_id) == route_id):
		return
	core.set_meta(ASKED, wanted)
	core.act("open_route_map", {"route_id": route_id, "width_px": wanted[1], "height_px": wanted[2]})


## The map if it is of this route, else the line alone.
func _show() -> void:
	var map: Variant = core.object("route_map").get("map")
	var mine: bool = not _held() and map != null and str(map.route_id) == route_id
	_sheet.map = CoreTypes.MappedRoute.new(map) if mine else null
	_sheet.ends = _plain.ends
	_sheet.visible = mine
	_plain.visible = not mine
	_sheet.queue_redraw()


## The picture the core describes, stretched over the control.
class Sheet extends Control:
	var map: CoreTypes.MappedRoute
	var ends := RouteMap.Ends.UNMARKED

	## Tiles read so far, by path.
	static var _tiles := {}

	func _init() -> void:
		mouse_filter = Control.MOUSE_FILTER_PASS
		texture_filter = CanvasItem.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS
		resized.connect(queue_redraw)

	func _draw() -> void:
		if map == null:
			return
		# The streets' tiles are light in both themes: over them the colours are
		# those that read on light ground.
		var streets := not map.tiles.is_empty()
		var paper := Color.WHITE if streets else Tokens.c("bg")
		var ink := Color("2e3440") if streets else Tokens.c("text")
		var road_colour := Color("3f5f86") if streets else Tokens.c("accent")
		# The map is dimmed in the dark theme; what lies on it is not.
		var shade := Color.WHITE
		if streets and Tokens.dark:
			shade = Color(Tokens.STREETS_IN_DARK, Tokens.STREETS_IN_DARK, Tokens.STREETS_IN_DARK)
		draw_rect(Rect2(Vector2.ZERO, size), Color("e8e6e1") * shade if streets else paper)
		for tile in map.tiles:
			var picture := _tile(tile.path)
			if picture:
				draw_texture_rect(picture, Rect2(Vector2(tile.left, tile.top) * size,
					Vector2(tile.width, tile.height) * size), false, shade)
		var road := PackedVector2Array()
		for point: Array in map.line:
			road.append(Vector2(point[0], point[1]) * size)
		if road.size() > 1:
			draw_polyline(road, Color(paper, 0.9), 6.0, true)
			draw_polyline(road, road_colour, 3.0, true)
			draw_circle(road[0], 5.0, paper, true, -1.0, true)
			draw_circle(road[0], 5.0, ink, false, 2.0, true)
		_draw_landmarks(paper, ink)
		if road.size() > 1:
			_draw_ends(road[0], road[road.size() - 1], paper, ink)
		_draw_scale(paper, ink)
		var said: Variant = map.problem_text
		if said != null:
			_words(Vector2(10, 18), str(said), paper, ink)
		# On the picture whenever the core says it, and behind nothing.
		if map.attribution_text != null:
			var font := Fonts.face("regular")
			var small := Tokens.size("tiny")
			var wide := font.get_string_size(str(map.attribution_text), HORIZONTAL_ALIGNMENT_LEFT, -1, small).x
			var box := Rect2(size - Vector2(wide + 12.0, small + 8.0), Vector2(wide + 12.0, small + 8.0))
			draw_rect(box, Color(paper, 0.85))
			draw_string(font, box.position + Vector2(6, small + 2), str(map.attribution_text),
				HORIZONTAL_ALIGNMENT_LEFT, -1, small, ink)

	func _draw_ends(start: Vector2, finish: Vector2, paper: Color, ink: Color) -> void:
		match ends:
			RouteMap.Ends.LOOP:
				_words(start + Vector2(8, 16), "Start and finish", paper, ink)
			RouteMap.Ends.ONE_WAY:
				draw_rect(Rect2(finish, Vector2.ZERO).grow(6.0), paper)
				draw_rect(Rect2(finish, Vector2.ZERO).grow(4.0), ink)
				_words(start + Vector2(8, 16), "Start", paper, ink)
				_words(finish + Vector2(-20, 18), "Finish", paper, ink)

	func _words(at: Vector2, words: String, paper: Color, ink: Color) -> void:
		var font := Fonts.face("medium")
		var small := Tokens.size("tiny")
		draw_string_outline(font, at, words, HORIZONTAL_ALIGNMENT_LEFT, -1, small, 4, paper)
		draw_string(font, at, words, HORIZONTAL_ALIGNMENT_LEFT, -1, small, ink)

	func _draw_landmarks(paper: Color, ink: Color) -> void:
		var font := Fonts.face("medium")
		var small := Tokens.size("tiny")
		for one in map.landmarks:
			var at := Vector2(one.left, one.top) * size
			draw_circle(at, 4.5, paper, true, -1.0, true)
			draw_circle(at, 3.0, ink, true, -1.0, true)
			var wide := font.get_string_size(one.name, HORIZONTAL_ALIGNMENT_LEFT, -1, small).x
			var left := at.x + 8.0 + wide > size.x - 4.0
			_words(Vector2(at.x - 8.0 - wide if left else at.x + 8.0, at.y + small * 0.36), one.name,
				paper, ink)

	func _draw_scale(paper: Color, ink: Color) -> void:
		var wide := map.scale_share * size.x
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
			var image := WorldPicker._read(path)
			if image == null:
				return null
			image.generate_mipmaps()
			_tiles[path] = ImageTexture.create_from_image(image)
		return _tiles[path]
