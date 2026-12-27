extends "res://ui/screens/ride/b2/piece.gd"
## Power, big, with its target and how it goes, and the zone bar folded in below:
## the zones on a scale of power, the one ridden in raised, a needle for the
## power and a mark for the target. Without zones a sentence takes their place.

const SIZE := Vector2(452, 232)
const BAR := Rect2(32, 170, 388, 0)
## How wide the bar of the shelter is.
const DRAFT_WIDE := 150.0
## The least width in which a zone's name can stand, raised.
const RAISED_NAME := 38.0


## How he is to the pace of the lead car, as the core tells it.
class Pace extends RefCounted:
	## Where he is, 0 to 1, and the band in which he is on the pace.
	var value := 0.0
	var from := 0.0
	var to := 0.0
	## Whether the field waits for him or he is held behind the car.
	var is_off := false

	func _init(at := 0.0, band_from := 0.0, band_to := 0.0, off := false) -> void:
		value = at
		from = band_from
		to = band_to
		is_off = off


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


## Where the power comes from: "Pedals".
var source := ""
var power := ""
## "" if nothing is asked.
var target := ""
var adherence := ""
var on_target := false
## What the figure beside the power is: in a race, what holds the wheel ahead.
var target_word := "TARGET"
## The colour of the line at the top right, a key of `Tokens.RIDE`; "" for the
## adherence's own two.
var adherence_colour := ""
## In a race, how much the others shelter him, as the core tells it: 0 for none
## to 1 for the most one wheel gives; below 0 if there is nothing to show. It
## stands where the adherence does, which a race has none of.
var draft := -1.0
## While the field rolls out behind the lead car, the bar of the pace stands in
## that place; null else.
var pace: Pace
var zones: Array[Zone] = []
## The zone ridden in; 0 if none.
var zone := 0
## The power and the target on the scale, 0 to 1; below 0 if there is none.
var needle := -1.0
var mark := -1.0
## Said in the bar's place when there are no zones.
var no_zones := ""
## The bar shows the time spent in each zone: [zone, share, time as written].
var by_time := false
var times: Array = []

## The bar was clicked.
signal toggle_wanted


func _init() -> void:
	super()
	mouse_filter = Control.MOUSE_FILTER_PASS


func _gui_input(event: InputEvent) -> void:
	var click := event as InputEventMouseButton
	if click and click.pressed and click.button_index == MOUSE_BUTTON_LEFT and click.position.y >= px(BAR.position.y) \
			and not zones.is_empty():
		accept_event()
		toggle_wanted.emit()


func paint() -> void:
	panel(box(0, 0, SIZE.x, SIZE.y))
	words(20, 28, "POWER 3 S" + (" · " + source.to_upper() if source else ""), 14, "muted", "regular",
		HORIZONTAL_ALIGNMENT_LEFT, 1)
	figure(16, 150, power, "W", 132)
	if target:
		words(SIZE.x - 20, 77, target_word, 14, "muted", "regular", HORIZONTAL_ALIGNMENT_RIGHT, 1)
		var unit := words(SIZE.x - 20, 131, "W", 18, "muted", "regular", HORIZONTAL_ALIGNMENT_RIGHT)
		write(Vector2(px(SIZE.x - 24) - unit, px(131)), target, 54, ink("ink"), "medium",
			HORIZONTAL_ALIGNMENT_RIGHT)
		if adherence:
			var colour := adherence_colour if adherence_colour else "good" if on_target else "warning"
			var w := words(SIZE.x - 20, 30, adherence, 18, colour, "regular", HORIZONTAL_ALIGNMENT_RIGHT)
			Draw.dot(self, Vector2(px(SIZE.x - 31) - w, px(24)), px(5), Tokens.ride(colour))
	if pace != null:
		_paint_pace()
	elif draft >= 0.0:
		_paint_draft()
	if not zones.is_empty():
		if by_time:
			_paint_times()
		else:
			_paint_zones()
	elif no_zones:
		draw_multiline_string(Fonts.face(), at(20, 180), no_zones, HORIZONTAL_ALIGNMENT_LEFT, px(SIZE.x - 40),
			fs(14), 3, Tokens.ride("muted"))


## A slim bar's name and its track, at the top right; the track, in pixels.
func _track(title: String) -> Rect2:
	var left := SIZE.x - 20.0 - DRAFT_WIDE
	words(left - 10, 30, title, 14, "muted", "regular", HORIZONTAL_ALIGNMENT_RIGHT, 1)
	var track := box(left, 19, DRAFT_WIDE, 12)
	Draw.rounded(self, track, Color(ink("ink"), 0.14), px(6))
	return track


## The track with the band of the pace, and a mark where he is.
func _paint_pace() -> void:
	var track := _track("PACE")
	draw_rect(Rect2(track.position + Vector2(track.size.x * pace.from, 0),
		Vector2(track.size.x * (pace.to - pace.from), track.size.y)), Color(ink("good"), 0.45))
	var mark_box := pace_mark_box()
	Draw.rounded(self, mark_box.grow(px(2)), Tokens.ride("dot_edge"), px(6))
	Draw.rounded(self, mark_box, ink(pace_colour()), px(4))


