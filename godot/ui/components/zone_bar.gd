class_name ZoneBar
extends "res://ui/screens/ride/b2/piece.gd"
## The zone bar (form 6D), one for both ride screens. The zone ridden in is raised
## with its name and a needle shows the power; a click switches to the time spent
## in each zone so far, and back. No button. On the plain screen it lies across
## the window with every zone named and bounded; in the power card over a world
## (`compact`) only the zone ridden in has its name and bounds.
## A rider without an FTP has no zones: the core's sentence stands in the bar's place.

## The bar was clicked, and has switched.
signal toggled

const GAP := 3.0
const GLIDE := 0.3
const SNAP := 0.012
const TIME_LEAST := 56.0
## The bar in the power card, in the card's units from the bar's own top left.
const CARD_BAR := Rect2(32, 0, 388, 0)
## The least width in which a zone's name can stand, raised.
const RAISED_NAME := 38.0


## A zone on the scale: from `start` to `end`, 0 to 1.
class Zone extends RefCounted:
	var zone := 0
	var start := 0.0
	var end := 0.0
	## The power where it ends, as written; "" for the last.
	var upper := ""

	func _init(number := 0, from := 0.0, to := 0.0, bound := "") -> void:
		zone = number
		start = from
		end = to
		upper = bound


var zones: Array[Zone] = []
## The zone ridden in; 0 if none.
var zone := 0
## The power and the target on the scale, 0 to 1; below 0 if there is none.
var needle := -1.0
var mark := -1.0
## [zone, share, time as written], of the zones visited and the one ridden in.
var times: Array = []
## Said in the bar's place when there are no zones.
var no_zones := ""
## The bar shows the time spent in each zone.
var by_time := false
var compact := false
## The card's bar: how far down in this control it stands, in the card's measures.
var card_top := 0.0
## Height of the plain bar, its raised zone included, in design units.
var bar_height := 40.0
var label_gap := 10.0
var label_size := 14
## Where the plain bar's needle is drawn on its way to `needle`.
var _drawn := -1.0
var _from := -1.0
var _to := -1.0
var _since := 0.0


func _init(in_card := false) -> void:
	super()
	compact = in_card
	page = not in_card
	mouse_filter = Control.MOUSE_FILTER_STOP
	set_process(false)
	changed()


## The height the plain bar and its labels take, in design units.
func design_height() -> float:
	return bar_height + label_gap + 17.0


## What there is to hover and to click depends on whether there are zones.
func changed() -> void:
	var can := no_zones.is_empty()
	mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND if can else Control.CURSOR_ARROW
	tooltip_text = "Switch between the power scale and time in zone" if can and not compact else ""
	super()


## Why there is no bar, in the core's sentence; "" if there is one.
func missing() -> String:
	return no_zones


## The height the sentence takes at this width.
func missing_height() -> float:
	return Fonts.face().get_multiline_string_size(no_zones, HORIZONTAL_ALIGNMENT_CENTER,
		_sentence_width(), fs(label_size)).y


func _sentence_width() -> float:
	return size.x - 2.0 * px(30.0)


func toggle() -> void:
	if not no_zones.is_empty():
		return
	by_time = not by_time
	queue_redraw()


func _gui_input(event: InputEvent) -> void:
	var click := event as InputEventMouseButton
	if click and click.pressed and click.button_index == MOUSE_BUTTON_LEFT and no_zones.is_empty():
		accept_event()
		toggle()
		toggled.emit()


## The plain bar's needle glides to a new place; small moves jump. The card's
## stands where it is told.
func aim() -> void:
	var target := needle
	if compact or is_equal_approx(target, _to):
		return
	var glides := _drawn >= 0.0 and target >= 0.0 and absf(target - _drawn) >= SNAP
	_from = _drawn if glides else target
	_to = target
	_since = 0.0
	_drawn = _from
	set_process(glides)
	queue_redraw()


func is_gliding() -> bool:
	return is_processing()


func drawn_needle() -> float:
	return _drawn


func _process(delta: float) -> void:
	_since += delta
	var left := 1.0 - minf(_since / GLIDE, 1.0)
	_drawn = _to - (_to - _from) * left * left
	if left <= 0.0:
		set_process(false)
	queue_redraw()


