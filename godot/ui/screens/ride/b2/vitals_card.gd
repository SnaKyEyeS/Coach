extends "res://ui/screens/ride/b2/piece.gd"
## Heart rate and cadence, small, with a line of other numbers under them.

const SIZE := Vector2(384, 140)

var heart := ""
## 0 if it has no zone.
var heart_zone := 0
var cadence := ""
## [value, unit] pairs, as many as fit; a third is a mark's colour before them.
var stats: Array = []
## Where in the world the rider is, in the core's one line.
var place := ""


func design_height() -> float:
	return SIZE.y + (26.0 if place else 0.0)


func paint() -> void:
	panel(box(0, 0, SIZE.x, design_height()))
	if place:
		words(20, SIZE.y + 14, fit(place, 14, px(SIZE.x - 32)), 14, "soft")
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
			Draw.rounded(self, Rect2(Vector2(x, px(108)), Vector2(px(8), px(18))), pair[2], px(4))
			x += mark
		x += write(Vector2(x, px(124)), pair[0], 18, ink("ink"), "medium") + px(5)
		x += write(Vector2(x, px(124)), pair[1], 18, ink("muted")) + px(18)
