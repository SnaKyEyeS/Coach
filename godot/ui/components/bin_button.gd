class_name BinButton
extends Button
## A button that deletes, drawn as a bin: quiet at rest, in the theme's colour of
## taking away under the pointer and with the keyboard.

## The stroke's width.
const LINE := 1.4


func _init(extent: Vector2) -> void:
	theme_type_variation = "Quiet"
	custom_minimum_size = extent
	mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	tooltip_text = "Delete"
	accessibility_name = "Delete"


## What the bin is drawn in as the button stands now.
func ink() -> Color:
	if disabled:
		return Color(Tokens.c("muted"), 0.5)
	return Tokens.c("bad_text" if is_hovered() or has_focus(true) else "muted")


func _draw() -> void:
	var colour := ink()
	var middle := (size / 2.0).floor()
	var line := func(points: PackedVector2Array) -> void:
		for i in points.size():
			points[i] += middle
		draw_polyline(points, colour, LINE, true)
	# The handle, the lid and the body, which narrows to its foot.
	line.call(PackedVector2Array([Vector2(-2.5, -4), Vector2(-2.5, -6.5), Vector2(2.5, -6.5), Vector2(2.5, -4)]))
	line.call(PackedVector2Array([Vector2(-6.5, -4), Vector2(6.5, -4)]))
	line.call(PackedVector2Array([Vector2(-5, -4), Vector2(-4, 7), Vector2(4, 7), Vector2(5, -4)]))
	for x: float in [-1.75, 1.75]:
		line.call(PackedVector2Array([Vector2(x, -1), Vector2(x, 4)]))
