class_name SignButton
extends Button
## A button whose sign is drawn, not written, so that it stands on the middle line
## of its row: the three dots of "more", the cross that closes, and the arrow of
## "look again". With a text it is a button like any other and draws none.

enum Sign { MORE, AGAIN, CROSS }

## What is hit is larger than what is drawn: the least size of a cross that
## closes a dialog, of one on a line of a message, and of the dots of a ride.
const DIALOG := Vector2(37, 38)
const LINE := Vector2(35, 32)
const RIDE := Vector2(42, 38)

const DOT := 1.8
const DOT_STEP := 6.0
## From the middle of the cross to the end of an arm, each way.
const ARM := 4.5
const CROSS_STROKE := 1.8
const ARC := 6.0
const STROKE := 1.6

var sign_of := Sign.MORE


## `height` high, and no narrower than a target is.
func _init(height := Tokens.TARGET, of := Sign.MORE) -> void:
	sign_of = of
	theme_type_variation = "" if of == Sign.AGAIN else "Quiet"
	custom_minimum_size = Vector2(maxf(height, Tokens.TARGET), height)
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
	if sign_of == Sign.CROSS:
		for slope: float in [1.0, -1.0]:
			var arm := Vector2(ARM, ARM * slope)
			draw_line(at - arm, at + arm, ink, CROSS_STROKE, true)
		return
	# Clockwise round to the top right, where it ends in a head.
	var end := TAU * 0.88
	draw_arc(at, ARC, TAU * 0.06, end, 28, ink, STROKE, true)
	var out := Vector2.from_angle(end)
	var on := out.orthogonal() * -1.0
	var from := at + out * ARC
	draw_colored_polygon(PackedVector2Array([from + on * 4.5, from + out * 3.2, from - out * 3.2]), ink)


## A cross that closes or dismisses, named for the pointer, the keyboard and who
## cannot see it.
static func cross(name_of: String, pressed_on: Callable, hit := DIALOG) -> SignButton:
	var node := SignButton.new(Tokens.TARGET, Sign.CROSS)
	node.custom_minimum_size = hit
	node.tooltip_text = name_of
	node.accessibility_name = name_of
	node.set_meta("focus_key", name_of)
	node.pressed.connect(pressed_on)
	return node
