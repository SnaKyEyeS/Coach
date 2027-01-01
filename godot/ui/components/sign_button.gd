class_name SignButton
extends Button
## A button whose sign is drawn, not written, so that it stands on the middle line
## of its row: the three dots of "more", and the arrow of "look again". With a
## text it is a button like any other and draws none.

enum Sign { MORE, AGAIN }

const DOT := 1.8
const DOT_STEP := 6.0
const ARC := 6.0
const STROKE := 1.6

var sign_of := Sign.MORE


## Square, `height` each way.
func _init(height := Tokens.TARGET, of := Sign.MORE) -> void:
	sign_of = of
	theme_type_variation = "Quiet" if of == Sign.MORE else ""
	custom_minimum_size = Vector2(height, height)
	mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND


## Where the middle of the sign stands, in the button.
func sign_centre() -> Vector2:
	return size / 2.0


func _draw() -> void:
	if not text.is_empty():
		return
	var ink := get_theme_color("font_disabled_color" if disabled
		else "font_hover_color" if is_hovered() else "font_color")
	var at := sign_centre()
	if sign_of == Sign.MORE:
		for i in [-1, 0, 1]:
			Draw.dot(self, at + Vector2(i * DOT_STEP, 0), DOT, ink)
		return
	# Clockwise round to the top right, where it ends in a head.
	var end := TAU * 0.88
	draw_arc(at, ARC, TAU * 0.06, end, 28, ink, STROKE, true)
	var out := Vector2.from_angle(end)
	var on := out.orthogonal() * -1.0
	var from := at + out * ARC
	draw_colored_polygon(PackedVector2Array([from + on * 4.5, from + out * 3.2, from - out * 3.2]), ink)
