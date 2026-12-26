extends "res://ui/screens/ride/b2/piece.gd"
## Power, big, with its target and how it goes, and the zone bar folded in below:
## the zones on a scale of power, the one ridden in raised, a needle for the
## power and a mark for the target. Without zones a sentence takes their place.

const SIZE := Vector2(452, 232)
const BAR := Rect2(32, 170, 388, 0)
## How wide the bar of the shelter is.
const DRAFT_WIDE := 150.0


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
	if draft >= 0.0:
		_paint_draft()
	if not zones.is_empty():
		if by_time:
			_paint_times()
		else:
			_paint_zones()
	elif no_zones:
		draw_multiline_string(Fonts.face(), at(20, 180), no_zones, HORIZONTAL_ALIGNMENT_LEFT, px(SIZE.x - 40),
			fs(14), 3, Tokens.ride("muted"))


## A slim bar under its name, at the top right.
func _paint_draft() -> void:
	var left := SIZE.x - 20.0 - DRAFT_WIDE
	words(left - 10, 30, "DRAFT", 14, "muted", "regular", HORIZONTAL_ALIGNMENT_RIGHT, 1)
	var track := box(left, 19, DRAFT_WIDE, 12)
	Draw.rounded(self, track, Color(ink("ink"), 0.14), px(6))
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
			var half := maxf(b - a, 38.0) / 2.0
			Draw.rounded(self, box((a + b) / 2.0 - half, y, half * 2.0, 22), colour, px(4))
			words((a + b) / 2.0, y + 16, "Z%d" % entry.zone, 14, "on_zone", "semibold", HORIZONTAL_ALIGNMENT_CENTER)
			draw_rect(box(a, y + 22, maxf(b - a - 2, 1), 10), colour)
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