## Where the mark of the pace is, in pixels: inside the track at both its ends.
func pace_mark_box() -> Rect2:
	var high := 20.0
	var wide := 7.0
	var left := SIZE.x - 20.0 - DRAFT_WIDE
	var x := left + clampf(pace.value * DRAFT_WIDE, wide / 2.0, DRAFT_WIDE - wide / 2.0)
	return box(x - wide / 2.0, 25.0 - high / 2.0, wide, high)


func pace_colour() -> String:
	return "warning" if pace.is_off else "soft"


func _paint_draft() -> void:
	var track := _track("DRAFT")
	if draft > 0.0:
		# Never narrower than it is high: the least of it is a dot.
		var wide := maxf(track.size.x * minf(draft, 1.0), track.size.y)
		Draw.rounded(self, Rect2(track.position, Vector2(wide, track.size.y)), ink("good"), px(6))


func _paint_zones() -> void:
	var y := BAR.position.y
	var lower := ""
	for entry in zones:
		var a := BAR.position.x + BAR.size.x * entry.start
		var b := BAR.position.x + BAR.size.x * entry.end
		var colour := Tokens.ride_zone(entry.zone)
		if entry.zone == zone:
			var raised := raised_boxes(entry)
			var round := int(px(4))
			if raised.size() == 1:
				Draw.corners(self, box_of(raised[0]), colour, [round, round, 0, 0])
			else:
				# The name's tab is wider than a narrow zone: its lower corners are
				# rounded by no more than it stands out, so that no notch is left.
				var out := int(px((raised[0].size.x - raised[1].size.x) / 2.0))
				Draw.corners(self, box_of(raised[0]), colour, [round, round, mini(round, out), mini(round, out)])
				draw_rect(box_of(raised[1]), colour)
			words(raised[0].get_center().x, y + 16, "Z%d" % entry.zone, 14, "on_zone", "semibold",
				HORIZONTAL_ALIGNMENT_CENTER)
			if lower:
				words(a - 2, y + 57, lower, 13, "muted", "regular", HORIZONTAL_ALIGNMENT_RIGHT)
			if entry.upper:
				words(b, y + 57, entry.upper, 13, "muted")
		else:
			draw_rect(box(a, y + 24, maxf(b - a - 2, 1), 6), Color(colour, 0.55))
		lower = entry.upper
	if needle >= 0.0:
		var x := BAR.position.x + BAR.size.x * minf(needle, 1.0)
		Draw.rounded(self, box(x - 4, y + 21, 8, 20), Tokens.ride("dot_edge"), px(3))
		Draw.rounded(self, box(x - 2, y + 22, 4, 18), Tokens.ride("ink"), px(2))
	if mark >= 0.0:
		var x := BAR.position.x + BAR.size.x * minf(mark, 1.0)
		var points := PackedVector2Array([at(x, y + 34), at(x + 7, y + 44), at(x - 7, y + 44)])
		draw_colored_polygon(points, Tokens.ride("ink"))
		points.append(points[0])
		draw_polyline(points, Tokens.ride("dot_edge"), maxf(px(1), 1.0), true)


## The zone ridden in, raised above the bar, in the card's own measures: one
## piece as wide as the zone on the bar when its name has room in it, else the
## name's tab and under it the zone, both about the same middle.
func raised_boxes(entry: Zone) -> Array[Rect2]:
	var a := BAR.position.x + BAR.size.x * entry.start
	var wide := maxf(BAR.size.x * (entry.end - entry.start) - 2.0, 1.0)
	var y := BAR.position.y
	if wide >= RAISED_NAME:
		return [Rect2(a, y, wide, 32)]
	return [Rect2(a + (wide - RAISED_NAME) / 2.0, y, RAISED_NAME, 22), Rect2(a, y + 22, wide, 10)]


func box_of(rect: Rect2) -> Rect2:
	return box(rect.position.x, rect.position.y, rect.size.x, rect.size.y)


## The zones visited, each as wide as its share of the time, with that time; the
## one ridden in keeps room for its name.
func _paint_times() -> void:
	var widths: Array[float] = []
	var total := 0.0
	for spent: Array in times:
		var wide := maxf(BAR.size.x * float(spent[1]), 56.0 if int(spent[0]) == zone else 4.0)
		widths.append(wide)
		total += wide
	var x := BAR.position.x
	var y := BAR.position.y
	for i in times.size():
		var wide := widths[i] * BAR.size.x / maxf(total, 1.0)
		var number := int(times[i][0])
		var here := number == zone
		var top := y if here else y + 16.0
		Draw.rounded(self, box(x, top, maxf(wide - 2, 1), 32.0 if here else 16.0), Tokens.ride_zone(number), px(3))
		if wide >= 34.0:
			if here:
				words(x + wide / 2.0, y + 16, "Z%d" % number, 14, "on_zone", "semibold", HORIZONTAL_ALIGNMENT_CENTER)
			words(x + wide / 2.0, y + 52, str(times[i][2]), 13, "muted", "regular", HORIZONTAL_ALIGNMENT_CENTER)
		x += wide
