extends "res://ui/screens/ride/b2/piece.gd"
## The rail: the step being ridden with its countdown and progress, the next
## three rows and what is said of the rest. In the last ten seconds the step
## closes up and the next one opens into a card.

const Steps := preload("res://ui/screens/ride/parts/steps.gd")

const WIDTH := 324.0
const ROW := 40.0


## The road of a free ride, as it is here.
class Road extends RefCounted:
	var elapsed := ""
	## The lap ridden, "" on a road without laps.
	var lap := ""
	## The gradient and its unit: "9.1", "%".
	var gradient := ""
	var unit := ""
	## A key of `Tokens.RAMP`.
	var ramp := ""


var current: Steps.Current
## A free ride on a road has no step: what the rail says then.
var road: Road
## What comes, the next first; three are drawn.
var rows: Array[Steps.Row] = []
## What is said of the rest: "then 2 more"; "" if nothing is left.
var more := ""
## The last ten seconds: the first row opens into a card.
var closing := false
## Of the last ten seconds, the share still to go.
var closing_left := 0.0
## Whether the ride's buttons are shown, which need room under the step.
var controls := false


## The rows drawn: the next one and two more.
func shown_rows() -> Array[Steps.Row]:
	return rows.slice(0, Steps.ROWS)


func _current_height() -> float:
	return 132.0 if closing else 236.0 if controls else 192.0


func _next_height() -> float:
	if rows.is_empty():
		return 0.0
	return 164.0 if closing else 44.0 if controls else ROW


## The height of the panel, in design units; 0 with neither a step nor a road.
func design_height() -> float:
	if not current:
		return 190.0 if road else 0.0
	return 8.0 + _current_height() + _next_height() + maxf(shown_rows().size() - 1, 0) * ROW \
		+ (30.0 if more else 0.0) + 8.0


func paint() -> void:
	if not current:
		if road:
			_paint_road()
		return
	panel(box(0, 0, WIDTH, design_height()))
	_paint_current(8.0)
	var y := 8.0 + _current_height()
	var list := shown_rows()
	for i in list.size():
		if i == 0:
			if closing:
				Steps.paint_card(self, Rect2(8, y, WIDTH - 16, 156), list[0], closing_left, 76)
			elif not controls:
				Steps.paint_row(self, 16, WIDTH - 16, 224, y, list[0])
			y += _next_height()
		else:
			Steps.paint_row(self, 16, WIDTH - 16, 224, y, list[i])
			y += ROW
	if more:
		words(16, y + 18, more, 13, "muted")


func _paint_road() -> void:
	panel(box(0, 0, WIDTH, design_height()))
	words(16, 26, "ELAPSED", 14, "muted", "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
	words(16, 62, road.elapsed, 30, "ink", "medium")
	if road.lap:
		words(WIDTH - 16, 26, "LAP", 14, "muted", "regular", HORIZONTAL_ALIGNMENT_RIGHT, 1)
		words(WIDTH - 16, 62, road.lap, 30, "ink", "medium", HORIZONTAL_ALIGNMENT_RIGHT)
	words(16, 94, "GRADIENT", 14, "muted", "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
	figure(16, 170, road.gradient, road.unit, 76)
	Draw.rounded(self, box(WIDTH - 30, 110, 14, 62), Tokens.ramp(road.ramp), px(6))


func _paint_current(y: float) -> void:
	var height := _current_height() - 8.0
	var colour := Tokens.ride_zone(current.zone)
	Draw.rounded(self, box(8, y, WIDTH - 16, height), Tokens.ride("raised"), px(6))
	Draw.corners(self, box(8, y, 6, height), colour, [int(px(6)), 0, 0, int(px(6))])
	words(24, y + 30, fit(current.name, 22, px(WIDTH - 40), "medium"), 22, "ink", "medium")
	words(24, y + 53, current.detail, 14, "soft")
	if closing:
		words(24, y + 108, current.countdown, 54, "ink", "medium")
		Steps.paint_progress(self, Rect2(152, y + 86, 156, 10), current)
		return
	words(24, y + 127, current.countdown, 76, "ink", "medium")
	words(WIDTH - 16, y + 120, "left", 14, "muted", "regular", HORIZONTAL_ALIGNMENT_RIGHT)
	Steps.paint_progress(self, Rect2(24, y + 148, 284, 10), current, Vector2(24, y + 174))
