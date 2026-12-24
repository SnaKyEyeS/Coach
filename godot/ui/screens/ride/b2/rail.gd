extends "res://ui/screens/ride/b2/piece.gd"
## The rail: the step being ridden with its countdown and progress, the next
## three rows and what is said of the rest. In the last ten seconds the step
## closes up and the next one opens into a card.

signal back_wanted
signal minute_wanted
signal skip_wanted

const OverlayButton := preload("res://ui/screens/ride/b2/overlay_button.gd")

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


## The step being ridden.
class Current extends RefCounted:
	var name := ""
	## What it asks for: "171 W · 90 % FTP".
	var detail := ""
	var countdown := ""
	## How far through it, 0 to 1.
	var progress := 0.0
	## "6:12 of 10:00".
	var done_text := ""
	var zone := 0


## A step to come, or a set of repeats in one row ("6 × 30 / 30 s", no length).
class Row extends RefCounted:
	var name := ""
	var length := ""
	var aim := ""
	var zone := 0

	func _init(row_name := "", row_length := "", row_aim := "", row_zone := 0) -> void:
		name = row_name
		length = row_length
		aim = row_aim
		zone = row_zone


var current: Current
## A free ride on a road has no step: what the rail says then.
var road: Road
## What comes, the next first; three are drawn.
var rows: Array[Row] = []
## What is said of the rest: "then 2 more"; "" if nothing is left.
var more := ""
## The last ten seconds: the first row opens into a card.
var closing := false
## Of the last ten seconds, the share still to go.
var closing_left := 0.0
## The controls that belong to the step, shown when the mouse moves.
var controls := false
var skip_text := ""

var back := OverlayButton.new("Back")
var minute := OverlayButton.new("+1 min")
var skip := OverlayButton.new("", "N")


func _init() -> void:
	super()
	back.back_sign = true
	skip.design_font = 16
	for button: Button in [back, minute, skip]:
		button.visible = false
		add_child(button)
	back.pressed.connect(func() -> void: back_wanted.emit())
	minute.pressed.connect(func() -> void: minute_wanted.emit())
	skip.pressed.connect(func() -> void: skip_wanted.emit())


func changed() -> void:
	arrange()
	super()


## The rows drawn: the next one and two more.
func shown_rows() -> Array[Row]:
	return rows.slice(0, 3)


func _current_height() -> float:
	return 132.0 if closing else 252.0 if controls else 192.0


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


func arrange() -> void:
	if not back:
		return
	var with_controls := controls and not closing and current != null
	# Only what is offered; a gallery without offers shows them all.
	back.visible = with_controls and back.get_meta("offered", true)
	minute.visible = with_controls and minute.get_meta("offered", true)
	skip.visible = with_controls and skip.get_meta("offered", true) and not rows.is_empty()
	skip.text = skip_text
	skip.set_meta("focus_key", skip_text)
	_put(back, Rect2(24, 8 + 184, 105, 56))
	_put(minute, Rect2(137, 8 + 184, 95, 56))
	_put(skip, Rect2(16, 8 + _current_height() + 2, 292, 36))


func _put(button: OverlayButton, design: Rect2) -> void:
	button.set_scale_factor(k)
	button.position = (design.position * k).round()
	button.size = (design.size * k).round()
	button.fit_text()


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
				_paint_card(y, list[0])
			elif not controls:
				_paint_row(y, list[0])
			y += _next_height()
		else:
			_paint_row(y, list[i])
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
		bar(box(152, y + 86, 156, 10), current.progress, Tokens.ride("track"), colour)
		return
	words(24, y + 127, current.countdown, 76, "ink", "medium")
	words(WIDTH - 16, y + 120, "left", 14, "muted", "regular", HORIZONTAL_ALIGNMENT_RIGHT)
	bar(box(24, y + 148, 284, 10), current.progress, Tokens.ride("track"), colour)
	words(24, y + 174, current.done_text, 13, "muted")


func _paint_row(y: float, row: Row) -> void:
	tag(16, y + 9, row.zone)
	var aim := words(WIDTH - 16, y + 25, row.aim, 14, "ink", "regular", HORIZONTAL_ALIGNMENT_RIGHT)
	var end := px(WIDTH - 16) - aim
	if row.length:
		end = minf(px(224), end - px(10))
		end -= write(Vector2(end, px(y + 25)), row.length, 14, Tokens.ride("muted"), "regular",
			HORIZONTAL_ALIGNMENT_RIGHT)
	words(60, y + 25, fit(row.name, 14, end - px(60 + 8)), 14, "soft")


## The next step, open: what to ride, big, and the seconds draining away.
func _paint_card(y: float, row: Row) -> void:
	var card := box(8, y, WIDTH - 16, 156)
	Draw.rounded(self, card, Tokens.ride("next"), px(8), Tokens.ride_zone(row.zone), maxi(1, int(px(3))))
	var caption := "Next · " + row.name + (" · " + row.length if row.length else "")
	words(24, y + 26, fit(caption.to_upper(), 14, px(WIDTH - 48), "regular", 1), 14, "ink", "regular",
		HORIZONTAL_ALIGNMENT_LEFT, 1)
	# The unit, if it ends with one, stands small beside the figure.
	var split := row.aim.rfind(" ")
	figure(24, y + 108, row.aim.left(split) if split > 0 else row.aim,
		row.aim.substr(split + 1) if split > 0 else "", 76)
	tag(WIDTH - 62, y + 112, row.zone)
	bar(box(11, y + 140, WIDTH - 22, 10), closing_left, Tokens.ride("drain"), Tokens.ride_zone(row.zone))
