class_name UnlinkButton
extends Button
## A button that parts a ride and its planned session, drawn as a chain broken in
## two: quiet at rest, as the bin is.

## The stroke's width.
const LINE := 1.4


func _init(label: String) -> void:
	theme_type_variation = "Quiet"
	custom_minimum_size = Vector2(Tokens.TARGET, Tokens.TARGET)
	size_flags_vertical = Control.SIZE_SHRINK_CENTER
	mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	tooltip_text = label
	accessibility_name = label
	set_meta("focus_key", label)


## What the chain is drawn in as the button stands now.
func ink() -> Color:
	return Tokens.c("text" if is_hovered() or has_focus(true) else "muted")


func _draw() -> void:
	var colour := ink()
	var middle := (size / 2.0).floor()
	var line := func(points: PackedVector2Array) -> void:
		for i in points.size():
			points[i] += middle
		draw_polyline(points, colour, LINE, true)
	# The two halves of the link, on the diagonal, and the marks of the break.
	line.call(PackedVector2Array([Vector2(-1.5, -3.5), Vector2(1, -6), Vector2(4, -6), Vector2(6, -4),
		Vector2(6, -1), Vector2(3.5, 1.5)]))
	line.call(PackedVector2Array([Vector2(1.5, 3.5), Vector2(-1, 6), Vector2(-4, 6), Vector2(-6, 4),
		Vector2(-6, 1), Vector2(-3.5, -1.5)]))
	line.call(PackedVector2Array([Vector2(-4, -7.5), Vector2(-3, -5)]))
	line.call(PackedVector2Array([Vector2(-7.5, -4), Vector2(-5, -3)]))
	line.call(PackedVector2Array([Vector2(4, 7.5), Vector2(3, 5)]))
	line.call(PackedVector2Array([Vector2(7.5, 4), Vector2(5, 3)]))
