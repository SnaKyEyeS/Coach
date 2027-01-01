extends "res://ui/screens/ride/b2/piece.gd"
## The workout bottom centre, with no panel behind it: a soft shade over the
## foot of the picture, the steps as blocks, the power ridden as a white line,
## where the rider is, and a text under each end. It lies along the whole bottom
## of the screen, HEIGHT design units high; the plot keeps LEFT and RIGHT free.
## When it shows a part of the workout, the whole is drawn under it as a
## hairline above with that part marked. The window glides from one the core says
## to the next.
## On the plain screen (`page`) it is the same in the theme's colours and takes
## the whole of its room: solid blocks, the past faded, nothing under the ends.

const HEIGHT := 220.0
const LEFT := 484.0
const RIGHT := 416.0
## The heights of the blocks and of the line are on a scale where 1 is this high.
const SCALE := 120.0
const SCALE_WINDOWED := 102.0
## The foot of the plot, above the bottom of the piece.
const FOOT := 42.0
## The hairline's box: its top and height.
const HAIR_TOP := 43.0
const HAIR_HEIGHT := 26.0
## On the plain screen: the hairline's top, and the room above the blocks with
## and without it, for the marks of what goes over.
const PAGE_HAIR_TOP := 2.0
const PAGE_TOP := 14.0
const PAGE_TOP_WINDOWED := 40.0
## A window glides to the next in about the time between two snapshots.
const GLIDE_S := 1.0


## A step, or a part of one: from `left` to `right` of the whole workout, 0 to 1,
## its top from `left_height` to `right_height`.
class Block extends RefCounted:
	var left := 0.0
	var right := 0.0
	var left_height := 0.0
	var right_height := 0.0
	var zone := 0
	## Written at its foot in a window, if it fits: "228 W".
	var label := ""
	## A step ridden as the rider likes: no target, so only outlined.
	var free := false
	## False where there is no height to draw: then a pale band, sides only.
	var has_height := true

	func _init(from := 0.0, to := 0.0, high_from := 0.0, high_to := 0.0, number := 0) -> void:
		left = from
		right = to
		left_height = high_from
		right_height = high_to
		zone = number


var blocks: Array[Block] = []
## The power ridden, evenly spaced over the whole workout; NAN where there is none.
var heights := PackedFloat32Array()
## Where the rider is in the whole, 0 to 1.
var now := 0.0
## The part of the whole that is shown.
var from := 0.0
var to := 1.0
## The block that is about to begin, drawn solid and outlined; -1 if none.
var next := -1
## Written in it, if it is wide enough: "95 W".
var next_text := ""
## Under the ends of the plot: a figure and the word after it.
var left_figure := ""
var left_word := ""
var right_figure := ""
var right_word := ""
## The plot keeps this much free at its sides.
var margin_left := LEFT
var margin_right := RIGHT
## On a page rather than over a picture: it brings its own dark ground.
var boxed := false
## The window last asked for, and the glide towards it.
var _aim := Vector2.ZERO
var _has_aim := false
var _glide: Tween


## Shows from `a` to `b` of the whole. From a window that overlaps it, it glides
## there; the first one and one elsewhere are shown at once.
func window(a: float, b: float) -> void:
	var aim := Vector2(a, b)
	if _has_aim and aim.is_equal_approx(_aim):
		return
	var jump := not _has_aim or a >= _aim.y or b <= _aim.x or not is_inside_tree()
	_aim = aim
	_has_aim = true
	if _glide:
		_glide.kill()
	if jump:
		_move(aim)
		return
	_glide = create_tween()
	_glide.tween_method(_move, Vector2(from, to), aim, GLIDE_S)


func _move(shown: Vector2) -> void:
	from = shown.x
	to = shown.y
	queue_redraw()


func is_whole() -> bool:
	return from <= 0.0 and to >= 1.0


## The plot, in design units.
func plot() -> Rect2:
	if page:
		var top := PAGE_TOP if is_whole() else PAGE_TOP_WINDOWED
		return Rect2(margin_left, top, maxf(size.x / k - margin_left - margin_right, 1.0),
			maxf(size.y / k - top, 1.0))
	var height := SCALE if is_whole() else SCALE_WINDOWED
	return Rect2(margin_left, HEIGHT - FOOT - height, maxf(size.x / k - margin_left - margin_right, 1.0), height)


