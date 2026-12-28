class_name RouteMap
extends Control
## A road seen from above, north up: its line, where it starts, and a scale
## where the length of its unit is known. A world's own map lies under the line
## (`backdrop`): the road is fitted to the control, the picture laid by its edges
## and clipped, and its paper colour fills what it does not reach. Without one
## the line stands on the plain ground, and contour lines can stand around it.

## Room left around the line.
const PictureFile := preload("res://ui/components/picture_file.gd")
const PADDING := 18.0
## Whether it is marked as a race's: where it starts and where it finishes.
enum Ends {UNMARKED, LOOP, ONE_WAY}
## A loop for where there is no road to show: the card of "No world".
const SHAPE := [[0.06, 0.22], [0.18, 0.12], [0.34, 0.16], [0.5, 0.07], [0.62, 0.2], [0.8, 0.22], [0.96, 0.34],
	[0.86, 0.46], [0.72, 0.52], [0.66, 0.68], [0.5, 0.64], [0.4, 0.72], [0.22, 0.66], [0.1, 0.74], [0.04, 0.56],
	[0.1, 0.4]]

## Points [x, y], x to the east and y to the north, in one scale.
var points: Array = []
## Contour lines around the road: a picture where there is none.
var contours := false
## Metres of one unit of `points`; 0 if the road is nowhere on Earth, or unknown.
var metres_per_unit := 0.0
## How thick the road is drawn.
var line := 2.5
## The places named along the road.
var landmarks: Array[CoreTypes.Landmark] = []
## The world's map under the road, or null.
var backdrop: CoreTypes.MapBackdrop
var ends := Ends.UNMARKED

## See `name_first`.
var _first := PackedStringArray()

## The pictures read so far, by path: a page is made anew at every change.
static var _pictures := {}


func _init(road_points: Array = [], with_contours := false) -> void:
	points = road_points
	contours = with_contours
	clip_contents = true
	# A small card shrinks a world's map several times.
	texture_filter = CanvasItem.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	custom_minimum_size = Vector2(40, 40)
	resized.connect(queue_redraw)


## The road of a preview, with its places and, in a world, its map.
static func of(preview: CoreTypes.RoutePreview) -> RouteMap:
	var map := RouteMap.new(preview.map)
	map.landmarks = preview.landmarks
	map.backdrop = preview.backdrop
	map.metres_per_unit = preview.map_unit_m
	return map


## How wide the control is when the road fills this height of it: as wide as
## the world's map is then drawn, or the road where there is none.
func width_for(height: float) -> float:
	if points.size() < 2:
		return height
	var lowest := Vector2(points[0][0], points[0][1])
	var highest := lowest
	for point: Array in points:
		lowest = lowest.min(Vector2(point[0], point[1]))
		highest = highest.max(Vector2(point[0], point[1]))
	var scale_to := (height - PADDING * 2.0) / maxf(highest.y - lowest.y, 1e-6)
	if backdrop == null:
		return (highest.x - lowest.x) * scale_to + PADDING * 2.0
	return (backdrop.east - backdrop.west) * scale_to


## The places whose names come first where not all fit: those that are named
## elsewhere on the page.
func name_first(names: PackedStringArray) -> void:
	if names != _first:
		_first = names
		queue_redraw()


## The points where they are drawn: the whole road inside, its shape kept.
func placed() -> PackedVector2Array:
	var list := PackedVector2Array()
	if points.size() < 2:
		return list
	var to_screen := _to_screen()
	for point: Array in points:
		list.append(to_screen * Vector2(point[0], -point[1]))
	return list


## From the map (south downwards) to where it is drawn.
func _to_screen() -> Transform2D:
	var bounds := Rect2(Vector2(points[0][0], -points[0][1]), Vector2.ZERO)
	for point: Array in points:
		bounds = bounds.expand(Vector2(point[0], -point[1]))
	var room := size - Vector2.ONE * PADDING * 2.0
	var scale_to := minf(room.x / maxf(bounds.size.x, 1e-6), room.y / maxf(bounds.size.y, 1e-6))
	return Transform2D(0.0, Vector2.ONE * scale_to, 0.0, size / 2.0 - bounds.get_center() * scale_to)


## The colour the line and its names stand on.
func ground() -> Color:
	if backdrop == null:
		return Tokens.c("bg")
	return Color(backdrop.dark_paper if Tokens.dark else backdrop.light_paper)


