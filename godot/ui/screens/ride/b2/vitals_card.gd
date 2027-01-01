extends "res://ui/screens/ride/b2/piece.gd"
## Heart rate and cadence, small, with a line of other numbers under them and, last,
## the temperature. The card is taller by that line where one is measured.

## The card without a temperature.
const SIZE := Vector2(384, 140)
## The rows the gear and its limit add.
const GEAR := 54.0
const LIMIT := 22.0
## The baseline of the numbers' line, and what the temperature's line under it adds.
const STATS := 124.0
const TEMPERATURE := 24.0

var heart := ""
## 0 if it has no zone.
var heart_zone := 0
var cadence := ""
## [value, unit] pairs, as many as fit; a third is a mark's colour before them.
var stats: Array = []
## "21.4 °C"; "" where none is measured.
var temperature := ""
## The core's word on the gear, or {} in a ride without gears.
var gears := {}
## Where in the world the rider is, in the core's one line.
var place := ""


func design_height() -> float:
	return _below_gear() + (26.0 if place else 0.0)


func _below_gear() -> float:
	if gears.is_empty():
		return _above_gear()
	return _above_gear() + GEAR + (LIMIT if gears.limit_text != null else 0.0)


func _above_gear() -> float:
	return SIZE.y + (TEMPERATURE if temperature else 0.0)


func paint() -> void:
	panel(box(0, 0, SIZE.x, design_height()))
	if place:
		words(20, _below_gear() + 14, fit(place, 14, px(SIZE.x - 32)), 14, "soft")
	if not gears.is_empty():
		_paint_gear()
	words(20, 28, "HEART RATE", 14, "muted", "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
	words(228, 28, "CADENCE", 14, "muted", "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
	figure(20, 84, heart, "", 54)
	if heart_zone > 0:
		tag(132, 64, heart_zone)
	figure(228, 84, cadence, "rpm", 54)
	var x := px(20)
	for pair: Array in stats:
		var mark := px(16) if pair.size() > 2 else 0.0
		var wide := mark + advance(pair[0], 18, "medium") + px(5) + advance(pair[1], 18)
		if x + wide > px(SIZE.x - 8):
			break
		if mark:
			Draw.rounded(self, Rect2(Vector2(x, px(STATS - 16)), Vector2(px(8), px(18))), pair[2], px(4))
			x += mark
		x += write(Vector2(x, px(STATS)), pair[0], 18, ink("ink"), "medium") + px(5)
		x += write(Vector2(x, px(STATS)), pair[1], 18, ink("muted")) + px(18)
	if temperature:
		words(20, STATS + TEMPERATURE, temperature, 16, "muted")


## Under the cadence, as on a bicycle: chainring by sprocket, where it stands
## among the gears, and how it is shifted.
func _paint_gear() -> void:
	var top := _above_gear()
	draw_rect(box(16, top - 2, SIZE.x - 32, 1), Tokens.ride("edge"))
	words(20, top + 22, "GEAR", 14, "muted", "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
	words(20, top + 42, str(gears.mode_text), 14, "soft")
	words(228, top + 34, str(gears.text), 34, "ink", "medium")
	if gears.index != null and gears.count != null:
		position_bar(box(228, top + 42, 136, 5), int(gears.index), int(gears.count),
			Color(ink("ink"), 0.16), ink("ink"))
	if gears.limit_text != null:
		words(20, top + GEAR + 12, fit(str(gears.limit_text), 14, px(SIZE.x - 32)), 14, "soft")