## The plain bar's segments as drawn now: {zone, x, w, start, end, upper, label, current}.
func segments() -> Array:
	var pad := px(30.0)
	var width := size.x - 2.0 * pad
	var list := []
	if not no_zones.is_empty():
		return list
	if by_time:
		for spent: Array in times:
			list.append({"zone": spent[0], "weight": float(spent[1]), "label": spent[2]})
	else:
		for entry in zones:
			list.append({"zone": entry.zone, "weight": entry.end - entry.start, "start": entry.start,
				"end": entry.end, "upper": entry.upper})
	var total := 0.0
	for segment: Dictionary in list:
		segment.current = segment.zone == zone
		total += segment.weight
	if list.is_empty() or total <= 0.0:
		return []
	var free := width - px(GAP) * (list.size() - 1)
	var least := px(TIME_LEAST)
	var reserved := {}
	if by_time:
		# The zone ridden in keeps room for its name.
		for segment: Dictionary in list:
			if segment.current and free * segment.weight / total < least:
				reserved = segment
	var x := pad
	for segment: Dictionary in list:
		var w: float = free * segment.weight / total
		if not reserved.is_empty():
			w = least if segment == reserved else (free - least) * segment.weight / maxf(total - reserved.weight, 1e-6)
		segment.x = x
		segment.w = w
		x += w + px(GAP)
	return list


## On the card it takes the click where it is drawn, not on the figures above.
func _has_point(point: Vector2) -> bool:
	return Rect2(Vector2.ZERO, size).has_point(point) and point.y >= px(card_top)


func paint() -> void:
	if compact:
		_paint_card()
	else:
		_paint_plain()


func _paint_plain() -> void:
	if not no_zones.is_empty():
		var top_of := (size.y - missing_height()) / 2.0
		draw_multiline_string(Fonts.face(), Vector2(px(30.0), top_of + Fonts.face().get_ascent(fs(label_size))),
			no_zones, HORIZONTAL_ALIGNMENT_CENTER, _sentence_width(), fs(label_size), -1, Tokens.c("muted"))
		return
	var list := segments()
	if list.is_empty():
		return
	var top := px(10)
	var bottom := top + px(bar_height)
	var line := px(7)
	var labels := bottom + px(label_gap) + px(label_size)
	var muted := Tokens.c("muted")
	var needle_x := -1.0
	var mark_x := -1.0
	for i in list.size():
		var segment: Dictionary = list[i]
		var x: float = segment.x
		var w: float = segment.w
		var tone := Tokens.zone(segment.zone)
		var radius := [0, 0, 0, 0]
		if i == 0:
			radius[0] = int(px(4))
			radius[3] = int(px(4))
		if i == list.size() - 1:
			radius[1] = int(px(4))
			radius[2] = int(px(4))
		if segment.current:
			Draw.corners(self, Rect2(x, top, w, bottom - top - line), Color(tone, 0.2),
				[int(px(5)), int(px(5)), 0, 0])
			write(Vector2(x + w / 2.0, top + px(bar_height - 7) / 2.0 + px(6)), "Z%d" % segment.zone, 17,
				Tokens.zone_ink(segment.zone), "semibold", HORIZONTAL_ALIGNMENT_CENTER)
			draw_rect(Rect2(x, bottom - line, w, line), tone)
		else:
			Draw.corners(self, Rect2(x, bottom - line, w, line), Color(tone, 0.6), radius)
		if not by_time:
			needle_x = _on_segment(segment, _drawn, needle_x)
			mark_x = _on_segment(segment, mark, mark_x)
		if by_time:
			var text: String = segment.label if segment.current else "Z%d · %s" % [segment.zone, segment.label]
			if advance(text, label_size) > w:
				text = "Z%d" % segment.zone if advance("Z0", label_size) <= w else ""
			write(Vector2(x + w / 2.0, labels), text, label_size, muted, "regular", HORIZONTAL_ALIGNMENT_CENTER)
		else:
			var bound := 0.0
			if segment.upper:
				bound = write(Vector2(x + w, labels), segment.upper, label_size, muted,
					"regular", HORIZONTAL_ALIGNMENT_RIGHT)
			if not segment.current:
				write(Vector2(x + (w - bound) / 2.0, labels), "Z%d" % segment.zone, label_size, muted,
					"regular", HORIZONTAL_ALIGNMENT_CENTER)
	if mark_x >= 0.0:
		var points := PackedVector2Array([Vector2(mark_x, bottom), Vector2(mark_x + px(6), bottom + px(8)),
			Vector2(mark_x - px(6), bottom + px(8))])
		draw_colored_polygon(points, Tokens.c("text"))
	if needle_x >= 0.0:
		Draw.rounded(self, Rect2(needle_x - px(1.5), bottom - px(12), px(3), px(17)), Tokens.c("text"), px(2))


## Where a place on the scale is drawn, if it lies in this segment; else `before`.
func _on_segment(segment: Dictionary, place: float, before: float) -> float:
	if place < 0.0 or place < segment.start - 1e-4 or place > segment.end + 1e-4:
		return before
	return segment.x + segment.w * clampf((place - segment.start) / maxf(segment.end - segment.start, 1e-6), 0.0, 1.0)