## The background: a plain ground, or the world's map on its paper.
func _draw_ground() -> void:
	Draw.rounded(self, Rect2(Vector2.ZERO, size), ground(), 6.0)
	if backdrop == null or points.size() < 2:
		return
	var picture := picture_of(backdrop.dark_path if Tokens.dark else backdrop.light_path)
	if picture == null:
		return
	var at := backdrop_rect()
	# What of the pane the picture covers, with the pane's round corners.
	var covered := PackedVector2Array([at.position, Vector2(at.end.x, at.position.y), at.end,
		Vector2(at.position.x, at.end.y)])
	for part in Geometry2D.intersect_polygons(Draw.rounded_points(Rect2(Vector2.ZERO, size), 6.0), covered):
		var shares := PackedVector2Array()
		for point in part:
			shares.append((point - at.position) / at.size)
		draw_colored_polygon(part, Color.WHITE, shares, picture)


## Where the whole of the world's map lies, in the control's coordinates.
func backdrop_rect() -> Rect2:
	var to_screen := _to_screen()
	var from := to_screen * Vector2(backdrop.west, -backdrop.north)
	return Rect2(from, to_screen * Vector2(backdrop.east, -backdrop.south) - from)


## A picture of a world as a texture with mipmaps; null if it cannot be read.
static func picture_of(path: String) -> ImageTexture:
	if not _pictures.has(path):
		var image := PictureFile.read(path)
		if image == null:
			return null
		image.generate_mipmaps()
		_pictures[path] = ImageTexture.create_from_image(image)
	return _pictures[path]


func _draw() -> void:
	_draw_ground()
	var road := placed()
	if road.is_empty():
		return
	if contours:
		var middle := Vector2.ZERO
		for point in road:
			middle += point / road.size()
		for ring: float in [0.55, 0.8, 1.22, 1.5, 1.8]:
			var around := PackedVector2Array()
			for point in road:
				around.append(middle + (point - middle) * ring)
			around.append(around[0])
			draw_polyline(around, Color(Tokens.c("muted"), 0.3), 1.0, true)
	draw_polyline(road, Color(ground(), 0.9), line + 3.0, true)
	draw_polyline(road, Tokens.c("accent"), line, true)
	draw_circle(road[0], line + 2.5, ground(), true, -1.0, true)
	draw_circle(road[0], line + 2.5, Tokens.c("text"), false, 2.0, true)
	if ends == Ends.ONE_WAY:
		var box := Rect2(road[road.size() - 1], Vector2.ZERO).grow(line + 2.0)
		draw_rect(box.grow(2.0), ground())
		draw_rect(box, Tokens.c("text"))
	var written := labels()
	# A place has a dot where its name is said.
	for mark in written:
		if mark.has("at"):
			draw_circle(mark.at, 3.5, Tokens.c("text"), true, -1.0, true)
	for mark in written:
		var face := Fonts.face(mark.face)
		draw_string_outline(face, mark.foot, mark.words, HORIZONTAL_ALIGNMENT_LEFT, -1, Tokens.size("tiny"), 4,
			ground())
		draw_string(face, mark.foot, mark.words, HORIZONTAL_ALIGNMENT_LEFT, -1, Tokens.size("tiny"), Tokens.c("text"))
	if metres_per_unit > 0.0:
		_draw_scale(road)


## Where each of several texts goes, in the order they come in: `wanted` has for
## each the places it may take, {words, foot, box}, its best first. It takes the
## first that is inside `within` and clear of `taken` and of the texts before
## it, and is left out where there is none: no text lies on another.
static func clear_of(wanted: Array, taken: Array[Rect2], within: Rect2) -> Array[Dictionary]:
	var used := taken.duplicate()
	var list: Array[Dictionary] = []
	for places: Array in wanted:
		for place: Dictionary in places:
			var box: Rect2 = place.box
			if within.encloses(box) and not used.any(func(other: Rect2) -> bool: return other.intersects(box)):
				used.append(box)
				list.append(place)
				break
	return list