## Where a place in the whole stands on the plot, in design units.
func x_of(place: float) -> float:
	var area := plot()
	return area.position.x + area.size.x * (place - from) / maxf(to - from, 1e-6)


func y_of(height: float) -> float:
	var area := plot()
	# Above the box the line runs along its top, with a mark: see `_paint_over`.
	return area.end.y - area.size.y * clampf(height, 0.0, 1.0)


## The parts of the blocks that are drawn: {block, a, b, done, next, free,
## has_height}, `a`
## and `b` places in the whole. A block the rider is in is in two parts.
func parts() -> Array:
	var list := []
	for i in blocks.size():
		var a := maxf(blocks[i].left, from)
		var b := minf(blocks[i].right, to)
		if b <= a:
			continue
		if now > a and now < b:
			list.append({"block": i, "a": a, "b": now, "done": true, "next": false})
			list.append({"block": i, "a": now, "b": b, "done": false, "next": i == next})
		else:
			list.append({"block": i, "a": a, "b": b, "done": b <= now, "next": i == next})
	for part: Dictionary in list:
		part.free = blocks[part.block].free
		part.has_height = blocks[part.block].has_height
	return list


## The white line in its unbroken stretches, in design units: a gap in the
## heights is a gap in the line.
func runs() -> Array[PackedVector2Array]:
	var list: Array[PackedVector2Array] = []
	var run := PackedVector2Array()
	var step := 1.0 / maxf(heights.size() - 1, 1)
	for i in heights.size():
		var place := i * step
		var seen := place >= from - 1e-6 and place <= minf(to, now) + 1e-6
		if seen and not is_nan(heights[i]):
			run.append(Vector2(x_of(place), y_of(heights[i])))
		elif not run.is_empty():
			list.append(run)
			run = PackedVector2Array()
	if not run.is_empty():
		list.append(run)
	return list


## Where the dot stands: at the end of the line, if the line reaches the rider;
## else (-1, -1).
func dot() -> Vector2:
	var list := runs()
	if list.is_empty() or now < from or now > to:
		return Vector2(-1, -1)
	var last := list[-1][-1]
	var spacing := plot().size.x / maxf(heights.size() - 1, 1) / maxf(to - from, 1e-6)
	return Vector2(x_of(now), last.y) if x_of(now) - last.x <= spacing + 1.0 else Vector2(-1, -1)


func paint() -> void:
	_paint_shade()
	for part: Dictionary in parts():
		_paint_part(part)
	_paint_next()
	if not is_whole():
		_paint_labels()
	_paint_line()
	_paint_over()
	if not is_whole():
		_paint_hairline()
	_paint_ends()


func _paint_shade() -> void:
	if page:
		return
	if boxed:
		Draw.rounded(self, Rect2(Vector2.ZERO, size), Tokens.ride("dot_edge"), px(12))
		return
	var shade := Tokens.ride("shade")
	var stops := [[0.0, 0.0], [0.45, 0.22], [1.0, 0.5]]
	for i in stops.size() - 1:
		var top: float = size.y * stops[i][0]
		var bottom: float = size.y * stops[i + 1][0]
		var above := Color(shade, stops[i][1])
		var below := Color(shade, stops[i + 1][1])
		draw_polygon(PackedVector2Array([Vector2(0, top), Vector2(size.x, top), Vector2(size.x, bottom),
			Vector2(0, bottom)]), PackedColorArray([above, above, below, below]))


## The height of a block's top at a place in the whole.
func _height_at(block: Block, place: float) -> float:
	var share := (place - block.left) / maxf(block.right - block.left, 1e-6)
	return lerpf(block.left_height, block.right_height, share)


## The ends of a part's top, in pixels, with the gap to its neighbours.
func _top(part: Dictionary) -> PackedVector2Array:
	var block: Block = blocks[part.block]
	var x0 := x_of(part.a)
	var x1 := x_of(part.b)
	var gap := minf(2.0, (x1 - x0) * 0.15) / 2.0
	return PackedVector2Array([at(x0 + gap, y_of(_height_at(block, part.a))),
		at(x1 - gap, y_of(_height_at(block, part.b)))])


