extends "res://ui/screens/ride/b2/graph.gd"
## The road where the workout would be, as the approved mock-up B3: its profile
## in one neutral tone, the climbs in the colours of their gradient, what is
## behind the rider faint. `from`, `to` and `now` are places on the course, in
## metres from its beginning with every lap counted; on a road that repeats, the
## place in the lap is what is left after whole laps. Which part is shown, and the scale of heights, are the core's.

const Jersey := preload("res://ui/components/jersey.gd")
const FinishMarks := preload("res://ui/components/finish_marks.gd")
## The marks of a race stand on poles this high.
const MARK_POLE := 24.0
## Outside the climbs the road has one tone.
const PLAIN := "a3acba"
## In a window the foot of the plot is the gradients' band: the profile and the
## rider stay above it.
const LABEL_BAND := 20.0
const DOT := 8.5
## The rider's own dot in a race, to its outer edge.
const OWN_DOT := 14.0
const SLACK := 0.01


## A piece of a climb, in metres of the lap.
class Stretch extends RefCounted:
	var from := 0.0
	var to := 0.0
	## Its gradient in words: "9 %".
	var text := ""
	## A key of `Tokens.RAMP`.
	var ramp := ""

	func _init(start := 0.0, end := 0.0, words := "", colour := "") -> void:
		from = start
		to = end
		text = words
		ramp = colour


## A group of a race, but the rider's own: where its first is, a place on the
## course.
class Group extends RefCounted:
	var place := 0.0
	var colour := Color.TRANSPARENT
	var radius := 0.0
	## The second colour of a lone rider's jersey; else `colour` again.
	var accent := Color.TRANSPARENT

	func _init(at_place := 0.0, shade := Color.TRANSPARENT, size_of := 0.0,
			second := Color.TRANSPARENT) -> void:
		place = at_place
		colour = shade
		radius = size_of
		accent = second if second.a > 0.0 else shade


## The groups of a race, and the colour of the rider's own dot, which then
## stands where his line would; transparent in a ride that is none.
var groups: Array[Group] = []
var own_colour := Color.TRANSPARENT
## The places of a race's finish, of its last kilometre and of kilometre zero,
## counted like `from`; NAN where there is none.
var finish_place := NAN
var flamme_place := NAN
var zero_place := NAN
## Altitudes every `spacing` metres; the last one is at the end of the road.
var altitudes := PackedFloat32Array()
var spacing := 10.0
var length := 0.0
var is_repeating := false
## The stretches of all climbs of a lap, and where each climb ends.
var stretches: Array[Stretch] = []
var tops := PackedFloat64Array()
## The altitudes at the bottom and at the top of the plot.
var low := 0.0
var high := 80.0
## The core's word that this is the whole road or lap.
var whole := true
## Said under the middle of the plot: what the climb is.
var middle := ""


func is_whole() -> bool:
	return whole


func x_of(place: float) -> float:
	var area := plot()
	return area.position.x + area.size.x * (place - from) / maxf(to - from, 1e-6)


## Whether the altitudes reach the end of the road. A shorter list would be
## drawn as flat ground where the road is not.
func has_profile() -> bool:
	return altitudes.size() >= 2 and length > 0.0 and (altitudes.size() - 1) * spacing >= length - spacing


## The altitude at a place on the course.
func altitude(place: float) -> float:
	var count := altitudes.size()
	if count < 2:
		return low
	var here := fposmod(place, length) if is_repeating else clampf(place, 0.0, length)
	var i := mini(int(here / spacing), count - 2)
	var next := minf((i + 1) * spacing, length)
	return lerpf(altitudes[i], altitudes[i + 1], clampf((here - i * spacing) / maxf(next - i * spacing, 1e-6), 0.0, 1.0))


## The lowest ground still stands a fifth of the plot above its foot; in a window
## high enough for the rider's dot to clear the gradients.
func y_of_altitude(metres: float) -> float:
	var area := plot()
	var floor_of := area.size.y * 0.2 if whole else LABEL_BAND + DOT + 1.0
	var share := clampf((metres - low) / maxf(high - low, 1.0), 0.0, 1.0)
	return area.end.y - floor_of - share * (area.size.y - floor_of)


