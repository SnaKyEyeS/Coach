class_name Draw
## What custom-drawn controls share. Text is placed by its baseline, so that a
## number and its unit, or two sizes side by side, stand on one line.


static func width(text: String, size: int, weight := "regular", spacing := 0) -> float:
	return Fonts.tracked(weight, spacing).get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, size).x


## Draws with the baseline at `at`; `align` places `at.x`. Returns the advance.
static func text(on: CanvasItem, at: Vector2, value: String, size: int, colour: Color,
		weight := "regular", align := HORIZONTAL_ALIGNMENT_LEFT, spacing := 0) -> float:
	var font := Fonts.tracked(weight, spacing)
	var w := font.get_string_size(value, HORIZONTAL_ALIGNMENT_LEFT, -1, size).x
	var x := at.x
	if align == HORIZONTAL_ALIGNMENT_CENTER:
		x -= w / 2.0
	elif align == HORIZONTAL_ALIGNMENT_RIGHT:
		x -= w
	on.draw_string(font, Vector2(round(x), round(at.y)), value, HORIZONTAL_ALIGNMENT_LEFT, -1, size, colour)
	return w


## Baseline of a line whose box begins at `top` and is `line` high, as CSS does it.
static func baseline(top: float, size: int, line: float, weight := "regular") -> float:
	var font := Fonts.face(weight)
	var ascent := font.get_ascent(size)
	return top + (line - ascent - font.get_descent(size)) / 2.0 + ascent


static func rounded(on: CanvasItem, rect: Rect2, fill: Color, radius := 0.0, edge := Color.TRANSPARENT,
		width := 1) -> void:
	var style := ThemeBuilder.box(fill, edge, int(radius), width)
	on.draw_style_box(style, rect)


## The outline of a rectangle with rounded corners, to clip with.
static func rounded_points(rect: Rect2, radius: float) -> PackedVector2Array:
	var points := PackedVector2Array()
	var centres := [rect.end - Vector2(radius, radius), Vector2(rect.position.x + radius, rect.end.y - radius),
		rect.position + Vector2(radius, radius), Vector2(rect.end.x - radius, rect.position.y + radius)]
	for corner in 4:
		for step in 5:
			points.append(centres[corner] + Vector2.from_angle((corner + step / 4.0) * PI / 2.0) * radius)
	return points


## A rectangle with its corners rounded one by one: top left, top right, bottom
## right, bottom left.
static func corners(on: CanvasItem, rect: Rect2, fill: Color, radii: Array) -> void:
	var style := ThemeBuilder.box(fill, Color.TRANSPARENT, 0)
	style.corner_radius_top_left = radii[0]
	style.corner_radius_top_right = radii[1]
	style.corner_radius_bottom_right = radii[2]
	style.corner_radius_bottom_left = radii[3]
	on.draw_style_box(style, rect)


static func dot(on: CanvasItem, centre: Vector2, radius: float, colour: Color, hollow := false) -> void:
	if hollow:
		on.draw_arc(centre, radius - 0.5, 0.0, TAU, 24, colour, 1.0, true)
	else:
		on.draw_circle(centre, radius, colour, true, -1.0, true)


static func dashed_box(on: CanvasItem, rect: Rect2, colour: Color, radius := 8.0) -> void:
	var r := rect.grow(-0.5)
	var sides := [
		[Vector2(r.position.x + radius, r.position.y), Vector2(r.end.x - radius, r.position.y)],
		[Vector2(r.end.x, r.position.y + radius), Vector2(r.end.x, r.end.y - radius)],
		[Vector2(r.end.x - radius, r.end.y), Vector2(r.position.x + radius, r.end.y)],
		[Vector2(r.position.x, r.end.y - radius), Vector2(r.position.x, r.position.y + radius)],
	]
	for side in sides:
		on.draw_dashed_line(side[0], side[1], colour, 1.0, 4.0)
	var centres := [
		[Vector2(r.end.x - radius, r.position.y + radius), -PI / 2],
		[Vector2(r.end.x - radius, r.end.y - radius), 0.0],
		[Vector2(r.position.x + radius, r.end.y - radius), PI / 2],
		[Vector2(r.position.x + radius, r.position.y + radius), PI],
	]
	for corner in centres:
		# Two dashes a corner, as the straight sides have them.
		for part in [0.08, 0.58]:
			var from: float = corner[1] + PI / 2 * part
			on.draw_arc(corner[0], radius, from, from + PI / 2 * 0.34, 4, colour, 1.0, true)


## The bar profile of a workout from the core's blocks (edges and heights 0 to 1).
## `dim` fades everything up to `position`, what has been ridden.
static func blocks(on: CanvasItem, rect: Rect2, list: Array, gap: float, radius: float,
		position := -1.0, dim := 0.45) -> void:
	for block in list:
		var x0 := rect.position.x + rect.size.x * float(block.left)
		var x1 := rect.position.x + rect.size.x * float(block.right)
		if float(block.right) < 0.999:
			x1 -= gap
		if x1 - x0 < 1.0:
			x1 = x0 + 1.0
		var h0 := rect.size.y * clampf(float(block.left_height), 0.0, 1.0)
		var h1 := rect.size.y * clampf(float(block.right_height), 0.0, 1.0)
		var colour := Tokens.zone(block.zone)
		if position >= 0.0 and float(block.right) <= position:
			colour.a = dim
		var bottom := rect.end.y
		if absf(h0 - h1) < 0.5:
			var r := int(min(radius, (x1 - x0) / 2.0, h0 / 2.0))
			rounded(on, Rect2(x0, bottom - h0, x1 - x0, h0), colour, r)
		else:
			var points := PackedVector2Array([Vector2(x0, bottom), Vector2(x0, bottom - h0),
				Vector2(x1, bottom - h1), Vector2(x1, bottom)])
			on.draw_colored_polygon(points, colour)
			on.draw_polyline(points + PackedVector2Array([points[0]]), colour, 0.5, true)
