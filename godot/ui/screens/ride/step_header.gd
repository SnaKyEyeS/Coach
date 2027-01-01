extends "res://ui/screens/ride/b2/piece.gd"
## The plain screen's head: the step being ridden at the left, the time left in it
## and how far through it in the middle, and what comes next at the right.

const Steps := preload("res://ui/screens/ride/parts/steps.gd")
const HEIGHT := 136.0

## "Step 2 of 8"; "" without steps.
var step_text := ""
var step_name := ""
## What is asked, or what the trainer holds.
var detail := ""
var zone := 0
var countdown := ""
## The step being ridden; null without one.
var current: Steps.Current
var rows: Array[Steps.Row] = []
var more := ""
var closing := false
var closing_left := 0.0


func _init() -> void:
	super()
	page = true


func paint() -> void:
	var width := size.x / k
	if step_text:
		words(30, 24, step_text.to_upper(), 12, "muted", "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
	draw_rect(box(30, 37, 8, 22), zone_colour(zone))
	words(48, 55, fit(step_name, 22, px(width / 2.0 - 200), "medium"), 22, "ink", "medium")
	words(30, 92, detail, 22, "muted")
	if countdown:
		words(width / 2.0, 84, countdown, 76, "ink", "medium", HORIZONTAL_ALIGNMENT_CENTER)
	if current != null:
		Steps.paint_progress(self, Rect2(width / 2.0 - 140, 98, 280, 8), current, Vector2(width / 2.0, 126),
			HORIZONTAL_ALIGNMENT_CENTER)
	if rows.is_empty():
		return
	var x1 := width - 30.0
	var x0 := x1 - minf(420.0, width * 0.3)
	if closing:
		Steps.paint_card(self, Rect2(x0, 6, x1 - x0, 124), rows[0], closing_left, 54)
		return
	# At the column's left: Pause and End lie over the corner.
	words(x0, 18, "NEXT", 12, "muted", "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
	for i in mini(rows.size(), Steps.ROWS):
		Steps.paint_row(self, x0, x1, x1 - 120, 22 + i * 30, rows[i], 16)
	if more:
		words(x1, 128, more, 13, "muted", "regular", HORIZONTAL_ALIGNMENT_RIGHT)