## Each lap's beginning that reaches into the window.
func _laps() -> PackedFloat64Array:
	var list := PackedFloat64Array()
	if not is_repeating or length <= 0.0:
		list.append(0.0)
		return list
	for lap in range(floori(from / length) - 1, floori(to / length) + 1):
		if lap >= 0:
			list.append(lap * length)
	return list


## The stretches of climbs in the window, as places on the course.
func shown_stretches() -> Array[Stretch]:
	var list: Array[Stretch] = []
	for begin in _laps():
		for one in stretches:
			if begin + one.to > from and begin + one.from < to:
				list.append(Stretch.new(begin + one.from, begin + one.to, one.text, one.ramp))
	return list


## The window in pieces of one colour and either behind or ahead: {a, b, ramp,
## done, neutral}, `ramp` "" outside the climbs; `neutral` before kilometre zero.
func parts() -> Array:
	var climbs := shown_stretches()
	var cuts: Array[float] = [from, to]
	if now > from and now < to:
		cuts.append(now)
	if zero_place > from and zero_place < to:
		cuts.append(zero_place)
	for one in climbs:
		for cut: float in [one.from, one.to]:
			if cut > from and cut < to:
				cuts.append(cut)
	cuts.sort()
	var list := []
	for i in cuts.size() - 1:
		var a := cuts[i]
		var b := cuts[i + 1]
		if b - a < 1e-3:
			continue
		var middle_of := (a + b) / 2.0
		var colour := ""
		for one in climbs:
			if middle_of >= one.from and middle_of < one.to:
				colour = one.ramp
		var neutral := middle_of < zero_place
		if list and list[-1].ramp == colour and list[-1].done == (middle_of < now) and list[-1].neutral == neutral:
			list[-1].b = b
		else:
			list.append({"a": a, "b": b, "ramp": colour, "done": middle_of < now, "neutral": neutral})
	return list


## The top of the road from `a` to `b`, in pixels, a point every two design units.
func _top_of(a: float, b: float) -> PackedVector2Array:
	var points := PackedVector2Array()
	var count := maxi(1, ceili((x_of(b) - x_of(a)) / 2.0))
	for i in count + 1:
		var place := lerpf(a, b, float(i) / count)
		# The end of a lap is not the start of the next one, though they meet.
		points.append(at(x_of(place), y_of_altitude(altitude(minf(place, b - 1e-3)))))
	return points


func paint() -> void:
	_paint_shade()
	if not has_profile():
		_paint_ends()
		return
	var list := parts()
	for part: Dictionary in list:
		_paint_ground(part)
	if not whole:
		_paint_gradients()
		_paint_hairline()
	_paint_flags()
	_paint_marks()
	if own_colour.a > 0.0:
		_paint_race()
	else:
		_paint_rider()
	_paint_ends()
	if middle:
		write(at(plot().get_center().x, HEIGHT - 17.0), middle, 14, Tokens.ride("soft"), "regular",
			HORIZONTAL_ALIGNMENT_CENTER)


func _paint_ground(part: Dictionary) -> void:
	var top := _top_of(part.a, part.b)
	if top[-1].x - top[0].x < 0.5:
		return
	var base := px(plot().end.y)
	var shape := top.duplicate()
	shape.append(Vector2(top[-1].x, base))
	shape.append(Vector2(top[0].x, base))
	var colour := Color(PLAIN) if part.ramp == "" else Tokens.ramp(part.ramp)
	var shade := Tokens.ride("shade")
	draw_colored_polygon(shape, Color(shade, 0.42 if part.done else 0.5))
	# The roll-out is ridden but not raced: muted, whatever it climbs.
	draw_colored_polygon(shape, Color(colour, 0.12 if part.neutral else 0.3 if part.done else 0.62))
	draw_polyline(top, Color(shade, 0.7), px(5), true)
	draw_polyline(top, Color(colour, 0.35 if part.neutral else 0.75 if part.done else 1.0), px(2.5), true)