func _paint_part(part: Dictionary) -> void:
	var top := _top(part)
	var base := px(plot().end.y)
	if top[1].x - top[0].x < 0.5:
		return
	if not part.has_height:
		var ceiling := px(plot().position.y)
		var faded := 0.5 if part.done else 1.0
		draw_rect(Rect2(top[0].x, ceiling, top[1].x - top[0].x, base - ceiling), Color(colour("muted"), 0.16 * faded))
		for x: float in [top[0].x, top[1].x]:
			draw_line(Vector2(x, ceiling), Vector2(x, base), Color(colour("muted"), faded), px(1.5), true)
		return
	# At least a pixel high, or there is no shape to fill.
	var shape := PackedVector2Array([Vector2(top[0].x, base), Vector2(top[0].x, minf(top[0].y, base - 1.0)),
		Vector2(top[1].x, minf(top[1].y, base - 1.0)), Vector2(top[1].x, base)])
	if part.free:
		# No fill and no line to follow: its outline, dark under light.
		shape.append(shape[0])
		draw_polyline(shape, Color(colour("shade"), 0.7), px(4), true)
		draw_polyline(shape, Color(colour("muted"), 0.6 if part.done else 1.0), px(1.5), true)
		return
	var tone := zone_colour(blocks[part.block].zone)
	if page:
		draw_colored_polygon(shape, Color(tone, 0.4 if part.done else 1.0))
		return
	var shade := colour("shade")
	draw_colored_polygon(shape, Color(shade, 0.42 if part.done else 0.5))
	draw_colored_polygon(shape, Color(tone, 0.95 if part.next else 0.3 if part.done else 0.62))
	draw_line(top[0], top[1], Color(shade, 0.7), px(5), true)
	draw_line(top[0], top[1], Color(tone, 0.75 if part.done else 1.0), px(2.5), true)


func _paint_next() -> void:
	for part: Dictionary in parts():
		if not part.next:
			continue
		var top := _top(part)
		var base := px(plot().end.y)
		if part.has_height:
			draw_polyline(PackedVector2Array([Vector2(top[0].x, base), top[0], top[1], Vector2(top[1].x, base)]),
				colour("ink"), px(2.5), true)
		else:
			# No top: there is no height to aim for.
			for x: float in [top[0].x, top[1].x]:
				draw_line(Vector2(x, px(plot().position.y)), Vector2(x, base), colour("ink"), px(2.5), true)
		if next_text and next_width() >= 60.0:
			write(Vector2((top[0].x + top[1].x) / 2.0, base - px(14)), next_text, 22, colour("on_zone"),
				"semibold", HORIZONTAL_ALIGNMENT_CENTER)


## The blocks of a window wide enough to say what they ask for.
func _paint_labels() -> void:
	for part: Dictionary in parts():
		var block: Block = blocks[part.block]
		var wide := px(x_of(part.b) - x_of(part.a))
		if block.label and not part.done and not part.next and advance(block.label, 14, "semibold") + px(4) <= wide:
			write(at((x_of(part.a) + x_of(part.b)) / 2.0, plot().end.y - 9.0), block.label, 14,
				colour("on_zone" if page else "ink"),
				"semibold", HORIZONTAL_ALIGNMENT_CENTER)


## How wide the next block is drawn, in design units.
func next_width() -> float:
	for part: Dictionary in parts():
		if part.next:
			return x_of(part.b) - x_of(part.a)
	return 0.0


func _paint_line() -> void:
	for run in runs():
		if run.size() < 2:
			continue
		var line := PackedVector2Array()
		for point in run:
			line.append(point * k)
		draw_polyline(line, Color(colour("shadow"), 0.7), px(5), true)
		draw_polyline(line, colour("line"), px(2), true)
	if now < from or now > to:
		return
	var area := plot()
	var x := px(x_of(now))
	var top := Vector2(x, px(area.position.y - 4))
	var bottom := Vector2(x, px(area.end.y))
	draw_line(top, bottom, Color(colour("shadow"), 0.7), px(5))
	draw_line(top, bottom, colour("line"), px(2))
	var centre := dot()
	if centre.x >= 0.0:
		draw_circle(centre * k, px(8.5), colour("dot_edge"), true, -1.0, true)
		draw_circle(centre * k, px(5.5), colour("line"), true, -1.0, true)