## The words on the road, {words, foot, box, face}: at the start and the finish
## of a race first, then at the places, those of `name_first` before the others
## and else in the order along the road. A place also has `at`, its point.
func labels() -> Array[Dictionary]:
	var road := placed()
	if road.is_empty():
		return []
	var wanted: Array = []
	match ends:
		Ends.LOOP:
			wanted.append(_end_places("Start and finish", road[0]))
		Ends.ONE_WAY:
			wanted.append(_end_places("Start", road[0]))
			wanted.append(_end_places("Finish", road[road.size() - 1]))
	var to_screen := _to_screen()
	var font_size := Tokens.size("tiny")
	var ordered := landmarks.filter(func(one: CoreTypes.Landmark) -> bool: return _first.has(one.name))
	ordered.append_array(landmarks.filter(
		func(one: CoreTypes.Landmark) -> bool: return not _first.has(one.name)))
	for one: CoreTypes.Landmark in ordered:
		var at := to_screen * Vector2(one.x, -one.y)
		var wide := _wide(one.name, "medium")
		var sides: Array = []
		for x: float in [at.x + 8.0, at.x - 8.0 - wide]:
			sides.append({"words": one.name, "face": "medium", "at": at, "foot": Vector2(x, at.y + font_size * 0.36),
				"box": Rect2(x, at.y - font_size / 2.0 - 2.0, wide, font_size + 4.0)})
		if at.x + 8.0 + wide > size.x - 4.0:
			sides.reverse()
		wanted.append(sides)
	return clear_of(wanted, _marked(road), Rect2(Vector2.ZERO, size))


func _wide(words: String, face: String) -> float:
	return Fonts.face(face).get_string_size(words, HORIZONTAL_ALIGNMENT_LEFT, -1, Tokens.size("tiny")).x


## The places the word at an end may take: under its point, else above it, else
## a line further under or above, past another word there.
func _end_places(words: String, at: Vector2) -> Array:
	var font_size := Tokens.size("tiny")
	var wide := _wide(words, "semibold")
	var middle := clampf(at.x - wide / 2.0, 4.0, maxf(size.x - wide - 4.0, 4.0))
	var under := at.y + line + 17.0
	var above := at.y - line - 9.0
	var next := font_size + 4.0
	return [under, above, under + next, above - next].map(
		func(y: float) -> Dictionary:
			var foot := Vector2(middle, y)
			return {"words": words, "face": "semibold", "foot": foot,
				"box": Rect2(foot - Vector2(0, font_size), Vector2(wide, font_size + 4.0))})


## What no word may cover: the start's ring, the scale and north.
func _marked(road: PackedVector2Array) -> Array[Rect2]:
	var taken: Array[Rect2] = [Rect2(road[0], Vector2.ZERO).grow(line + 3.0)]
	if metres_per_unit > 0.0:
		var font_size := Tokens.size("tiny")
		taken.append(Rect2(8.0, size.y - 24.0 - font_size, size.x * 0.22 + 8.0, font_size + 20.0))
		taken.append(Rect2(size.x - 28.0, 10.0, 20.0, 34.0))
	return taken


func _draw_scale(road: PackedVector2Array) -> void:
	# Pixels for a metre, from two points of the road far apart on the map.
	var first := Vector2(points[0][0], -points[0][1])
	var pixels_per_metre := 0.0
	for i in points.size():
		var away := first.distance_to(Vector2(points[i][0], -points[i][1]))
		if away > 0.2:
			pixels_per_metre = road[0].distance_to(road[i]) / (away * metres_per_unit)
			break
	if pixels_per_metre <= 0.0:
		return
	var metres := 100.0
	for step: float in [200, 500, 1000, 2000, 5000, 10000, 20000, 50000]:
		if step * pixels_per_metre <= size.x * 0.22:
			metres = step
	var foot := Vector2(12, size.y - 12)
	var wide := metres * pixels_per_metre
	var ink := Tokens.c("text_soft")
	draw_line(foot, foot + Vector2(wide, 0), ink, 1.5)
	for end: float in [0.0, wide]:
		draw_line(foot + Vector2(end, -4), foot + Vector2(end, 4), ink, 1.5)
	var words := "%d m" % int(metres) if metres < 1000.0 else "%d km" % int(metres / 1000.0)
	var font := Fonts.face("medium")
	var font_size := Tokens.size("tiny")
	# Over the middle of the bar, or from its start where the bar is the shorter:
	# the words are never cut to it.
	var said := font.get_string_size(words, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size).x
	draw_string(font, foot + Vector2(maxf((wide - said) / 2.0, 0.0), -10), words, HORIZONTAL_ALIGNMENT_LEFT, -1,
		font_size, ink)
	var north := Vector2(size.x - 18, 14)
	draw_colored_polygon(PackedVector2Array([north, north + Vector2(5, 13), north + Vector2(0, 10),
		north + Vector2(-5, 13)]), ink)
	draw_string(font, north + Vector2(-10, 27), "N", HORIZONTAL_ALIGNMENT_CENTER, 20, font_size, ink)