## Each stretch of a climb says its gradient at its foot, if there is room.
func _paint_gradients() -> void:
	for one in shown_stretches():
		var a := maxf(one.from, from)
		var b := minf(one.to, to)
		if advance(one.text, 14, "semibold") + px(6) <= px(x_of(b) - x_of(a)):
			write(at((x_of(a) + x_of(b)) / 2.0, plot().end.y - 6.0), one.text, 14, Tokens.ride("ink"), "semibold",
				HORIZONTAL_ALIGNMENT_CENTER)


## Where the flags stand: the tops of the climbs in the window.
func flags() -> PackedVector2Array:
	var list := PackedVector2Array()
	for begin in _laps():
		for top in tops:
			var place := begin + top
			if place > from and place < to:
				list.append(Vector2(x_of(place), y_of_altitude(altitude(place))))
	return list


func _paint_flags() -> void:
	for foot in flags():
		var head := foot + Vector2(0, -18)
		draw_line(foot * k, head * k, Color(Tokens.ride("shadow"), 0.7), px(4))
		draw_line(foot * k, head * k, Tokens.ride("line"), px(1.5))
		draw_colored_polygon(PackedVector2Array([head * k, (head + Vector2(12, 4)) * k, (head + Vector2(0, 8)) * k]),
			Tokens.ride("line"))


## The race's marks that the window holds: {kind: "finish", "flamme_rouge" or
## "zero", foot}. A mark at the window's end is in it.
func marks() -> Array:
	var list := []
	for one: Array in [["zero", zero_place], ["flamme_rouge", flamme_place], ["finish", finish_place]]:
		var place: float = one[1]
		if not is_nan(place) and place >= from - SLACK and place <= to + SLACK:
			list.append({"kind": one[0], "foot": Vector2(x_of(place), y_of_altitude(altitude(place - SLACK)))})
	return list


func _paint_marks() -> void:
	for mark: Dictionary in marks():
		var foot: Vector2 = mark.foot
		var head := foot + Vector2(0, -MARK_POLE)
		draw_line(foot * k, head * k, Color(Tokens.ride("shadow"), 0.7), px(4))
		draw_line(foot * k, head * k, Tokens.ride("line"), px(1.5))
		match mark.kind:
			"flamme_rouge":
				FinishMarks.triangle(self, (head + Vector2(7, 0)) * k, px(14))
			"finish":
				# At the right end the cloth flies back over the road.
				var back := foot.x + 15.0 > plot().end.x
				FinishMarks.chequers(self, Rect2((head + Vector2(-15 if back else 0, 0)) * k,
					Vector2(px(15), px(12))))
			"zero":
				draw_colored_polygon(PackedVector2Array([head * k, (head + Vector2(12, 4)) * k,
					(head + Vector2(0, 8)) * k]), Tokens.ride("line"))
				_glowing((head + Vector2(3, -4)) * k, "KM 0", 14, "ink", "semibold")


## Where the rider's line ends below: above the gradients, so that the one being
## ridden can be read.
func line_foot() -> float:
	return plot().end.y - (0.0 if whole else LABEL_BAND)


## Where the rider's dot is; (-1, -1) if the window does not hold him.
func dot() -> Vector2:
	# Before the line of a loop the window begins where he is, and its ends are
	# kept less precisely than his place: the slack keeps him in it.
	if now < from - SLACK or now > to + SLACK or altitudes.size() < 2:
		return Vector2(-1, -1)
	return Vector2(x_of(now), y_of_altitude(altitude(now)))


func _paint_rider() -> void:
	var centre := dot()
	if centre.x < 0.0:
		return
	var area := plot()
	var top := Vector2(px(centre.x), px(area.position.y - 4))
	var bottom := Vector2(px(centre.x), px(line_foot()))
	draw_line(top, bottom, Color(Tokens.ride("shadow"), 0.7), px(5))
	draw_line(top, bottom, Tokens.ride("line"), px(2))
	draw_circle(centre * k, px(DOT), Tokens.ride("dot_edge"), true, -1.0, true)
	draw_circle(centre * k, px(5.5), Tokens.ride("line"), true, -1.0, true)


