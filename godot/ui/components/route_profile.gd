class_name RouteProfile
extends Control
## The heights of a route from its start to its end, as the preview's slices say
## them, coloured in its bands, with the names of its places above the road. It
## is a lap, or the whole of a road that has none.

## The places whose names it has room for, so that a map beside it can name the
## same ones.
signal named(names: PackedStringArray)

const FOOT := 16.0
const HEAD := 14.0
## The room the names of places take above the road.
const NAMES := 14.0

var _preview: CoreTypes.RoutePreview


func _init(preview: CoreTypes.RoutePreview) -> void:
	_preview = preview
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	custom_minimum_size = Vector2(40, 84 if preview.landmarks.is_empty() else 84 + NAMES)
	resized.connect(queue_redraw)


func _draw() -> void:
	var slices := _preview.slices
	if slices.is_empty():
		return
	var base := size.y - FOOT
	var head := HEAD if _preview.landmarks.is_empty() else HEAD + NAMES
	var tall := base - head
	var top := PackedVector2Array()
	for i in slices.size():
		top.append(Vector2(size.x * i / slices.size(), base - 3.0 - slices[i].from * (tall - 3.0)))
	top.append(Vector2(size.x, base - 3.0 - slices[-1].to * (tall - 3.0)))
	_fill(top, 0.0, 1.0, base, Color(Tokens.c("text"), 0.12))
	for band in _preview.bands:
		_fill(top, band.from, band.to, base, Color(Tokens.ramp(band.steepness), 0.85))
	draw_polyline(top, Tokens.c("text_soft"), 1.5, true)
	var font := Fonts.face("regular")
	var small := Tokens.size("tiny")
	var ink := Tokens.c("muted")
	_draw_landmarks(top, base)
	draw_string(font, Vector2(0, HEAD - 3.0), _preview.highest_text, HORIZONTAL_ALIGNMENT_RIGHT, size.x, small, ink)
	draw_string(font, Vector2(0, size.y - 3.0), _preview.start_text, HORIZONTAL_ALIGNMENT_LEFT, -1, small, ink)
	draw_string(font, Vector2(0, size.y - 3.0), _preview.end_text, HORIZONTAL_ALIGNMENT_RIGHT, size.x, small, ink)


## A hair from the road up to each place's name; a place whose name would cover
## the one before it, or the highest point's figure, is left out.
func _draw_landmarks(top: PackedVector2Array, base: float) -> void:
	var font := Fonts.face("medium")
	var font_size := Tokens.size("tiny")
	var names := PackedStringArray()
	var free_from := 0.0
	var free_to := size.x - font.get_string_size(_preview.highest_text, HORIZONTAL_ALIGNMENT_LEFT, -1,
		font_size).x - 10.0
	for one in _preview.landmarks:
		var share := one.at_m / _preview.length_m
		var x := clampf(share, 0.0, 1.0) * size.x
		var wide := font.get_string_size(one.name, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size).x
		var from := clampf(x - wide / 2.0, 0.0, maxf(size.x - wide, 0.0))
		if from < free_from or from + wide > free_to:
			continue
		free_from = from + wide + 10.0
		draw_line(Vector2(x, _height(top, share)), Vector2(x, HEAD), Color(Tokens.c("text"), 0.4), 1.0)
		draw_string(font, Vector2(from, HEAD - 3.0), one.name, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size,
			Tokens.c("text_soft"))
		names.append(one.name)
	named.emit(names)


## The height of the line at a share of the way.
func _height(top: PackedVector2Array, share: float) -> float:
	var at := clampf(share, 0.0, 1.0) * (top.size() - 1)
	var i := mini(int(at), top.size() - 2)
	return lerpf(top[i].y, top[i + 1].y, at - i)


func _fill(top: PackedVector2Array, from: float, to: float, base: float, colour: Color) -> void:
	from = clampf(from, 0.0, 1.0)
	to = clampf(to, 0.0, 1.0)
	if (to - from) * size.x < 0.5:
		return
	var shape := PackedVector2Array([Vector2(from * size.x, base), Vector2(from * size.x, _height(top, from))])
	for point in top:
		if point.x > from * size.x and point.x < to * size.x:
			shape.append(point)
	shape.append(Vector2(to * size.x, _height(top, to)))
	shape.append(Vector2(to * size.x, base))
	draw_colored_polygon(shape, colour)
