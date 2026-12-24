class_name RouteMap
extends Control
## A road seen from above, north up: its line, where it starts, and for a road
## somewhere on Earth a scale. It is drawn so that map tiles can sit under the
## line later (`_draw_ground`). Without a place to show, contour lines can stand
## around it.

## Room left around the line.
const PADDING := 18.0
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


func _init(road_points: Array = [], with_contours := false) -> void:
	points = road_points
	contours = with_contours
	clip_contents = true
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	custom_minimum_size = Vector2(40, 40)
	resized.connect(queue_redraw)


## The road of a preview: its map, and the scale its place on Earth gives.
static func of(preview: CoreTypes.RoutePreview) -> RouteMap:
	var map := RouteMap.new(preview.map)
	map.landmarks = preview.landmarks
	var track := preview.track
	if track != null and preview.map.size() > 1:
		var west_to_east: float = (track.east - track.west) * 111320.0 \
			* cos(deg_to_rad((track.north + track.south) / 2.0))
		var lowest := INF
		var highest := -INF
		for point: Array in preview.map:
			lowest = minf(lowest, point[0])
			highest = maxf(highest, point[0])
		if highest - lowest > 0.01:
			map.metres_per_unit = west_to_east / (highest - lowest)
	return map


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


## The background: a plain ground; tiles will go here.
func _draw_ground() -> void:
	Draw.rounded(self, Rect2(Vector2.ZERO, size), Tokens.c("bg"), 6.0)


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
	draw_polyline(road, Color(Tokens.c("bg"), 0.9), line + 3.0, true)
	draw_polyline(road, Tokens.c("accent"), line, true)
	draw_circle(road[0], line + 2.5, Tokens.c("bg"), true, -1.0, true)
	draw_circle(road[0], line + 2.5, Tokens.c("text"), false, 2.0, true)
	_draw_landmarks()
	if metres_per_unit > 0.0:
		_draw_scale(road)


## A dot for each place and its name beside it, towards the inside; a name that
## would cover another is left out.
func _draw_landmarks() -> void:
	if landmarks.is_empty():
		return
	var to_screen := _to_screen()
	var font := Fonts.face("medium")
	var font_size := Tokens.size("tiny")
	var taken: Array[Rect2] = []
	for one in landmarks:
		var at := to_screen * Vector2(one.x, -one.y)
		draw_circle(at, 3.5, Tokens.c("text"), true, -1.0, true)
		var wide := font.get_string_size(one.name, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size).x
		var left := at.x + 8.0 + wide > size.x - 4.0
		var box := Rect2(at.x - 8.0 - wide if left else at.x + 8.0, at.y - font_size / 2.0 - 2.0,
			wide, font_size + 4.0)
		if taken.any(func(other: Rect2) -> bool: return other.intersects(box)):
			continue
		taken.append(box)
		var foot := Vector2(box.position.x, at.y + font_size * 0.36)
		draw_string_outline(font, foot, one.name, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size, 4, Tokens.c("bg"))
		draw_string(font, foot, one.name, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size, Tokens.c("text"))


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
	draw_string(font, foot + Vector2(0, -7), words, HORIZONTAL_ALIGNMENT_CENTER, wide, font_size, ink)
	var north := Vector2(size.x - 18, 14)
	draw_colored_polygon(PackedVector2Array([north, north + Vector2(5, 13), north + Vector2(0, 10),
		north + Vector2(-5, 13)]), ink)
	draw_string(font, north + Vector2(-10, 27), "N", HORIZONTAL_ALIGNMENT_CENTER, 20, font_size, ink)