## The dots of the groups that the window holds, the nearest to the rider first:
## {centre, lift, radius, colour}, in design units. One that would lie on another,
## or on the rider's, stands as much higher as clears it.
func group_dots() -> Array:
	var list := []
	var own := dot()
	# Each dot as {x, lift, reach}: how far from its middle it covers.
	var taken: Array[Vector3] = [Vector3(own.x, 0.0, OWN_DOT)]
	var nearest := groups.duplicate()
	nearest.sort_custom(func(a: Group, b: Group) -> bool: return absf(a.place - now) < absf(b.place - now))
	for group: Group in nearest:
		var place := group.place
		# On a road that repeats, one a lap ahead or behind is where the road has him.
		if is_repeating and length > 0.0 and (place < from or place > to):
			place = from + fposmod(place - from, length)
		if place < from or place > to:
			continue
		var centre := Vector2(x_of(place), y_of_altitude(altitude(place)))
		var lift := 0.0
		var reach := group.radius + 2.0
		var moved := true
		while moved:
			moved = false
			for one in taken:
				# The slack: a rounded sum must not count as lying on it still.
				if absf(one.x - centre.x) < one.z + reach and absf(one.y - lift) < one.z + reach - SLACK:
					lift = one.y + one.z + reach
					moved = true
		taken.append(Vector3(centre.x, lift, reach))
		list.append({"centre": centre, "lift": lift, "radius": group.radius, "colour": group.colour,
			"accent": group.accent})
	return list


## A race's riders on the road: a dot a group, the rider's own the largest.
func _paint_race() -> void:
	for one: Dictionary in group_dots():
		var centre: Vector2 = one.centre - Vector2(0, one.lift)
		if one.lift > 0.0:
			draw_line(one.centre * k, centre * k, ink("ink"), px(1.5))
		draw_circle(centre * k, px(one.radius + 2.0), Tokens.ride("shade"), true, -1.0, true)
		Jersey.new(one.colour, one.accent).dot(self, centre * k, px(one.radius - 0.5), ink("ink"), px(1.0))
	var own := dot()
	if own.x < 0.0:
		return
	draw_circle(own * k, px(OWN_DOT), Tokens.ride("shade"), true, -1.0, true)
	draw_circle(own * k, px(12.5), ink("ink"), true, -1.0, true)
	draw_circle(own * k, px(9.5), own_colour, true, -1.0, true)


## The whole lap or road as a low shape, with the window marked on it.
func _paint_hairline() -> void:
	var area := plot()
	_paint_hair_ground()
	var lowest := altitudes[0]
	var highest := altitudes[0]
	for metres in altitudes:
		lowest = minf(lowest, metres)
		highest = maxf(highest, metres)
	var foot := HAIR_TOP + HAIR_HEIGHT - 3.0
	var shape := PackedVector2Array([at(area.position.x, foot)])
	for i in 341:
		var share := i / 340.0
		var metres := altitude(minf(length * share, length - 1e-3))
		shape.append(at(area.position.x + area.size.x * share,
			foot - 2.0 - (metres - lowest) / maxf(highest - lowest, 80.0) * 16.0))
	shape.append(at(area.end.x, foot))
	draw_colored_polygon(shape, Color(PLAIN, 0.8))
	var lap := floorf(now / length) * length if is_repeating else 0.0
	var a := (from - lap) / length
	var b := (to - lap) / length
	var rider := clampf((now - lap) / length, 0.0, 1.0)
	_paint_hair_window(clampf(a, 0.0, 1.0), clampf(b, 0.0, 1.0), rider)
	# A window over the lap's seam goes on at the other end.
	if is_repeating and a < 0.0:
		_paint_hair_window(1.0 + a, 1.0, rider)
	if is_repeating and b > 1.0:
		_paint_hair_window(0.0, b - 1.0, rider)