func _paint_card() -> void:
	if not zones.is_empty():
		if by_time:
			_paint_card_times()
		else:
			_paint_card_zones()
	elif no_zones:
		draw_multiline_string(Fonts.face(), at(20, card_top + 10), no_zones, HORIZONTAL_ALIGNMENT_LEFT, px(412),
			fs(14), 3, colour("muted"))


func _paint_card_zones() -> void:
	var y := card_top
	var lower := ""
	for entry in zones:
		var a := CARD_BAR.position.x + CARD_BAR.size.x * entry.start
		var b := CARD_BAR.position.x + CARD_BAR.size.x * entry.end
		var tone := zone_colour(entry.zone)
		if entry.zone == zone:
			var raised := raised_boxes(entry)
			var round := int(px(4))
			if raised.size() == 1:
				Draw.corners(self, box_of(raised[0]), tone, [round, round, 0, 0])
			else:
				# The name's tab is wider than a narrow zone: its lower corners are
				# rounded by no more than it stands out, so that no notch is left.
				var out := int(px((raised[0].size.x - raised[1].size.x) / 2.0))
				Draw.corners(self, box_of(raised[0]), tone, [round, round, mini(round, out), mini(round, out)])
				draw_rect(box_of(raised[1]), tone)
			words(raised[0].get_center().x, y + 16, "Z%d" % entry.zone, 14, "on_zone", "semibold",
				HORIZONTAL_ALIGNMENT_CENTER)
			if lower:
				words(a - 2, y + 57, lower, 13, "muted", "regular", HORIZONTAL_ALIGNMENT_RIGHT)
			if entry.upper:
				words(b, y + 57, entry.upper, 13, "muted")
		else:
			draw_rect(box(a, y + 24, maxf(b - a - 2, 1), 6), Color(tone, 0.55))
		lower = entry.upper
	if needle >= 0.0:
		var x := CARD_BAR.position.x + CARD_BAR.size.x * minf(needle, 1.0)
		Draw.rounded(self, box(x - 4, y + 21, 8, 20), colour("dot_edge"), px(3))
		Draw.rounded(self, box(x - 2, y + 22, 4, 18), colour("ink"), px(2))
	if mark >= 0.0:
		var x := CARD_BAR.position.x + CARD_BAR.size.x * minf(mark, 1.0)
		var points := PackedVector2Array([at(x, y + 34), at(x + 7, y + 44), at(x - 7, y + 44)])
		draw_colored_polygon(points, colour("ink"))
		points.append(points[0])
		draw_polyline(points, colour("dot_edge"), maxf(px(1), 1.0), true)


## The zone ridden in, raised above the card's bar, in the card's own measures:
## one piece as wide as the zone on the bar when its name has room in it, else the
## name's tab and under it the zone, both about the same middle.
func raised_boxes(entry: Zone) -> Array[Rect2]:
	var a := CARD_BAR.position.x + CARD_BAR.size.x * entry.start
	var wide := maxf(CARD_BAR.size.x * (entry.end - entry.start) - 2.0, 1.0)
	var y := card_top
	if wide >= RAISED_NAME:
		return [Rect2(a, y, wide, 32)]
	return [Rect2(a + (wide - RAISED_NAME) / 2.0, y, RAISED_NAME, 22), Rect2(a, y + 22, wide, 10)]


func box_of(rect: Rect2) -> Rect2:
	return box(rect.position.x, rect.position.y, rect.size.x, rect.size.y)


## The zones visited, each as wide as its share of the time, with that time; the
## one ridden in keeps room for its name.
func _paint_card_times() -> void:
	var widths: Array[float] = []
	var total := 0.0
	for spent: Array in times:
		var wide := maxf(CARD_BAR.size.x * float(spent[1]), 56.0 if int(spent[0]) == zone else 4.0)
		widths.append(wide)
		total += wide
	var x := CARD_BAR.position.x
	var y := card_top
	for i in times.size():
		var wide := widths[i] * CARD_BAR.size.x / maxf(total, 1.0)
		var number := int(times[i][0])
		var here := number == zone
		var top := y if here else y + 16.0
		Draw.rounded(self, box(x, top, maxf(wide - 2, 1), 32.0 if here else 16.0), zone_colour(number), px(3))
		if wide >= 34.0:
			if here:
				words(x + wide / 2.0, y + 16, "Z%d" % number, 14, "on_zone", "semibold", HORIZONTAL_ALIGNMENT_CENTER)
			words(x + wide / 2.0, y + 52, str(times[i][2]), 13, "muted", "regular", HORIZONTAL_ALIGNMENT_CENTER)
		x += wide