## The highest place of each stretch of the line that goes over the top of the
## box (a sprint), in design units.
func over_marks() -> PackedVector2Array:
	var marks := PackedVector2Array()
	var step := 1.0 / maxf(heights.size() - 1, 1)
	var highest := 1.0
	var where := -1.0
	for i in heights.size() + 1:
		var place := i * step
		var over := i < heights.size() and not is_nan(heights[i]) and heights[i] > 1.0 \
			and place >= from - 1e-6 and place <= minf(to, now) + 1e-6
		if over:
			if heights[i] > highest:
				highest = heights[i]
				where = place
		elif where >= 0.0:
			marks.append(Vector2(x_of(where), plot().position.y))
			highest = 1.0
			where = -1.0
	return marks


func _paint_over() -> void:
	for mark in over_marks():
		var tip := (mark + Vector2(0, -12)) * k
		var points := PackedVector2Array([tip, (mark + Vector2(7, -3)) * k, (mark + Vector2(-7, -3)) * k])
		draw_colored_polygon(points, colour("line"))
		points.append(tip)
		draw_polyline(points, Color(colour("shadow"), 0.7), maxf(px(1), 1.0), true)


func _paint_hairline() -> void:
	var area := plot()
	var whole := func(place: float) -> float: return area.position.x + area.size.x * place
	_paint_hair_ground()
	var foot := hair_top() + HAIR_HEIGHT - 3.0
	for block in blocks:
		var x0: float = whole.call(block.left)
		var tone := zone_colour(block.zone)
		var tall := clampf(block.left_height, 0.1, 1.0) * 18.0
		var mark := box(x0, foot - tall, maxf(whole.call(block.right) - x0 - 1.0, 1.0), tall)
		var strength := 0.45 if block.right <= now else 1.0
		if not block.has_height:
			draw_rect(box(x0, foot - 18.0, maxf(whole.call(block.right) - x0 - 1.0, 1.0), 18.0),
				Color(tone, 0.25 * strength))
		elif block.free:
			draw_rect(mark, Color(tone, strength), false, maxf(px(1), 1.0))
		else:
			draw_rect(mark, Color(tone, strength))
	_paint_hair_window(from, to, now)


func _paint_hair_ground() -> void:
	var area := plot()
	var ground := colour("raised") if page else Color(colour("shade"), 0.55)
	Draw.rounded(self, box(area.position.x - 4, hair_top(), area.size.x + 8, HAIR_HEIGHT), ground, px(4))


## The part of the whole that is shown, and where the rider is: shares of it.
func _paint_hair_window(a: float, b: float, rider: float) -> void:
	var area := plot()
	var start := area.position.x + area.size.x * a
	Draw.rounded(self, box(start, hair_top() - 1.0, area.size.x * (b - a), HAIR_HEIGHT + 2.0), Color.TRANSPARENT,
		px(3), colour("ink"), maxi(1, int(px(2))))
	draw_rect(box(area.position.x + area.size.x * rider - 1.5, hair_top(), 3, HAIR_HEIGHT), colour("line"))


func hair_top() -> float:
	return PAGE_HAIR_TOP if page else HAIR_TOP


func _paint_ends() -> void:
	var area := plot()
	var base := px(HEIGHT - 13.0)
	var x := px(area.position.x)
	if left_figure:
		x += _glowing(Vector2(x, base), left_figure, 26, "ink", "semibold") + px(6)
	_glowing(Vector2(x, base), left_word, 16, "soft")
	x = px(area.end.x)
	if right_word:
		x -= _glowing(Vector2(x, base), right_word, 16, "soft", "regular", true) + px(6)
	_glowing(Vector2(x, base), right_figure, 26, "ink", "semibold", true)


## Text on the bare picture, with a dark glow around it. Returns its width.
func _glowing(where: Vector2, text: String, size_name: int, colour: String, weight := "regular",
		at_end := false) -> float:
	if text.is_empty():
		return 0.0
	var w := advance(text, size_name, weight)
	var start := Vector2(where.x - (w if at_end else 0.0), where.y).round()
	for glow: Array in [[8, 0.25], [4, 0.55]]:
		draw_string_outline(Fonts.face(weight), start, text, HORIZONTAL_ALIGNMENT_LEFT, -1, fs(size_name),
			maxi(1, int(px(glow[0]))), Color(Tokens.ride("shadow"), glow[1]))
	draw_string(Fonts.face(weight), start, text, HORIZONTAL_ALIGNMENT_LEFT, -1, fs(size_name), Tokens.ride(colour))
	return w
