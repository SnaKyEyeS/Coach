extends "res://ui/screens/ride/b2/piece.gd"
## Power of the last 3 s, big, with its target and how it goes. The one display of
## both ride screens: over a world a card, in whose foot the zone bar lies; on the
## plain screen a tile, the target beside the figure with its zone.

## The card over a world; on the plain screen it takes the room it is given.
const SIZE := Vector2(452, 232)
## Where in the card the zone bar lies.
const BAR_AT := Rect2(0, 170, SIZE.x, SIZE.y - 170)
## The design height of the plain screen's tile; a taller one centres its content.
const TILE := 215.0
## How wide the bar of the shelter is.
const DRAFT_WIDE := 150.0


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
## The zone of the target, told on the plain screen; 0 if none.
var target_zone := 0


func paint() -> void:
	var caption := "POWER 3 S" + (" · " + source.to_upper() if source else "")
	if page:
		_paint_tile(caption)
		return
	panel(box(0, 0, SIZE.x, SIZE.y))
	words(20, 28, caption, 14, "muted", "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
	figure(16, 150, power, "W", 132)
	if target:
		words(SIZE.x - 20, 77, target_word, 14, "muted", "regular", HORIZONTAL_ALIGNMENT_RIGHT, 1)
		var unit := words(SIZE.x - 20, 131, "W", 18, "muted", "regular", HORIZONTAL_ALIGNMENT_RIGHT)
		write(Vector2(px(SIZE.x - 24) - unit, px(131)), target, 54, ink("ink"), "medium",
			HORIZONTAL_ALIGNMENT_RIGHT)
		if adherence:
			var named := adherence_colour if adherence_colour else "good" if on_target else "warning"
			var w := words(SIZE.x - 20, 30, adherence, 18, named, "regular", HORIZONTAL_ALIGNMENT_RIGHT)
			Draw.dot(self, Vector2(px(SIZE.x - 31) - w, px(24)), px(5), colour(named))
	if pace != null:
		_paint_pace()
	elif draft >= 0.0:
		_paint_draft()


## The plain screen's tile: the figure as big as it gets, what is asked beside it.
func _paint_tile(caption: String) -> void:
	draw_set_transform(Vector2(0, rise(TILE)))
	words(30, 35, caption, 13, "muted", "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
	var w := write(at(30, 178), power, 150, ink("ink"), "medium", HORIZONTAL_ALIGNMENT_LEFT, -3)
	var unit_at := px(30) + w + px(14)
	var x := unit_at + write(Vector2(unit_at, px(178)), "W", 24, ink("muted")) + px(44)
	if not target:
		return
	var label := write(Vector2(x, px(92)), target_word, 13, ink("muted"), "regular",
		HORIZONTAL_ALIGNMENT_LEFT, 1)
	if target_zone > 0:
		chip(Vector2(x + label + px(10), px(78.5)), target_zone, false)
	var figure_wide := write(Vector2(x, px(145)), target, 54, ink("soft"), "medium")
	write(Vector2(x + figure_wide + px(8), px(145)), "W", 20, ink("muted"))
	if adherence:
		var named := "good" if on_target else "warning"
		Draw.dot(self, Vector2(x + px(7), px(170)), px(7), colour(named))
		write(Vector2(x + px(22), px(178)), adherence, 22, ink(named))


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
	Draw.rounded(self, mark_box.grow(px(2)), colour("dot_edge"), px(6))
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
